// Настройки: блок «EVE API (ESI)».
import { useEffect, useState } from 'react';
import type { EsiAppInfo, EsiCharacter, HistoryInfo, Settings } from '../types';
import { esiAppInfo, esiCharacters, esiLogin, esiLogout, esiSyncNow, patchSettings, subscribeEsi } from '../api';
import { fmtAgo, fmtTime } from '../format';
import { rich, t } from '../i18n';
import { esiError } from '../rust';
import { IconChevron, IconWallet } from '../icons';
import { ALL_SCOPES, EsiScopesInfo, REQUIRED_SCOPES, scopeLabel } from './EsiScopes';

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
        {chars.length === 0 && <EsiScopesInfo brief />}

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
                  <span className="scope-chips">{ALL_SCOPES.map(([s]) => <code key={s}>{s}</code>)}</span>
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
              const missing = REQUIRED_SCOPES.map(([s]) => s).filter((s) => !c.scopes.includes(s)).map(scopeLabel);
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
        {chars.length > 0 && <EsiScopesInfo />}
      </div>
    </section>
  );
}

function historyLine(h: HistoryInfo) {
  if (h.deals === 0) return t('esi.hist_none');
  return t('esi.hist', { deals: t('esi.deals', { n: h.deals }), days: t('esi.days', { n: h.days }) })
    + (h.events ? t('esi.hist_events', { n: h.events }) : '');
}

