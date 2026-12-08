// Звуковые уведомления по снимку (раз в секунду): «осталось 5 минут», «не успеваешь», «скопируй трюм»…
// Каждое событие звучит один раз: сработавшие ключи (по id забега / группы) запоминаются в localStorage,
// поэтому перезагрузка окна их не повторяет. Логика — только здесь, ядро ничего не знает о звуке.
import type { AlertKind, CharLive, Snapshot, SoundAlert, SoundSettings } from '../types';
import { getLang, t } from '../i18n';
import { parseLocal } from '../format';
import { readSound } from '../api';
import {
  DEFAULT_PRESET, FALLBACK_SYNTH, isPreset, playBuffer, playPreset, playPresetFile, presetFile, presetLength, speak, stopAudio, stopVoice,
  voiceFor, type PresetId, type Tone,
} from './engine';

/** Ревизия настроек звука (как `SOUNDS_REV` в ядре): с 2 — пресет «rock» по умолчанию. */
export const SOUNDS_REV = 2;

export const ALERT_KINDS: AlertKind[] = ['time_left', 'forecast_danger', 'room_over_avg', 'run_end_copy', 'supply_low'];

export const DEFAULT_SOUNDS: SoundSettings = {
  rev: SOUNDS_REV, enabled: true, volume: 0.7, voice: true,
  preset: DEFAULT_PRESET, voice_name: null, voice_rate: 1, voice_pitch: 1, custom: [],
  alerts: [
    { kind: 'time_left', enabled: true, minutes: 10 },
    { kind: 'time_left', enabled: true, minutes: 5 },
    { kind: 'time_left', enabled: true, minutes: 2 },
    { kind: 'time_left', enabled: true, minutes: 1 },
    { kind: 'forecast_danger', enabled: true },
    { kind: 'room_over_avg', enabled: false, percent: 50 },
    { kind: 'run_end_copy', enabled: false },
    { kind: 'supply_low', enabled: false },
  ],
};

/** Настройки звука с умолчаниями: старый settings.json, неизвестные виды, недостающие виды — добавляются. */
export function normalizeSounds(s: Partial<SoundSettings> | null | undefined): SoundSettings {
  const base = { ...DEFAULT_SOUNDS, ...(s ?? {}) };
  const custom = (Array.isArray(base.custom) ? base.custom : [])
    .filter((c) => c && typeof c.id === 'string' && /^[0-9a-f]{32}\.(wav|mp3|ogg)$/.test(c.id))
    .map((c) => ({ id: c.id, name: typeof c.name === 'string' && c.name ? c.name : c.id }));
  /** Свой звук уведомления: пресет или существующий свой файл; иначе — общий. */
  const soundOk = (v: unknown): v is string =>
    isPreset(v) || (typeof v === 'string' && v.startsWith('custom:') && custom.some((c) => `custom:${c.id}` === v));
  const list = (Array.isArray(s?.alerts) ? s!.alerts : DEFAULT_SOUNDS.alerts)
    .filter((a) => a && ALERT_KINDS.includes(a.kind))
    .map((a) => {
      const { sound, ...rest } = a;
      return { ...rest, enabled: a.enabled !== false, ...(soundOk(sound) ? { sound } : {}) };
    });
  for (const d of DEFAULT_SOUNDS.alerts) {
    if (d.kind !== 'time_left' && !list.some((a) => a.kind === d.kind)) list.push({ ...d });
  }
  const num = (v: unknown, lo: number, hi: number, def: number) =>
    typeof v === 'number' && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : def;
  // миграция, как в ядре: до rev 2 «soft» был умолчанием (и всегда записывался) → «rock»; явные другие — не трогаем
  const old = !(typeof s?.rev === 'number' && s.rev >= SOUNDS_REV);
  const preset = old && (s?.preset == null || s.preset === 'soft') ? DEFAULT_PRESET : base.preset;
  return {
    rev: SOUNDS_REV,
    enabled: base.enabled !== false,
    volume: num(base.volume, 0, 1, DEFAULT_SOUNDS.volume),
    voice: base.voice !== false,
    preset: isPreset(preset) ? preset : DEFAULT_PRESET,
    voice_name: typeof base.voice_name === 'string' && base.voice_name ? base.voice_name : null,
    voice_rate: num(base.voice_rate, 0.5, 2, 1),
    voice_pitch: num(base.voice_pitch, 0, 2, 1),
    custom,
    alerts: list,
  };
}

/** Пороги «осталось N минут» по убыванию. */
export const timeThresholds = (s: SoundSettings) =>
  s.alerts.filter((a) => a.kind === 'time_left' && a.minutes != null && a.minutes > 0).sort((a, b) => b.minutes! - a.minutes!);

/** sound — свой звук уведомления (пресет или `custom:<id>`); нет — общий пресет. */
export type Fired = { key: string; kind: AlertKind; tone: Tone; text: string; sound?: string };

/** Свои окна в одном абиссе — одно событие на группу (таймер от первого входа), как карточка оверлея. */
type Unit = { key: string; name: string; chars: CharLive[] };
function units(snap: Snapshot): Unit[] {
  const out: Unit[] = [];
  for (const c of snap.chars.filter((x) => x.run)) {
    const g = c.run!.group_id;
    const u = g ? out.find((x) => x.chars[0].run!.group_id === g) : undefined;
    if (u) { u.chars.push(c); u.name = u.chars.map((x) => x.name).join(' + '); } else out.push({ key: g ?? c.run!.id, name: c.name, chars: [c] });
  }
  return out;
}

/** Окно «досрочки» для порога: снимок мог прийти с опозданием (окно скрыто, ПК занят). */
const GRACE_S = 45;
/** Напоминание «скопируй трюм» — в течение стольких минут после выхода. */
const COPY_WINDOW_MIN = 5;

/** Важность порога: 1 мин — danger, до 5 мин — warn, больше — info. */
export const toneForMinutes = (m: number): Tone => (m <= 1 ? 'danger' : m <= 5 ? 'warn' : 'info');

/**
 * Какие уведомления сработали в этом снимке. `seen` — уже сработавшие ключи (не повторять);
 * новые ключи добавляются в `seen`. Голосовой текст — на языке интерфейса; имя персонажа/группы —
 * если в абиссе больше одной карточки (или, вне абисса, больше одного персонажа).
 */
export function checkAlerts(snap: Snapshot, cfg: SoundSettings, seen: Set<string>): Fired[] {
  if (!cfg.enabled) return [];
  const out: Fired[] = [];
  const on = (k: AlertKind) => cfg.alerts.filter((a) => a.kind === k && a.enabled);
  const fire = (key: string, kind: AlertKind, tone: Tone, text: string, name: string | null, a?: SoundAlert) => {
    if (seen.has(key)) return;
    seen.add(key);
    const sound = (a ?? on(kind)[0])?.sound;
    out.push({ key, kind, tone, text: name ? t('snd.named', { name, text }) : text, ...(sound ? { sound } : {}) });
  };
  const live = units(snap);
  const named = live.length > 1;
  for (const u of live) {
    const runs = u.chars.map((c) => c.run!);
    const left = Math.min(...runs.map((r) => r.left_s));
    const nm = named ? u.name : null;
    for (const a of on('time_left')) {
      const m = a.minutes!;
      if (left <= m * 60 && left > m * 60 - GRACE_S) fire(`${u.key}:t${m}`, 'time_left', toneForMinutes(m), t('snd.time_left', { n: m }), nm, a);
    }
    // прогноз «не успеваешь» — один раз за комнату (самая дальняя комната группы)
    const room = Math.max(...runs.map((r) => r.room));
    if (on('forecast_danger').length && runs.some((r) => r.verdict === 'danger')) {
      fire(`${u.key}:danger:r${room}`, 'forecast_danger', 'danger', t('snd.forecast_danger'), nm);
    }
    for (const a of on('room_over_avg')) {
      const pct = a.percent ?? 50;
      const lead = runs.find((r) => r.room === room)!;
      const avg = lead.room_avg_s;
      if (avg != null && avg > 0 && lead.room_elapsed_s > avg * (1 + pct / 100)) {
        fire(`${u.key}:slow:r${room}`, 'room_over_avg', 'warn', t('snd.room_over_avg', { n: pct }), nm, a);
      }
    }
  }
  const idle = snap.chars.filter((c) => !c.run);
  const namedIdle = snap.chars.length > 1;
  const now = parseLocal(snap.now).getTime();
  for (const c of idle) {
    const lr = c.last_run;
    const nm = namedIdle ? c.name : null;
    if (on('run_end_copy').length && lr && c.cargo?.need === 'after') {
      const ago = (now - parseLocal(lr.ended_at ?? lr.started_at).getTime()) / 60000;
      if (ago >= 0 && ago <= COPY_WINDOW_MIN) fire(`${lr.id}:copy`, 'run_end_copy', 'info', t('snd.run_end_copy'), nm);
    }
    if (on('supply_low').length && c.ready?.warning) {
      fire(`${lr?.id ?? c.char_id}:supply:${c.ready.warning.type_id}`, 'supply_low', 'warn', t('snd.supply_low', { name: c.ready.warning.name }), nm);
    }
  }
  return out;
}

/** Пример для кнопки «Проверить». */
export function sampleAlert(a: SoundAlert): Fired {
  const sound = a.sound ? { sound: a.sound } : {};
  switch (a.kind) {
    case 'time_left': return { key: 'test', kind: a.kind, tone: toneForMinutes(a.minutes ?? 5), text: t('snd.time_left', { n: a.minutes ?? 5 }), ...sound };
    case 'forecast_danger': return { key: 'test', kind: a.kind, tone: 'danger', text: t('snd.forecast_danger'), ...sound };
    case 'room_over_avg': return { key: 'test', kind: a.kind, tone: 'warn', text: t('snd.room_over_avg', { n: a.percent ?? 50 }), ...sound };
    case 'run_end_copy': return { key: 'test', kind: a.kind, tone: 'info', text: t('snd.run_end_copy'), ...sound };
    case 'supply_low': return { key: 'test', kind: a.kind, tone: 'warn', text: t('snd.supply_low', { name: 'Nanite Repair Paste' }), ...sound };
  }
}

/** Журнал сыгранного (для e2e в браузере и отладки): window.__abyssSounds.
 *  preset — пресет сигнала (null — свой файл или только голос), custom — id своего звука;
 *  source — что реально звучало: `file:rock-danger` (фрагмент пресета), `synth:alarm` (синтез), `custom:<id>`;
 *  fallback — фрагмент пресета не загрузился, сыгран синтез того же уровня. */
export type LogEntry = {
  kind: AlertKind | 'voice_test'; tone: Tone; text: string; preset: PresetId | null; custom: string | null;
  source: string | null; fallback?: boolean;
  voice: boolean; voiceName: string | null; audio: boolean;
};
function log(e: LogEntry) {
  const w = window as unknown as { __abyssSounds?: LogEntry[] };
  (w.__abyssSounds ??= []).push(e);
}

export type PlayCfg = Pick<SoundSettings, 'volume' | 'voice' | 'preset' | 'voice_name' | 'voice_rate' | 'voice_pitch'>;
/** Что сыграть: `only: 'voice'` — «Проверить голос» (без сигнала). */
export type PlayOpts = { delayIndex?: number; only?: 'voice' };

/** Отложенные шаги (голос, следующие уведомления) — «заглушить» отменяет их. */
const timers = new Set<number>();
function later(f: () => void, ms: number) {
  const id = window.setTimeout(() => { timers.delete(id); f(); }, ms);
  timers.add(id);
}

/** Заглушить: оборвать звучащее (длинный фрагмент, синтез, голос) и отменить запланированное. */
export function stopAll() {
  for (const id of timers) window.clearTimeout(id);
  timers.clear();
  stopAudio();
  stopVoice();
}

/** Голос поверх музыкального фрагмента начинается через столько секунд; музыка в это время — 35 %. */
export const VOICE_OVER_MUSIC_S = 1.2;
export const DUCK_LEVEL = 0.35;

/**
 * Сыграть уведомление: свой файл (он заменяет и сигнал, и голос — в нём уже всё сказано);
 * пресет-файл («Abyss Rock»): фрагмент один раз, голос — через ~1,2 с с приглушением музыки,
 * не загрузился — синтез того же уровня; иначе сигнал синтеза, затем голос (если включён и в системе есть голос).
 */
export function play(f: Fired, cfg: PlayCfg, o: PlayOpts = {}) {
  const say = (after: number, onStart?: () => void, onEnd?: () => void) => {
    if (!cfg.voice && o.only !== 'voice') return false;
    later(() => {
      const ok = speak(f.text, getLang(), cfg.volume, { name: cfg.voice_name, rate: cfg.voice_rate, pitch: cfg.voice_pitch }, onEnd);
      if (ok) onStart?.();
    }, after * 1000);
    return true;
  };
  const go = () => {
    const custom = o.only !== 'voice' && f.sound?.startsWith('custom:') ? f.sound.slice(7) : null;
    if (custom) {
      playBuffer(custom, () => readSound(custom), cfg.volume).then((dur) => {
        log({ kind: f.kind, tone: f.tone, text: f.text, preset: null, custom, source: `custom:${custom}`, voice: false, voiceName: null, audio: dur != null });
      });
      return;
    }
    const st = voiceState(cfg);
    if (o.only === 'voice') {
      const voice = st.ok && say(0);
      log({ kind: f.kind, tone: f.tone, text: f.text, preset: null, custom: null, source: null, voice, voiceName: voice ? st.name : null, audio: false });
      return;
    }
    const preset: PresetId = isPreset(f.sound) ? f.sound : isPreset(cfg.preset) ? cfg.preset : DEFAULT_PRESET;
    const synth = (p: PresetId, fallback?: boolean) => {
      const audio = playPreset(p, f.tone, cfg.volume);
      const synthId = fallback ? FALLBACK_SYNTH : p;
      const voice = st.ok && say(presetLength(synthId, f.tone) + 0.1);
      log({
        kind: f.kind, tone: f.tone, text: f.text, preset, custom: null, source: `synth:${synthId}`, ...(fallback ? { fallback } : {}),
        voice, voiceName: voice ? st.name : null, audio,
      });
    };
    const file = presetFile(preset, f.tone);
    if (!file) { synth(preset); return; }
    playPresetFile(preset, f.tone, cfg.volume).then((r) => {
      if (r === null) { synth(FALLBACK_SYNTH, true); return; }
      const entry = { kind: f.kind, tone: f.tone, text: f.text, preset, custom: null, source: `file:${file}` };
      if (r === 'stopped') { log({ ...entry, voice: false, voiceName: null, audio: false }); return; }
      if (r === 'locked') {
        // контекст заблокирован (браузер без жеста) — музыки нет, голос как после фрагмента
        const voice = st.ok && say(VOICE_OVER_MUSIC_S);
        log({ ...entry, voice, voiceName: voice ? st.name : null, audio: false });
        return;
      }
      // фрагмент короче паузы — голос после него; иначе поверх, музыка приглушается на время фразы
      const over = r.duration > VOICE_OVER_MUSIC_S + 0.3;
      const at = over ? VOICE_OVER_MUSIC_S : r.duration + 0.1;
      const voice = st.ok && say(at, over ? () => r.duck(DUCK_LEVEL) : undefined, over ? () => r.unduck() : undefined);
      log({ ...entry, voice, voiceName: voice ? st.name : null, audio: true });
    });
  };
  if (o.delayIndex) later(go, o.delayIndex * 900); else go();
}

/** Есть ли голос для озвучки (выбранный или лучший для языка). */
function voiceState(cfg: PlayCfg): { ok: boolean; name: string | null } {
  const v = voiceFor(getLang(), cfg.voice_name);
  return { ok: !!v, name: v?.name ?? null };
}

// ── память сработавших (переживает перезагрузку окна) ──
const STORE = 'abyss-sound-fired';
const KEEP_MS = 6 * 3600 * 1000;

export function loadSeen(): Set<string> {
  try {
    const raw = JSON.parse(localStorage.getItem(STORE) ?? '{}') as Record<string, number>;
    const now = Date.now();
    return new Set(Object.entries(raw).filter(([, at]) => now - at < KEEP_MS).map(([k]) => k));
  } catch {
    return new Set();
  }
}

export function saveSeen(seen: Set<string>, fresh: string[]) {
  try {
    const raw = JSON.parse(localStorage.getItem(STORE) ?? '{}') as Record<string, number>;
    const now = Date.now();
    for (const k of fresh) raw[k] = now;
    for (const [k, at] of Object.entries(raw)) if (now - at >= KEEP_MS || !seen.has(k)) delete raw[k];
    localStorage.setItem(STORE, JSON.stringify(raw));
  } catch { /* нет хранилища — живём в памяти */ }
}
