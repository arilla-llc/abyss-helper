import { useEffect, useRef, useState } from 'react';
import type { Settings, Snapshot, SoundAlert, SoundSettings, Theme } from '../types';
import { deleteSound, exportRuns, getSettings, isTauri, patchSettings, pickSoundFile, saveSettings, setLogsDir } from '../api';
import { IconCheck, IconDownload, IconFolder, IconGlobe, IconLayers, IconMonitor, IconMoon, IconOverlay, IconPlay, IconShare, IconSun, IconVolume, IconX } from '../icons';
import { PageHead } from './MainWindow';
import { EsiSection, FittingsSection } from './EsiSettings';
import { AccountingControls } from './Accounting';
import { getLang, LOCALES, resolveLang, rich, t } from '../i18n';
import { applyPrefs } from '../prefs';
import { normalizeSounds, timeThresholds } from '../sound/alerts';
import { subscribeSoundStatus, testSound } from '../sound/bridge';
import { forgetBuffer, listVoices, onSoundChange, PRESETS, voiceFor, voiceMatchesLang, type SoundStatus, type VoiceInfo } from '../sound/engine';

export default function SettingsTab({ snap }: { snap: Snapshot | null }) {
  const [s, setS] = useState<Settings | null>(null);
  const [path, setPath] = useState('');
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    getSettings().then((v) => { setS(v); setPath(v.logs_dir ?? ''); }).catch(() => {});
  }, []);

  const flash = (msg: string) => { setSaved(msg); setTimeout(() => setSaved(null), 2200); };

  const savePath = async () => {
    const p = path.trim();
    await setLogsDir(p);
    // держим локальную копию настроек в актуальном виде, иначе следующее сохранение
    // (например, ползунок прозрачности) вернёт старый путь
    setS((cur) => (cur ? { ...cur, logs_dir: p || null } : cur));
    flash(t('set.path_saved'));
  };

  const setOpacity = (v: number) => {
    if (!s) return;
    const next = { ...s, overlay_opacity: v };
    setS(next);
    saveSettings(next).catch(() => {});
  };

  /** Тема и язык: сохранить и сразу применить к окну (смена языка перерисовывает всё). */
  const setPref = (patch: Pick<Settings, 'theme'> | Pick<Settings, 'language'>) => {
    if (!s) return;
    const next = { ...s, ...patch };
    setS(next);
    patchSettings(patch).then((v) => applyPrefs(v)).catch(() => {});
  };

  const doExport = async () => {
    const json = await exportRuns();
    const blob = new Blob([json], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `abyss-runs-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    flash(t('set.file_saved'));
  };

  return (
    <div className="page narrow">
      <PageHead title={t('nav.settings')} right={saved && <span className="toast"><IconCheck size={14} />{saved}</span>} />

      <section className="card setting">
        <div className="set-ico"><IconFolder size={18} /></div>
        <div className="set-body">
          <h3>{t('set.logs')}</h3>
          <p>{rich('set.logs_desc')}</p>
          <div className="field-row">
            <input className="input mono" value={path} onChange={(e) => setPath(e.target.value)} placeholder="C:\Users\…\Documents\EVE\logs" spellCheck={false} />
            <button className="btn primary" onClick={savePath} disabled={!path.trim() || path === s?.logs_dir}>{t('common.save')}</button>
          </div>
          {snap && (
            <span className={`hint ${snap.logs_ok ? 'ok' : 'bad'}`}><i />{snap.logs_ok ? t('set.logs_ok') : t('set.logs_bad')}</span>
          )}
        </div>
      </section>

      <AppearanceCard s={s} onPref={setPref} />

      <SoundCard s={s} onChange={(sounds) => {
        setS((cur) => (cur ? { ...cur, sounds } : cur));
        patchSettings({ sounds }).catch(() => {});
      }} />

      <section className="card setting" data-testid="startup-card">
        <div className="set-ico"><IconMonitor size={18} /></div>
        <div className="set-body">
          <h3>{t('set.startup')}</h3>
          <p>{t('set.start_min_desc')}</p>
          <div className="toggles">
            <label className="toggle">
              <input type="checkbox" checked={!!s?.start_minimized} data-testid="start-minimized"
                onChange={(e) => {
                  if (!s) return;
                  const v = e.target.checked;
                  setS({ ...s, start_minimized: v });
                  patchSettings({ start_minimized: v }).catch(() => {});
                }} />
              <span className="sw" />{t('set.start_min')}
            </label>
          </div>
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconOverlay size={18} /></div>
        <div className="set-body">
          <h3>{t('set.overlay')}</h3>
          <p>{rich('set.overlay_desc')}</p>
          <div className="field-row">
            <input type="range" className="range" min={0.3} max={1} step={0.01} value={s?.overlay_opacity ?? 0.9}
              onChange={(e) => setOpacity(Number(e.target.value))}
              style={{ ['--p' as string]: `${(((s?.overlay_opacity ?? 0.9) - 0.3) / 0.7) * 100}%` }} />
            <span className="num range-val">{Math.round((s?.overlay_opacity ?? 0.9) * 100)}%</span>
          </div>
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconLayers size={18} /></div>
        <div className="set-body">
          <h3>{t('set.cargo')}</h3>
          <p>{rich('set.cargo_desc')}</p>
          <div className="toggles">
            <label className="toggle">
              <input type="checkbox" checked={s?.cargo_clipboard !== false}
                onChange={(e) => { if (!s) return; const next = { ...s, cargo_clipboard: e.target.checked }; setS(next); saveSettings(next).catch(() => {}); }} />
              <span className="sw" />{t('set.cargo_toggle')}
            </label>
          </div>
        </div>
      </section>

      <section className="card setting" data-testid="acct-card">
        <div className="set-ico"><IconCheck size={18} /></div>
        <div className="set-body">
          <h3>{t('set.acct')}</h3>
          <p>{t('set.acct_desc')}</p>
          <AccountingControls s={s} onChange={(v) => setS(v)} />
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconShare size={18} /></div>
        <div className="set-body">
          <h3>{t('set.share')} <span className="soon">{t('set.soon')}</span></h3>
          <p>{t('set.share_desc')}</p>
          <div className="toggles disabled">
            <label className="toggle"><input type="checkbox" checked={s?.sharing_enabled ?? false} disabled readOnly /><span className="sw" />{t('set.share_send')}</label>
            <label className="toggle"><input type="checkbox" checked={s?.share_anonymous ?? true} disabled readOnly /><span className="sw" />{t('set.share_anon')}</label>
            <input className="input mono" value={s?.share_server ?? ''} placeholder="https://…" disabled readOnly />
          </div>
          <div className="field-row">
            <button className="btn" onClick={doExport}><IconDownload size={15} />{t('set.export')}</button>
          </div>
        </div>
      </section>

      <EsiSection settings={s} now={snap?.now} onSaved={setS} flash={flash} />
      <FittingsSection />

      <p className="foot-note muted">{isTauri ? 'Abyss Helper' : t('set.demo')}</p>
    </div>
  );
}

/** Тема главного окна и язык интерфейса. */
function AppearanceCard({ s, onPref }: { s: Settings | null; onPref: (p: Pick<Settings, 'theme'> | Pick<Settings, 'language'>) => void }) {
  const theme: Theme = s?.theme === 'light' || s?.theme === 'system' ? s.theme : 'dark';
  const lang = s?.language && s.language !== 'auto' && LOCALES.some((l) => l.code === s.language) ? s.language : 'auto';
  const auto = LOCALES.find((l) => l.code === resolveLang('auto'))!;
  const cur = LOCALES.find((l) => l.code === getLang());
  const THEMES: { v: Theme; icon: JSX.Element }[] = [
    { v: 'dark', icon: <IconMoon size={14} /> }, { v: 'light', icon: <IconSun size={14} /> }, { v: 'system', icon: <IconMonitor size={14} /> },
  ];
  return (
    <section className="card setting" data-testid="appearance">
      <div className="set-ico"><IconGlobe size={18} /></div>
      <div className="set-body">
        <h3>{t('set.look')}</h3>
        <div className="set-grid">
          <span className="lbl">{t('set.theme')}</span>
          <div className="seg" role="radiogroup" data-testid="theme-seg">
            {THEMES.map((x) => (
              <button key={x.v} role="radio" aria-checked={theme === x.v} className={`ico${theme === x.v ? ' on' : ''}`} onClick={() => onPref({ theme: x.v })} data-theme-opt={x.v}>
                {x.icon}{t(`set.theme.${x.v}`)}
              </button>
            ))}
          </div>
          <span className="lbl">{t('set.lang')}</span>
          <div className="field-col">
            <select className="input select" value={lang} onChange={(e) => onPref({ language: e.target.value })} data-testid="lang-select">
              <option value="auto" data-langname="">{t('set.lang_auto', { name: auto.name })}</option>
              {LOCALES.map((l) => <option key={l.code} value={l.code} lang={l.intl ?? l.code}>{l.name}</option>)}
            </select>
            <span className="muted small">{t('set.lang_logs')}</span>
            {cur?.machine && <span className="muted small" data-testid="lang-machine">{t('set.lang_machine')}</span>}
          </div>
        </div>
      </div>
    </section>
  );
}

const statusText = (st: SoundStatus | null): { text: string; ok: boolean } => {
  if (!st) return { text: t('snd.st_unknown'), ok: false };
  if (st.audio === 'unsupported') return { text: t('snd.st_unsupported'), ok: false };
  if (st.audio === 'suspended') return { text: isTauri ? t('snd.st_locked_overlay') : t('snd.st_locked'), ok: false };
  return { text: t('snd.st_ok'), ok: true };
};

/** Голоса системы (обновляются по voiceschanged). */
function useVoices(): VoiceInfo[] {
  const [v, setV] = useState<VoiceInfo[]>(() => listVoices());
  useEffect(() => onSoundChange(() => setV(listVoices())), []);
  return v;
}

const LEVELS: { lv: 'info' | 'warn' | 'danger'; minutes: number }[] = [
  { lv: 'info', minutes: 10 }, { lv: 'warn', minutes: 5 }, { lv: 'danger', minutes: 1 },
];

/** Текст ошибки выбора своего звука (коды из Rust). */
const pickError = (e: unknown) => {
  const code = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
  return code === 'too_big' ? t('snd.custom_too_big') : code === 'bad_type' ? t('snd.custom_bad_type') : t('snd.custom_error', { msg: code });
};

/** «Звук»: выключатель, громкость, пресет сигнала, голос, свои звуки, уведомления с порогами и «Проверить». */
function SoundCard({ s, onChange }: { s: Settings | null; onChange: (v: SoundSettings) => void }) {
  const cfg = normalizeSounds(s?.sounds);
  const cfgRef = useRef(cfg);
  cfgRef.current = cfg;
  const [st, setSt] = useState<SoundStatus | null>(null);
  const [add, setAdd] = useState('');
  const [allVoices, setAllVoices] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const voices = useVoices();
  const lang = getLang();
  useEffect(() => subscribeSoundStatus(setSt, () => cfgRef.current.voice_name), []);
  const set = (patch: Partial<SoundSettings>) => onChange({ ...cfgRef.current, ...patch });
  const setAlert = (a: SoundAlert, patch: Partial<SoundAlert>) => set({ alerts: cfg.alerts.map((x) => (x === a ? { ...x, ...patch } : x)) });
  const remove = (a: SoundAlert) => set({ alerts: cfg.alerts.filter((x) => x !== a) });
  const addMin = Number(add.replace(',', '.'));
  const canAdd = add.trim() !== '' && addMin > 0 && addMin < 20 && !cfg.alerts.some((a) => a.kind === 'time_left' && a.minutes === addMin);
  const doAdd = () => { if (!canAdd) return; set({ alerts: [...cfg.alerts, { kind: 'time_left', enabled: true, minutes: addMin }] }); setAdd(''); };
  const status = statusText(st);
  const others = cfg.alerts.filter((a) => a.kind !== 'time_left');

  // ── голос ──
  const langVoices = voices.filter((v) => voiceMatchesLang(v, lang));
  const auto = voiceFor(lang);
  const chosen = cfg.voice_name ? voices.find((v) => v.name === cfg.voice_name) ?? null : null;
  const hasVoice = !!(chosen || auto);
  // нет голоса для языка — фактически «только сигнал» (появится голос — включится сам, как раньше)
  const voiceVal = !cfg.voice || !hasVoice ? 'off' : chosen ? `v:${chosen.name}` : 'auto';
  const shown = allVoices ? voices : langVoices;
  const list = chosen && !shown.some((v) => v.name === chosen.name) ? [chosen, ...shown] : shown;
  const setVoice = (v: string) => {
    if (v === 'off') set({ voice: false });
    else if (v === 'auto') set({ voice: true, voice_name: null });
    else set({ voice: true, voice_name: v.slice(2) });
  };
  const voiceOn = voiceVal !== 'off';

  // ── свои звуки ──
  const pick = async (a?: SoundAlert) => {
    setErr(null);
    // настройки нормализуются при каждой отрисовке — уведомление запоминаем по номеру, а не по ссылке
    const idx = a ? cfg.alerts.indexOf(a) : -1;
    try {
      const got = await pickSoundFile();
      if (!got) return;
      const cur = cfgRef.current;
      const custom = [...cur.custom, got];
      const alerts = idx >= 0 ? cur.alerts.map((x, i) => (i === idx ? { ...x, sound: `custom:${got.id}` } : x)) : cur.alerts;
      onChange({ ...cur, custom, alerts });
    } catch (e) {
      setErr(pickError(e));
    }
  };
  const delCustom = (id: string) => {
    const cur = cfgRef.current;
    forgetBuffer(id);
    onChange({
      ...cur,
      custom: cur.custom.filter((c) => c.id !== id),
      alerts: cur.alerts.map((x) => (x.sound === `custom:${id}` ? (({ sound: _, ...rest }) => rest)(x) : x)),
    });
    deleteSound(id).catch(() => {});
  };
  const soundSelect = (a: SoundAlert) => (
    <select className="input select sm snd-sound" value={a.sound ?? ''} data-testid="snd-sound" title={t('snd.sound_title')}
      onChange={(e) => {
        const v = e.target.value;
        if (v === '__pick') { pick(a); return; }
        if (v) setAlert(a, { sound: v });
        else set({ alerts: cfg.alerts.map((x) => (x === a ? (({ sound: _, ...rest }) => rest)(x) : x)) });
      }}>
      <option value="">{t('snd.sound_default', { name: t(`snd.p.${cfg.preset}`) })}</option>
      {PRESETS.map((p) => <option key={p} value={p}>{t(`snd.p.${p}`)}</option>)}
      {cfg.custom.map((c) => <option key={c.id} value={`custom:${c.id}`}>♪ {c.name}</option>)}
      <option value="__pick">{t('snd.custom_pick')}</option>
    </select>
  );

  const row = (a: SoundAlert, i: number) => (
    <div key={`${a.kind}${a.minutes ?? ''}${i}`} className={`snd-row${a.enabled ? '' : ' off'}`} data-testid={`snd-${a.kind}`} data-minutes={a.minutes}>
      <label className="toggle">
        <input type="checkbox" checked={a.enabled} onChange={(e) => setAlert(a, { enabled: e.target.checked })} />
        <span className="sw" />
        {a.kind === 'time_left'
          ? <span>{t('snd.k.time_left', { n: a.minutes! })}</span>
          : <span>{t(`snd.k.${a.kind}`)}</span>}
      </label>
      {a.kind === 'room_over_avg' && (
        <span className="snd-num">
          <input type="number" className="input num" min={5} max={500} step={5} value={a.percent ?? 50}
            onChange={(e) => setAlert(a, { percent: Math.max(5, Math.min(500, Number(e.target.value) || 50)) })} />%
        </span>
      )}
      <span className="spacer" />
      {soundSelect(a)}
      <button className="btn ghost sm" onClick={() => testSound(a, cfg)} title={t('snd.test_title')} data-testid="snd-test"><IconPlay size={12} />{t('snd.test')}</button>
      {a.kind === 'time_left' && <button className="btn ghost sm icon" onClick={() => remove(a)} title={t('snd.remove')} data-testid="snd-remove"><IconX size={13} /></button>}
    </div>
  );
  return (
    <section className="card setting" data-testid="sound-card">
      <div className="set-ico"><IconVolume size={18} /></div>
      <div className="set-body">
        <h3>{t('snd.title')}</h3>
        <p>{t('snd.desc')}</p>
        <div className="toggles">
          <label className="toggle">
            <input type="checkbox" checked={cfg.enabled} onChange={(e) => set({ enabled: e.target.checked })} data-testid="snd-enabled" />
            <span className="sw" />{t('snd.enabled')}
          </label>
        </div>
        <div className={`snd-body${cfg.enabled ? '' : ' off'}`}>
          <div className="field-row">
            <span className="lbl snd-lbl">{t('snd.volume')}</span>
            <input type="range" className="range" min={0} max={1} step={0.05} value={cfg.volume}
              onChange={(e) => set({ volume: Number(e.target.value) })} style={{ ['--p' as string]: `${cfg.volume * 100}%` }} />
            <span className="num range-val">{Math.round(cfg.volume * 100)}%</span>
          </div>

          <div className="snd-grid">
            <span className="lbl">{t('snd.preset')}</span>
            <div className="seg snd-presets" role="radiogroup" data-testid="snd-preset">
              {PRESETS.map((p) => (
                <button key={p} role="radio" aria-checked={cfg.preset === p} className={cfg.preset === p ? 'on' : ''}
                  onClick={() => set({ preset: p })} data-preset={p} title={t(`snd.pd.${p}`)}>{t(`snd.p.${p}`)}</button>
              ))}
            </div>
            <span />
            <div className="snd-cell snd-levels">
              <span className="muted small">{t(`snd.pd.${cfg.preset}`)}</span>
              <span className="snd-lv">
                {LEVELS.map(({ lv, minutes }) => (
                  <button key={lv} className={`btn ghost sm lv-${lv}`} data-testid={`snd-level-${lv}`} title={t('snd.level_title')}
                    onClick={() => testSound({ kind: 'time_left', enabled: true, minutes }, cfg)}>
                    <IconPlay size={11} />{t(`snd.lv.${lv}`)}
                  </button>
                ))}
              </span>
            </div>

            <span className="lbl">{t('snd.voice')}</span>
            <div className="snd-cell">
              <select className="input select snd-voice-sel" value={voiceVal} onChange={(e) => setVoice(e.target.value)} data-testid="snd-voice">
                <option value="off">{t('snd.voice_off')}</option>
                {(auto || voices.length > 0) && <option value="auto" disabled={!auto}>{auto ? t('snd.voice_auto', { name: auto.name }) : t('snd.voice_auto_none')}</option>}
                {list.map((v) => <option key={v.name} value={`v:${v.name}`}>{v.name} ({v.lang})</option>)}
              </select>
              <label className="check" title={t('snd.voice_all_title')}>
                <input type="checkbox" checked={allVoices} onChange={(e) => setAllVoices(e.target.checked)} data-testid="snd-voice-all" disabled={!voices.length} />
                {t('snd.voice_all', { n: voices.length })}
              </label>
              <button className="btn ghost sm" disabled={!voiceOn} data-testid="snd-voice-test"
                onClick={() => testSound({ kind: 'time_left', enabled: true, minutes: 5 }, { ...cfg, voice: true }, 'voice')}>
                <IconPlay size={12} />{t('snd.voice_test')}
              </button>
            </div>
            <span />
            {voiceOn ? (
              <div className="snd-cell snd-voice-sliders">
                <span className="small muted">{t('snd.voice_rate')}</span>
                <input type="range" className="range sm" min={0.5} max={2} step={0.05} value={cfg.voice_rate} data-testid="snd-voice-rate"
                  onChange={(e) => set({ voice_rate: Number(e.target.value) })} style={{ ['--p' as string]: `${((cfg.voice_rate - 0.5) / 1.5) * 100}%` }} />
                <span className="num range-val">{cfg.voice_rate.toFixed(2)}×</span>
                <span className="small muted">{t('snd.voice_pitch')}</span>
                <input type="range" className="range sm" min={0} max={2} step={0.05} value={cfg.voice_pitch} data-testid="snd-voice-pitch"
                  onChange={(e) => set({ voice_pitch: Number(e.target.value) })} style={{ ['--p' as string]: `${(cfg.voice_pitch / 2) * 100}%` }} />
                <span className="num range-val">{cfg.voice_pitch.toFixed(2)}</span>
              </div>
            ) : (
              <span className="muted small" data-testid="snd-voice-none">
                {!voices.length ? t('snd.voice_none_all') : !hasVoice ? t('snd.voice_none') : t('snd.voice_off_hint')}
              </span>
            )}
            <span />
            <details className="snd-help" data-testid="snd-voice-help">
              <summary>{t('snd.voice_help')}</summary>
              <p>{rich('snd.voice_help_text')}</p>
            </details>

            <span className="lbl">{t('snd.custom')}</span>
            <div className="snd-cell snd-custom" data-testid="snd-custom-list">
              {cfg.custom.map((c) => (
                <span key={c.id} className="chip" data-testid="snd-custom-item">
                  <span className="chip-name">♪ {c.name}</span>
                  <button className="btn ghost sm icon" onClick={() => delCustom(c.id)} title={t('snd.custom_delete')} data-testid="snd-custom-delete"><IconX size={12} /></button>
                </span>
              ))}
              <button className="btn sm" onClick={() => pick()} data-testid="snd-custom-add"><IconFolder size={13} />{t('snd.custom_pick')}</button>
            </div>
            <span />
            <div className="snd-cell col">
              <span className="muted small">{t('snd.custom_hint')}</span>
              {err && <span className="hint bad" data-testid="snd-custom-error"><i />{err}</span>}
            </div>
          </div>

          <span className={`hint ${status.ok ? 'ok' : 'bad'}`} data-testid="snd-status"><i />{status.text}</span>
          <div className="snd-list">
            <div className="snd-sub">{t('snd.time_head')}</div>
            {timeThresholds(cfg).map(row)}
            <div className="snd-row add">
              <input className="input num" value={add} onChange={(e) => setAdd(e.target.value)} placeholder={t('snd.add_ph')} inputMode="decimal"
                onKeyDown={(e) => { if (e.key === 'Enter') doAdd(); }} data-testid="snd-add-input" />
              <button className="btn sm" onClick={doAdd} disabled={!canAdd} data-testid="snd-add">{t('snd.add')}</button>
            </div>
            <div className="snd-sub">{t('snd.other_head')}</div>
            {others.map(row)}
          </div>
        </div>
      </div>
    </section>
  );
}
