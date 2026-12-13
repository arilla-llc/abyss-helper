// Настройки: блок «EVE API (ESI)» и «Фиты».
import { Fragment, useEffect, useMemo, useState } from 'react';
import type { EsiAppInfo, EsiCharacter, Fitting, HistoryInfo, Settings } from '../types';
import { esiAppInfo, esiCharacters, esiFittings, esiLogin, esiLogout, esiSyncNow, patchSettings, subscribeEsi } from '../api';
import { fmtAgo, fmtTime } from '../format';
import { rich, t } from '../i18n';
import { esiError } from '../rust';
import { IconChevron, IconLayers, IconWallet } from '../icons';
import { Segmented } from './MainWindow';

const SCOPES: Record<string, string> = {
  'esi-assets.read_assets.v1': 'assets',
  'esi-wallet.read_character_wallet.v1': 'wallet',
  'esi-location.read_location.v1': 'location',
  'esi-killmails.read_killmails.v1': 'killmails',
  'esi-location.read_ship_type.v1': 'ship',
  'esi-fittings.read_fittings.v1': 'fittings',
  'esi-ui.open_window.v1': 'ui', // опциональное — только по «Поддержать ISK → Открыть в игре»
};
const scopeLabel = (s: string) => t(`esi.scope.${SCOPES[s]}`);
const SCOPE_FITTINGS = 'esi-fittings.read_fittings.v1';

const nowIso = (now: string | undefined) => now ?? new Date().toISOString().slice(0, 19);

export function EsiSection({ settings, now, onSaved, flash }: {
  settings: Settings | null; now?: string; onSaved: (s: Settings) => void; flash: (msg: string) => void;
}) {
  const [clientId, setClientId] = useState('');
  const [contact, setContact] = useState('');
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [busy, setBusy] = useState<'login' | 'sync' | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [help, setHelp] = useState(false);
  const [info, setInfo] = useState<EsiAppInfo | null>(null);
  const [adv, setAdv] = useState(false);

  useEffect(() => {
    if (!settings) return;
    setClientId(settings.esi_client_id ?? '');
    setContact(settings.esi_contact ?? '');
  }, [settings?.esi_client_id, settings?.esi_contact]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { esiAppInfo().then(setInfo).catch(() => setInfo({ builtin_client_id: false, default_contact: '' })); }, []);

  useEffect(() => {
    esiCharacters().then(setChars).catch(() => {});
    return subscribeEsi(setChars);
  }, []);

  const savedId = settings?.esi_client_id ?? '';
  const builtin = info?.builtin_client_id ?? false;
  const canLogin = builtin || !!savedId;
  const dirty = clientId.trim() !== savedId || contact.trim() !== (settings?.esi_contact ?? '');

  const save = async () => {
    const next = await patchSettings({ esi_client_id: clientId.trim() || null, esi_contact: contact.trim() || null });
    onSaved(next);
    flash(t('esi.saved'));
  };

  const login = async () => {
    setErr(null);
    setBusy('login');
    try {
      const c = await esiLogin();
      setChars(await esiCharacters());
      flash(t('esi.connected', { name: c.name }));
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(null);
    }
  };

  const sync = async () => {
    setErr(null);
    setBusy('sync');
    try { setChars(await esiSyncNow()); } catch (e) { setErr(String(e)); } finally { setBusy(null); }
  };

  const logout = async (c: EsiCharacter) => {
    await esiLogout(c.char_id);
    setChars(await esiCharacters());
    flash(t('esi.disconnected', { name: c.name }));
  };

  const now_ = nowIso(now);
  const cacheWait = chars.length > 0 && chars.every((c) => c.next_sync != null && c.next_sync > now_ && !c.error);
  const syncBtn = chars.length > 0 && (
    <button className="btn ghost" onClick={sync} disabled={busy != null || cacheWait} title={cacheWait ? t('esi.cache_wait') : undefined}>
      {busy === 'sync' ? t('esi.syncing') : t('esi.sync_now')}
    </button>
  );

  return (
    <section className="card setting">
      <div className="set-ico"><IconWallet size={18} /></div>
      <div className="set-body">
        <h3>EVE API (ESI)</h3>
        <p>
          {t('esi.desc')}
        </p>

        {builtin && (
          <div className="field-row">
            <button className="btn primary" onClick={login} disabled={busy != null}>
              {busy === 'login' ? t('esi.waiting') : t('esi.login')}
            </button>
            {syncBtn}
          </div>
        )}

        {builtin && (
          <button className="link-btn" onClick={() => setAdv(!adv)}>
            <IconChevron size={13} className={adv ? 'rot' : ''} />{t('esi.advanced')}
          </button>
        )}
        {(!builtin || adv) && (
          <>
            {builtin && <p className="muted">{t('esi.adv_note')}</p>}
            <button className="link-btn" onClick={() => setHelp(!help)}>
              <IconChevron size={13} className={help ? 'rot' : ''} />{t('esi.howto')}
            </button>
            {help && (
              <ol className="steps-list">
                <li>{rich('esi.step1')}</li>
                <li>{rich('esi.step2')}</li>
                <li>Callback URL: <code>http://localhost:8765/callback</code></li>
                <li>
                  {t('esi.step4')}
                  <span className="scope-chips">{Object.keys(SCOPES).map((s) => <code key={s}>{s}</code>)}</span>
                </li>
                <li>{rich('esi.step5')}</li>
              </ol>
            )}

            <div className="esi-fields">
              <label className="lbl">Client ID</label>
              <input className="input mono" value={clientId} onChange={(e) => setClientId(e.target.value)} placeholder={builtin ? t('esi.ph_builtin') : t('esi.ph_id')} spellCheck={false} />
              <label className="lbl">{t('esi.contact')}</label>
              <input className="input" value={contact} onChange={(e) => setContact(e.target.value)} placeholder={info?.default_contact ? t('esi.ph_contact_def', { c: info.default_contact }) : t('esi.ph_contact')} spellCheck={false} />
            </div>
            <div className="field-row">
              <button className="btn" onClick={save} disabled={!dirty}>{t('common.save')}</button>
              {!builtin && (
                <button className="btn primary" onClick={login} disabled={!savedId || busy != null}>
                  {busy === 'login' ? t('esi.waiting') : t('esi.login')}
                </button>
              )}
              {!builtin && syncBtn}
            </div>
            {!canLogin && <span className="hint"><i />{t('esi.save_first')}</span>}
          </>
        )}
        {busy === 'login' && <span className="hint"><i />{t('esi.confirm')}</span>}
        {err && <span className="hint bad"><i />{err}</span>}

        {chars.length > 0 && (
          <div className="esi-chars">
            {chars.map((c) => {
              const missing = Object.keys(SCOPES).filter((s) => s !== 'esi-ui.open_window.v1' && !c.scopes.includes(s)).map(scopeLabel);
              const err = c.error ? esiError(c.error) : null;
              return (
                <div className="esi-char" key={c.char_id}>
                  <span className="ava">{c.name.split(' ').map((w) => w[0]).slice(0, 2).join('')}</span>
                  <div className="esi-char-body">
                    <b>{c.name}</b>
                    <span className="muted">
                      {c.last_sync ? t('esi.synced', { ago: fmtAgo(c.last_sync, now_) }) : t('esi.never')}
                      {c.next_sync && !c.error && <> · {t('esi.next', { t: fmtTime(c.next_sync) })}</>}
                    </span>
                    {c.history && <span className="esi-hist">{historyLine(c.history)}</span>}
                    {c.last_requests != null && <span className="muted small">{t('esi.requests', { n: c.last_requests })}</span>}
                    {err && <span className="esi-err" data-raw={err.raw ? '' : undefined} data-raw-title="" title={c.error ?? undefined}>{err.text}</span>}
                    {missing.length > 0 && !c.error && <span className="muted small">{t('esi.missing', { list: missing.join(', ') })}</span>}
                  </div>
                  <button className="btn ghost" onClick={() => logout(c)}>{t('esi.logout')}</button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}

function historyLine(h: HistoryInfo) {
  if (h.deals === 0) return t('esi.hist_none');
  return t('esi.hist', { deals: t('esi.deals', { n: h.deals }), days: t('esi.days', { n: h.days }) })
    + (h.events ? t('esi.hist_events', { n: h.events }) : '');
}

const SLOT_ORDER: [string, string][] = [
  ['HiSlot', 'fit.high'], ['MedSlot', 'fit.med'], ['LoSlot', 'fit.low'], ['RigSlot', 'fit.rig'],
  ['SubSystemSlot', 'fit.sub'], ['ServiceSlot', 'fit.service'], ['DroneBay', 'fit.drones'], ['FighterBay', 'fit.fighters'], ['Cargo', 'fit.cargo_bay'],
];

function groupFit(f: Fitting) {
  const groups = new Map<string, Map<string, number>>();
  for (const it of f.items) {
    const slot = SLOT_ORDER.find(([p]) => it.flag.startsWith(p))?.[1] ?? 'fit.other';
    const g = groups.get(slot) ?? new Map<string, number>();
    g.set(it.name, (g.get(it.name) ?? 0) + it.quantity);
    groups.set(slot, g);
  }
  return [...SLOT_ORDER.map(([, l]) => l), 'fit.other'].filter((l) => groups.has(l)).map((l) => [t(l), [...groups.get(l)!.entries()]] as const);
}

/** Сохранённые фиты (только чтение). Показывается, если у кого-то есть право на фиты. */
export function FittingsSection() {
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [who, setWho] = useState(0);
  const [fits, setFits] = useState<Fitting[] | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    const apply = (l: EsiCharacter[]) => setChars(l.filter((c) => c.scopes.includes(SCOPE_FITTINGS)));
    esiCharacters().then(apply).catch(() => {});
    return subscribeEsi(apply);
  }, []);
  const cur = useMemo(() => chars.find((c) => c.char_id === who) ?? chars[0], [chars, who]);
  useEffect(() => {
    if (!cur) return;
    setFits(null);
    setErr(null);
    esiFittings(cur.char_id).then(setFits).catch((e) => { setErr(String(e)); setFits([]); });
  }, [cur?.char_id]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!cur) return null;
  return (
    <section className="card setting">
      <div className="set-ico"><IconLayers size={18} /></div>
      <div className="set-body">
        <h3>{t('esi.fits')}</h3>
        <p>{t('esi.fits_desc')}</p>
        {chars.length > 1 && (
          <div className="field-row"><Segmented value={cur.char_id} onChange={setWho} options={chars.map((c) => ({ v: c.char_id, label: c.name }))} /></div>
        )}
        {err && <span className="hint bad"><i />{err}</span>}
        {fits == null ? <span className="muted">{t('common.loading')}</span> : fits.length === 0 ? <span className="muted">{t('esi.no_fits')}</span> : (
          <div className="fits">
            {fits.map((f) => (
              <Fragment key={f.fitting_id}>
                <button className={`fit-row${open === f.fitting_id ? ' open' : ''}`} onClick={() => setOpen(open === f.fitting_id ? null : f.fitting_id)}>
                  <IconChevron size={14} className="chev" />
                  <b>{f.ship_name}</b>
                  <span>{f.name}</span>
                  <span className="muted">{t('esi.positions', { n: f.items.length })}</span>
                </button>
                {open === f.fitting_id && (
                  <div className="fit-detail">
                    {f.description && <p className="muted">{f.description}</p>}
                    {groupFit(f).map(([slot, list]) => (
                      <div className="fit-slot" key={slot}>
                        <span className="lbl">{slot}</span>
                        <div>{list.map(([n, q]) => <div key={n}>{q > 1 && <span className="num muted">{q}× </span>}{n}</div>)}</div>
                      </div>
                    ))}
                  </div>
                )}
              </Fragment>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
