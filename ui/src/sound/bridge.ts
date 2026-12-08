// Один источник звука — окно оверлея (оно живо всё время работы программы, даже скрытое: окно Tauri
// прячется целиком, а WebView2 остаётся видимым для страницы; уведомления приходят событиями `snapshot`,
// а не таймерами, поэтому троттлинг скрытых страниц их не задерживает). Главное окно звук не играет —
// «Проверить» и статус оно запрашивает у оверлея событиями `sound_cmd` → `sound_status`.
// Вне Tauri (демо в браузере) каждое окно — отдельная страница, и главное окно играет «Проверить» само.
import { useEffect, useRef } from 'react';
import type { Snapshot, SoundAlert, SoundSettings } from '../types';
import { isTauri } from '../api';
import { getLang } from '../i18n';
import { armUnlock, FILE_PRESETS, isPreset, onSoundChange, preloadPreset, soundStatus, unlock, type PresetId, type SoundStatus } from './engine';
import { checkAlerts, loadSeen, normalizeSounds, play, sampleAlert, saveSeen, stopAll, type PlayCfg } from './alerts';

type Cmd = { type: 'status' } | { type: 'test'; alert: SoundAlert; cfg: PlayCfg; only?: 'voice' };

async function emit(name: string, payload: unknown) {
  const { emit } = await import('@tauri-apps/api/event');
  await emit(name, payload).catch(() => {});
}

function listen<T>(name: string, cb: (p: T) => void): () => void {
  let un: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<T>(name, (e) => cb(e.payload)).then((u) => { if (cancelled) u(); else un = u; }),
  );
  return () => { cancelled = true; un?.(); };
}

/** Оверлей: проверять уведомления по каждому снимку и играть; отвечать главному окну. */
export function useSoundPlayer(snap: Snapshot | null, sounds: SoundSettings | undefined) {
  const seen = useRef<Set<string> | null>(null);
  const cfg = normalizeSounds(sounds);
  const cfgRef = useRef(cfg);
  cfgRef.current = cfg;

  useEffect(() => {
    const off = armUnlock();
    if (!isTauri) return off;
    const send = () => emit('sound_status', soundStatus(getLang(), cfgRef.current.voice_name));
    const un1 = onSoundChange(send);
    const un2 = listen<Cmd>('sound_cmd', (c) => {
      if (c.type === 'test') {
        unlock().finally(() => { play(sampleAlert(c.alert), c.cfg, { only: c.only }); send(); });
      } else send();
    });
    send();
    return () => { off(); un1(); un2(); };
  }, []);

  // заглушили (кнопка в оверлее или выключатель в настройках) — оборвать и длинный фрагмент, и голос
  const enabled = sounds ? cfg.enabled : true;
  useEffect(() => { if (!enabled) stopAll(); }, [enabled]);

  // фрагменты пресетов-файлов — загрузить заранее, чтобы первое уведомление прозвучало сразу
  const filePresets = sounds && cfg.enabled
    ? [...new Set([cfg.preset, ...cfg.alerts.map((a) => a.sound)].filter((p): p is PresetId => isPreset(p) && !!FILE_PRESETS[p]))].join(',')
    : '';
  useEffect(() => {
    for (const p of filePresets.split(',')) if (isPreset(p)) preloadPreset(p);
  }, [filePresets]);

  useEffect(() => {
    if (!snap || !sounds) return; // настройки ещё не прочитаны — не решаем, что звучало
    seen.current ??= loadSeen();
    const fired = checkAlerts(snap, cfgRef.current, seen.current);
    if (!fired.length) return;
    saveSeen(seen.current, fired.map((f) => f.key));
    fired.forEach((f, i) => play(f, cfgRef.current, { delayIndex: i }));
  }, [snap]); // eslint-disable-line react-hooks/exhaustive-deps
}

/** Главное окно: статус звука оверлея (в браузере — свой). */
export function subscribeSoundStatus(cb: (s: SoundStatus) => void, voiceName: () => string | null = () => null): () => void {
  if (!isTauri) {
    const off = armUnlock();
    const send = () => cb(soundStatus(getLang(), voiceName()));
    const un = onSoundChange(send);
    send();
    return () => { off(); un(); };
  }
  const un = listen<SoundStatus>('sound_status', cb);
  emit('sound_cmd', { type: 'status' } satisfies Cmd);
  return un;
}

/** «Проверить»: сыграть пример уведомления там, где звучат настоящие. only: 'voice' — «Проверить голос». */
export function testSound(alert: SoundAlert, cfg: SoundSettings, only?: 'voice') {
  const pc: PlayCfg = {
    volume: cfg.volume, voice: cfg.voice, preset: cfg.preset,
    voice_name: cfg.voice_name, voice_rate: cfg.voice_rate, voice_pitch: cfg.voice_pitch,
  };
  if (isTauri) { emit('sound_cmd', { type: 'test', alert, cfg: pc, only } satisfies Cmd); return; }
  unlock().finally(() => play(sampleAlert(alert), pc, { only }));
}
