// Настройки: «Обмен результатами» (Sharing). Все запросы к серверу — в Rust (команды share_*).
import { useEffect, useState } from 'react';
import type React from 'react';
import type { EsiCharacter, Settings, ShareBlocks, ShareInfo, ShareMode } from '../types';
import {
  esiCharacters, exportRuns, getSettings, patchSettings, shareConnect, shareDeleteMe, shareDisconnect, shareInfo, shareMe,
  shareOpenSite, shareSetName, sharingOf, subscribeShare,
} from '../api';
import { fmtNum } from '../format';
import { rich, t } from '../i18n';
import { IconDownload, IconGlobe, IconShare } from '../icons';

/** Код ошибки из Rust → текст; `raw` — исходная часть (сеть, ответ сервера), показывается как есть. */
/** Сервер не принял забег: квота забегов аккаунта (в час / в сутки / всего) исчерпана — повторов не будет. */
export const isShareQuota = (e: string | null | undefined) => e != null && /^quota_(hour|day|total)$/.test(e);

export function shareError(e: unknown): { text: string; raw: string | null } {
  const s = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
  if (isShareQuota(s)) return { text: t('share.err.quota'), raw: null };
  const [code, ...rest] = s.split(': ');
  const raw = rest.length ? rest.join(': ') : null;
  const known = ['no_server', 'bad_server_url', 'not_connected', 'name_taken', 'name_invalid', 'unauthorized', 'forbidden',
    'rate_limited', 'unavailable', 'network', 'server', 'esi', 'not_shareable', 'reconnect'];
  if (known.includes(code)) return { text: t(`share.err.${code}`), raw };
  return { text: t('share.err.other'), raw: s };
}

export function ShareErr({ e, testid }: { e: unknown; testid?: string }) {
  const x = shareError(e);
  return (
    <span className="hint bad" data-testid={testid ?? 'share-err'}>
      <i />{x.text}{x.raw && <span className="muted small" data-raw> ({x.raw})</span>}
    </span>
  );
}

/** Порядок карточек режима: по умолчанию — «Не делиться». */
export const SHARE_MODES: ShareMode[] = ['off', 'ask', 'always'];
export const SHARE_BLOCKS = ['combat', 'fit', 'loot'] as const;

/** Имя сервера для текста («abysshelper.com»). */
const hostOf = (url: string | null | undefined) => { try { return url ? new URL(url).host : ''; } catch { return ''; } };

/** Галочки блоков пакета (бой / фит / лут) с пояснениями. `prefix` — префикс data-testid. */
export function ShareBlocksPicker({ value, onChange, prefix = 'share-block', extra }: {
  value: ShareBlocks; onChange: (b: ShareBlocks) => void; prefix?: string; extra?: (k: keyof ShareBlocks) => React.ReactNode;
}) {
  return (
    <div className="toggles share-blocks">
      {SHARE_BLOCKS.map((k) => (
        <label className="toggle" key={k}>
          <input type="checkbox" checked={value[k]} data-testid={`${prefix}-${k}`} onChange={(e) => onChange({ ...value, [k]: e.target.checked })} />
          <span className="sw" />
          <span><b>{t(`share.block.${k}`)}</b><span className="muted small"> — {extra ? extra(k) : t(`share.block_d.${k}`)}</span></span>
        </label>
      ))}
    </div>
  );
}

/** «Всегда уходит / никогда не уходит» — одинаково в настройках и в окне ручной отправки. */
export function ShareAlwaysNever() {
  return (
    <div className="share-what" data-testid="share-what">
      <div><b>{t('share.base_head')}</b> {t('share.base_list')}</div>
      <div data-testid="share-never"><b>{t('share.never_head')}</b> {t('share.never_list')}</div>
    </div>
  );
}

/**
 * Подключение к серверу: понятный текст, что именно произойдёт, выбор персонажа и кнопка.
 * `mode` — режим, который будет действовать после подключения (`off` — подключение из ручной отправки).
 */
export function ShareConnectBox({ info, mode, label, onDone, onCancel }: {
  info: ShareInfo | null; mode: ShareMode; label: string; onDone: (i: ShareInfo) => void | Promise<void>; onCancel?: () => void;
}) {
  const [chars, setChars] = useState<EsiCharacter[] | null>(null);
  const [pick, setPick] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<unknown>(null);
  useEffect(() => {
    esiCharacters().then((l) => {
      const ok = l.filter((c) => !c.error);
      setChars(ok);
      setPick((p) => p ?? ok[0]?.char_id ?? null);
    }).catch(() => setChars([]));
  }, []);
  const noServer = info != null && !info.server_url;
  const who = chars?.find((c) => c.char_id === pick);
  const go = async () => {
    if (pick == null) return;
    setErr(null); setBusy(true);
    try { await onDone(await shareConnect(pick, mode)); } catch (e) { setErr(e); } finally { setBusy(false); }
  };
  return (
    <div className="share-connect" data-testid="share-connect-box">
      <b>{t('share.connect_h')}</b>
      {noServer ? (
        <span className="hint bad" data-testid="share-no-server"><i />{t('share.no_server')}</span>
      ) : chars && chars.length === 0 ? (
        <span className="muted" data-testid="share-need-esi">{t('share.need_esi')}</span>
      ) : (
        <>
          <ol className="share-steps" data-testid="share-connect-steps">
            <li>{rich('share.connect_1', { name: who?.name ?? '…', server: hostOf(info?.server_url) })}</li>
            <li>{t('share.connect_2')}</li>
            <li>{t('share.connect_3')}</li>
            <li data-testid="share-connect-after">{t(`share.connect_after.${mode}`)}</li>
          </ol>
          <div className="field-row wrap">
            {chars && chars.length > 1 && (
              <select className="input select" value={pick ?? ''} onChange={(e) => setPick(Number(e.target.value))} data-testid="share-char" title={t('share.connect_char')}>
                {chars.map((c) => <option key={c.char_id} value={c.char_id}>{c.name}</option>)}
              </select>
            )}
            <button className="btn primary" onClick={go} disabled={busy || pick == null} data-testid="share-connect">{busy ? t('share.connecting') : label}</button>
            {onCancel && <button className="btn ghost" onClick={onCancel} disabled={busy} data-testid="share-connect-cancel">{t('share.cancel')}</button>}
          </div>
        </>
      )}
      {noServer && onCancel && <div className="field-row"><button className="btn ghost" onClick={onCancel} data-testid="share-connect-cancel">{t('share.cancel')}</button></div>}
      {err != null && <ShareErr e={err} />}
    </div>
  );
}

export function ShareSection({ settings, onSaved, flash }: {
  settings: Settings | null; onSaved: (s: Settings) => void; flash: (msg: string) => void;
}) {
  const [info, setInfo] = useState<ShareInfo | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<unknown>(null);
  const [name, setName] = useState('');
  const [nameErr, setNameErr] = useState<unknown>(null);
  const [me, setMe] = useState<Record<string, unknown> | null>(null);
  const [confirmDel, setConfirmDel] = useState(false);
  /** Режим, выбранный до подключения: показываем, что произойдёт, и ждём подтверждения. */
  const [pending, setPending] = useState<ShareMode | null>(null);
  const sh = sharingOf(settings);

  const reload = () => shareInfo().then((i) => { setInfo(i); setName(i.display_name ?? ''); }).catch(() => {});
  useEffect(() => {
    reload();
    return subscribeShare(reload);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const refreshSettings = async () => onSaved(await getSettings());
  const run = async (what: string, f: () => Promise<unknown>) => {
    setErr(null);
    setBusy(what);
    try { await f(); await refreshSettings(); await reload(); } catch (e) { setErr(e); } finally { setBusy(null); }
  };
  const patch = async (p: Partial<typeof sh>) => onSaved(await patchSettings({ sharing: { ...sh, ...p } }));

  const connected = !!info?.connected;
  const noServer = info != null && !info.server_url;
  /** Действующий режим: без подключения ничего не уходит — «Не делиться». */
  const mode: ShareMode = connected ? sh.mode : 'off';
  const pickMode = (m: ShareMode) => {
    setErr(null);
    if (connected) { setPending(null); if (m !== sh.mode) patch({ mode: m }).catch(setErr); return; }
    // не подключено: «Не делиться» — как есть; иначе сначала объяснить подключение
    setPending(m === 'off' ? null : m);
  };
  const onConnected = async (i: ShareInfo) => {
    setPending(null);
    setInfo(i); setName(i.display_name ?? '');
    await refreshSettings();
    flash(t('share.connected', { name: i.public_name ?? '' }));
  };
  const disconnect = () => run('disconnect', async () => { await shareDisconnect(); setMe(null); flash(t('share.disconnected')); });
  const delMe = () => run('delete', async () => { await shareDeleteMe(); setMe(null); setConfirmDel(false); flash(t('share.deleted')); });
  const showMe = () => run('me', async () => setMe(me ? null : await shareMe()));
  const saveName = async (n: string | null) => {
    setNameErr(null);
    setBusy('name');
    try { const i = await shareSetName(n); setInfo(i); setName(i.display_name ?? ''); await refreshSettings(); flash(t('share.name_saved')); }
    catch (e) { setNameErr(e); } finally { setBusy(null); }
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

  const shown = pending ?? mode;
  return (
    <section className="card setting" data-testid="share-card">
      <div className="set-ico"><IconShare size={18} /></div>
      <div className="set-body">
        <h3>{t('share.title')}</h3>
        <p>{t('share.desc')}</p>

        <span className="share-h">{t('share.mode_h')}</span>
        <div className="share-modes" role="radiogroup" aria-label={t('share.mode_h')} data-testid="share-modes" data-mode={mode}>
          {SHARE_MODES.map((m) => (
            <button key={m} type="button" role="radio" aria-checked={shown === m} className={`share-mode${shown === m ? ' on' : ''}${pending === m ? ' pending' : ''}`}
              disabled={busy != null || (m !== 'off' && noServer && !connected)} onClick={() => pickMode(m)} data-testid={`share-mode-${m}`}>
              <i className="radio" />
              <span className="share-mode-t">{t(`share.mode.${m}`)}{m === 'off' && <small>{t('share.mode_default')}</small>}</span>
              <span className="share-mode-d">{t(`share.mode_d.${m}`)}</span>
            </button>
          ))}
        </div>
        {noServer && <span className="hint bad" data-testid="share-no-server"><i />{t('share.no_server')}</span>}
        {connected && mode === 'off' && <span className="muted small" data-testid="share-off-note">{t('share.mode_keep')}</span>}
        {!connected && pending == null && !noServer && <span className="muted small" data-testid="share-not-connected">{t('share.not_connected_note')}</span>}
        {pending != null && !connected && (
          <ShareConnectBox info={info} mode={pending} label={t('share.connect_btn')} onDone={onConnected} onCancel={() => setPending(null)} />
        )}

        <span className="share-h">{t('share.blocks_h')}</span>
        <div className="share-include" data-testid="share-include">
          <ShareBlocksPicker value={sh.blocks} onChange={(b) => { patch({ blocks: b }).catch(setErr); }} />
          <ShareAlwaysNever />
          <span className="muted small">{t('share.blocks_note')}</span>
        </div>

        {connected && info && (
          <div className="share-on" data-testid="share-on">
            <span className="share-h">{t('share.server_h')}</span>
            <div className="share-who" data-testid="share-who">
              {rich('share.you_are', { name: info.public_name ?? '' })}
              {info.char_name && <span className="muted"> · {t('share.via', { name: info.char_name })}</span>}
            </div>
            {info.forbidden && <span className="hint bad" data-testid="share-forbidden"><i />{t('share.err.forbidden')}</span>}
            {info.reconnect && (
              <div className="field-row wrap">
                <span className="hint bad" data-testid="share-reconnect"><i />{t('share.reconnect')}</span>
                <button className="btn sm" onClick={() => setPending(sh.mode)} data-testid="share-reconnect-btn">{t('share.reconnect_btn')}</button>
              </div>
            )}
            {info.reconnect && pending != null && (
              <ShareConnectBox info={info} mode={pending} label={t('share.reconnect_btn')} onDone={onConnected} onCancel={() => setPending(null)} />
            )}
            <div className="share-grid">
              <span className="lbl">{t('share.display_name')}</span>
              <div className="field-col">
                <div className="field-row">
                  <input className="input" value={name} maxLength={24} placeholder={info.pseudonym ?? ''} onChange={(e) => setName(e.target.value)}
                    onKeyDown={(e) => { if (e.key === 'Enter') saveName(name.trim() || null); }} data-testid="share-name" spellCheck={false} />
                  <button className="btn" disabled={busy != null || name.trim() === (info.display_name ?? '')} onClick={() => saveName(name.trim() || null)} data-testid="share-name-save">{t('common.save')}</button>
                  {info.display_name && <button className="btn ghost" disabled={busy != null} onClick={() => saveName(null)} data-testid="share-name-reset">{t('share.name_reset', { p: info.pseudonym ?? '' })}</button>}
                </div>
                <span className="muted small">{t('share.name_hint')}</span>
                {nameErr != null && <ShareErr e={nameErr} testid="share-name-err" />}
              </div>
            </div>

            <div className="share-status muted small" data-testid="share-status">
              {t('share.counts', { sent: fmtNum(info.counts.sent), queued: fmtNum(info.counts.queued), error: fmtNum(info.counts.error) })}
              {info.last_error && (isShareQuota(info.last_error)
                ? <> · <span data-testid="share-last-quota">{t('share.err.quota')}</span></>
                : <> · <span data-raw>{info.last_error}</span></>)}
            </div>

            <div className="field-row wrap">
              <button className="btn" onClick={() => shareOpenSite().catch(setErr)} data-testid="share-site"><IconGlobe size={15} />{t('share.site')}</button>
              <button className="btn ghost" onClick={showMe} disabled={busy != null} data-testid="share-me">{busy === 'me' ? '…' : t('share.what_stored')}</button>
              <button className="btn ghost" onClick={disconnect} disabled={busy != null} data-testid="share-disconnect">{t('share.disconnect')}</button>
              <button className="btn ghost danger" onClick={() => setConfirmDel(true)} disabled={busy != null} data-testid="share-delete">{t('share.delete')}</button>
            </div>

            {confirmDel && (
              <div className="share-confirm" data-testid="share-delete-confirm">
                <span>{t('share.delete_q')}</span>
                <div className="field-row">
                  <button className="btn danger" onClick={delMe} disabled={busy != null} data-testid="share-delete-yes">{busy === 'delete' ? '…' : t('share.delete_yes')}</button>
                  <button className="btn ghost" onClick={() => setConfirmDel(false)} data-testid="share-delete-no">{t('share.cancel')}</button>
                </div>
              </div>
            )}

            {me && <MeView me={me} />}
          </div>
        )}

        {err != null && <ShareErr e={err} />}

        <div className="field-row">
          <button className="btn" onClick={doExport}><IconDownload size={15} />{t('set.export')}</button>
        </div>
      </div>
    </section>
  );
}

/** «Что хранится»: сводка ответа GET /v1/me и сам JSON. */
function MeView({ me }: { me: Record<string, unknown> }) {
  const ch = (me.character ?? {}) as Record<string, unknown>;
  const keys = Array.isArray(me.api_keys) ? me.api_keys.length : 0;
  const not = Array.isArray(me.not_stored) ? (me.not_stored as string[]) : [];
  const row = (k: string, v: unknown) => (
    <><span className="lbl">{t(`share.me.${k}`)}</span><span data-raw>{v == null || v === '' ? '—' : String(v)}</span></>
  );
  return (
    <div className="share-me" data-testid="share-me-view">
      <div className="share-me-grid">
        {row('public', me.public_name)}
        {row('runs', me.runs_count)}
        {row('fits', me.fits)}
        {row('character', ch.name)}
        {row('created', me.created_at)}
        {row('keys', keys)}
      </div>
      <span className="muted small">{t('share.me.char_note')}</span>
      {not.length > 0 && <span className="muted small">{t('share.me.not_stored')} <span data-raw>{not.join(', ')}</span></span>}
      <details>
        <summary>{t('share.me.json')}</summary>
        <pre className="share-json" data-raw>{JSON.stringify(me, null, 2)}</pre>
      </details>
    </div>
  );
}
