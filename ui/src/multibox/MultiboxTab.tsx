// Главное окно → «Мультибокс»: окна EVE, миниатюры, горячие клавиши, порядок круга, опции.
// Программа НИКОГДА не отправляет в клиенты EVE клавиши, клики или движение курсора: только живые миниатюры
// и смена активного окна по нажатию пользователя (одно нажатие — максимум одно переключение).
import { useEffect, useState } from 'react';
import type { EveWindow, MbState, MultiboxSettings, Settings } from '../types';
import { getSettings, mbActivate, mbResetLayout, patchSettings, subscribeMbState } from '../api';
import { IconAlert, IconCheck, IconLayers, IconOverlay, IconSettings } from '../icons';
import { PageHead } from '../main/MainWindow';
import { rich, t } from '../i18n';
import { charOf, cycleList, hotkeyFromEvent, normalizeMb, prettyHotkey, RESERVED_HOTKEYS, withChar } from './model';
import { fmtNum } from './fmt';
import '../styles/multibox.css';

export default function MultiboxTab() {
  const [s, setS] = useState<Settings | null>(null);
  const [st, setSt] = useState<MbState | null>(null);
  const [flash, setFlash] = useState<string | null>(null);
  useEffect(() => { getSettings().then(setS).catch(() => {}); }, []);
  useEffect(() => subscribeMbState(setSt), []);
  const m = normalizeMb(s?.multibox);

  const save = (next: MultiboxSettings) => {
    setS((cur) => (cur ? { ...cur, multibox: next } : cur));
    patchSettings({ multibox: next }).catch(() => {});
  };
  const set = (patch: Partial<MultiboxSettings>) => save({ ...m, ...patch });
  const note = (msg: string) => { setFlash(msg); setTimeout(() => setFlash(null), 2200); };

  const windows = st?.windows ?? [];
  const named = windows.filter((w) => w.name);
  const order = cycleList(m.order, named.map((w) => w.name!));
  const sorted: EveWindow[] = [...order.map((n) => named.find((w) => w.name === n)!), ...windows.filter((w) => !w.name)];
  const move = (name: string, d: -1 | 1) => {
    const i = order.indexOf(name);
    const j = i + d;
    if (i < 0 || j < 0 || j >= order.length) return;
    const next = [...order];
    [next[i], next[j]] = [next[j], next[i]];
    // имена, которых сейчас нет среди окон, сохраняем в конце (вернутся на место, когда окно появится)
    set({ order: [...next, ...m.order.filter((n) => !next.some((x) => x.toLowerCase() === n.toLowerCase()))] });
  };

  /** Все занятые сочетания (кроме `self`) — чтобы не назначить одно и то же дважды. */
  const used = (self: string) => {
    const all: [string, string | null][] = [
      ...m.chars.map((c) => [`char:${c.name.toLowerCase()}`, c.hotkey] as [string, string | null]),
      ['next', m.hotkey_next], ['prev', m.hotkey_prev], ['hit', m.hotkey_hit],
    ];
    return all.filter(([k, h]) => k !== self && h).map(([, h]) => h!.toLowerCase());
  };

  const supported = st?.supported ?? true;
  const errs = st?.hotkey_errors ?? [];

  return (
    <div className="page narrow" data-testid="mb-page">
      <PageHead title={t('nav.multibox')} sub={t('mb.sub')}
        right={flash && <span className="toast"><IconCheck size={14} />{flash}</span>} />

      <div className="mb-rule" data-testid="mb-rule"><IconAlert size={18} /><div>{rich('mb.rule')}</div></div>
      {st && !supported && <div className="mb-warn" data-testid="mb-unsupported">{t('mb.unsupported')}</div>}

      <section className="card setting" data-testid="mb-windows">
        <div className="set-ico"><IconLayers size={18} /></div>
        <div className="set-body">
          <h3>{t('mb.windows')}</h3>
          <p>{t('mb.windows_desc')}</p>
          {sorted.length > 0 && <p className="mb-order-note" data-testid="mb-order-note">{t('mb.order_desc')}</p>}
          {sorted.length === 0 ? (
            <p className="muted" data-testid="mb-none">{supported ? t('mb.none') : '—'}</p>
          ) : (
            <table className="mb-table">
              <thead>
                <tr><th>{t('mb.col_order')}</th><th>{t('mb.col_char')}</th><th>{t('mb.col_thumb')}</th><th>{t('mb.col_hotkey')}</th><th /></tr>
              </thead>
              <tbody>
                {sorted.map((w) => {
                  const i = w.name ? order.indexOf(w.name) : -1;
                  const c = w.name ? charOf(m, w.name) : null;
                  return (
                    <tr key={w.id} data-testid="mb-row" data-name={w.name ?? ''}>
                      <td className="ord">
                        {w.name && <>
                          <button className="btn ghost" aria-label={t('mb.up')} title={t('mb.up')} disabled={i <= 0} onClick={() => move(w.name!, -1)}>↑</button>
                          <button className="btn ghost" aria-label={t('mb.down')} title={t('mb.down')} disabled={i < 0 || i >= order.length - 1} onClick={() => move(w.name!, 1)}>↓</button>
                        </>}
                      </td>
                      <td className="mb-name">
                        <b>{i >= 0 && <span className="mb-ord num" data-testid="mb-ord">{i + 1}</span>}{w.name ?? t('mb.login')}</b>
                        <span className="muted">{w.name ? (w.char_id ? t('mb.logs_yes') : t('mb.logs_no')) : t('mb.login_desc')}</span>
                        {!w.name && m.enabled && !m.show_login && <span className="muted" data-testid="mb-login-nothumb">{' · '}{t('mb.login_no_thumb')}</span>}
                        <div className="mb-chips">
                          {w.active && <span className="mb-chip on" data-testid="mb-active">{t('mb.active')}</span>}
                          {w.minimized && <span className="mb-chip">{t('mb.minimized')}</span>}
                          {w.thumb && <span className="mb-chip on">{t('mb.thumb_on')}</span>}
                          {w.combat && (w.combat.hit || w.combat.scram || w.combat.neut) && <span className="mb-chip bad">{t('mb.under_fire')}</span>}
                        </div>
                        {w.combat?.target && <div className="mb-combat">⌖ {w.combat.target} · {t('mb.sec', { n: w.combat.target_s })} · {fmtNum(w.combat.out_dps)}/{t('mb.s')}</div>}
                      </td>
                      <td>
                        {w.name && (
                          <label className="toggle">
                            <input type="checkbox" data-testid="mb-show" checked={c!.show} onChange={(e) => save(withChar(m, w.name!, { show: e.target.checked }))} />
                            <span className="sw" />
                          </label>
                        )}
                      </td>
                      <td>
                        {w.name && <HotkeyInput value={c!.hotkey} taken={used(`char:${w.name.toLowerCase()}`)} testid="mb-hk-char"
                          onChange={(h) => save(withChar(m, w.name!, { hotkey: h }))} />}
                      </td>
                      <td>
                        <button className="btn sm" data-testid="mb-go" disabled={!supported || w.active}
                          onClick={() => mbActivate(w.id).catch(() => {})}>{t('mb.go')}</button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </section>

      <section className="card setting" data-testid="mb-thumbs">
        <div className="set-ico"><IconOverlay size={18} /></div>
        <div className="set-body">
          <h3>{t('mb.thumbs')}</h3>
          <p>{t('mb.thumbs_desc')}</p>
          <div className="toggles">
            {([
              ['enabled', 'mb.opt_enabled'], ['labels', 'mb.opt_labels'], ['always_on_top', 'mb.opt_top'], ['locked', 'mb.opt_locked'],
              ['hide_active', 'mb.opt_hide_active'], ['hide_inactive', 'mb.opt_hide_inactive'], ['keep_ratio', 'mb.opt_ratio'],
              ['show_login', 'mb.opt_show_login'],
            ] as const).map(([k, key]) => (
              <label className="toggle" key={k}>
                <input type="checkbox" data-testid={`mb-opt-${k}`} checked={!!m[k]} disabled={!supported && k !== 'enabled'}
                  onChange={(e) => set({ [k]: e.target.checked } as Partial<MultiboxSettings>)} />
                <span className="sw" />{t(key)}
              </label>
            ))}
          </div>
          <div className="field-row">
            <span>{t('mb.opacity')}</span>
            <input type="range" className="range" min={0.2} max={1} step={0.05} value={m.opacity} data-testid="mb-opacity"
              onChange={(e) => set({ opacity: Number(e.target.value) })}
              style={{ ['--p' as string]: `${((m.opacity - 0.2) / 0.8) * 100}%` }} />
            <span className="num range-val">{Math.round(m.opacity * 100)}%</span>
          </div>
          <div className="field-row" style={{ marginTop: 12 }}>
            <button className="btn" data-testid="mb-reset" disabled={!supported}
              onClick={() => mbResetLayout().then(() => note(t('mb.reset_done'))).catch(() => {})}>{t('mb.reset')}</button>
          </div>
        </div>
      </section>
      <section className="card setting" data-testid="mb-hotkeys">
        <div className="set-ico"><IconSettings size={18} /></div>
        <div className="set-body">
          <h3>{t('mb.hotkeys')}</h3>
          <p>{rich('mb.hotkeys_desc')}</p>
          {([['next', 'hotkey_next'], ['prev', 'hotkey_prev'], ['hit', 'hotkey_hit']] as const).map(([k, f]) => (
            <div className="mb-hk-row" key={k}>
              <span>{t(`mb.hk_${k}`)}</span>
              <HotkeyInput value={m[f]} taken={used(k)} testid={`mb-hk-${k}`} onChange={(h) => set({ [f]: h } as Partial<MultiboxSettings>)} />
            </div>
          ))}
          {errs.length > 0 && (
            <ul className="mb-errs" data-testid="mb-hk-errors">
              {errs.map((e, i) => (
                <li key={i}>{prettyHotkey(e.hotkey)}: {e.error.startsWith('taken') ? t('mb.err_taken') : t(`mb.err_${e.error}`)}</li>
              ))}
            </ul>
          )}
        </div>
      </section>

    </div>
  );
}

/** Поле записи сочетания: клик → нажать сочетание (Esc — отмена, Backspace/Delete — очистить). */
function HotkeyInput({ value, onChange, taken, testid }: { value: string | null; onChange: (v: string | null) => void; taken: string[]; testid: string }) {
  const [rec, setRec] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    if (!rec) return;
    const on = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === 'Escape') { setRec(false); return; }
      if ((e.code === 'Backspace' || e.code === 'Delete') && !e.ctrlKey && !e.altKey && !e.shiftKey) { setRec(false); setErr(null); onChange(null); return; }
      const h = hotkeyFromEvent(e);
      if (!h) return; // только модификатор — ждём клавишу
      if (RESERVED_HOTKEYS.includes(h)) { setErr(t('mb.err_reserved')); setRec(false); return; }
      if (taken.includes(h.toLowerCase())) { setErr(t('mb.err_duplicate')); setRec(false); return; }
      setErr(null);
      setRec(false);
      onChange(h);
    };
    window.addEventListener('keydown', on, true);
    return () => window.removeEventListener('keydown', on, true);
  }, [rec, taken, onChange]);
  return (
    <span>
      <button type="button" data-testid={testid} className={`hk${rec ? ' rec' : ''}${!value && !rec ? ' unset' : ''}`}
        onClick={() => { setErr(null); setRec(!rec); }} onBlur={() => setRec(false)}>
        {rec ? t('mb.hk_press') : value ? prettyHotkey(value) : t('mb.hk_none')}
      </button>
      {value && !rec && <button type="button" className="btn ghost sm hk-x" aria-label={t('mb.hk_clear')} title={t('mb.hk_clear')} onClick={() => onChange(null)}>×</button>}
      {err && <span className="hint bad" data-testid={`${testid}-err`}><i />{err}</span>}
    </span>
  );
}
