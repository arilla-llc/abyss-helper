// Настройки: «Обмен результатами» (Sharing). Все запросы к серверу — в Rust (команды share_*).
import { useEffect, useState } from 'react';
import type { EsiCharacter, Settings, ShareBlocks, ShareInfo, ShareMode } from '../types';
import {
  esiCharacters, exportRuns, getSettings, patchSettings, shareConnect, shareDeleteMe, shareDisconnect, shareInfo, shareMe,
  shareOpenSite, shareSetName, sharingOf, subscribeShare,
} from '../api';
import { fmtNum } from '../format';
import { rich, t } from '../i18n';
import { IconChevron, IconDownload, IconGlobe, IconShare } from '../icons';
import { Segmented } from './MainWindow';

/** Код ошибки из Rust → текст; `raw` — исходная часть (сеть, ответ сервера), показывается как есть. */
export function shareError(e: unknown): { text: string; raw: string | null } {
  const s = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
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

const MODES: ShareMode[] = ['ask', 'always', 'off'];

export function ShareSection({ settings, onSaved, flash }: {
  settings: Settings | null; onSaved: (s: Settings) => void; flash: (msg: string) => void;
}) {
  const [info, setInfo] = useState<ShareInfo | null>(null);
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [pick, setPick] = useState<number | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<unknown>(null);
  const [name, setName] = useState('');
  const [nameErr, setNameErr] = useState<unknown>(null);
  const [me, setMe] = useState<Record<string, unknown> | null>(null);
  const [confirmDel, setConfirmDel] = useState(false);
  const [adv, setAdv] = useState(false);
  const [server, setServer] = useState('');
  const sh = sharingOf(settings);

  const reload = () => shareInfo().then((i) => { setInfo(i); setName(i.display_name ?? ''); }).catch(() => {});
  useEffect(() => {
    reload();
    esiCharacters().then((l) => {
      const ok = l.filter((c) => !c.error);
      setChars(ok);
      setPick((p) => p ?? ok[0]?.char_id ?? null);
    }).catch(() => {});
    return subscribeShare(reload);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { setServer(sh.server_url); }, [sh.server_url]);

  const refreshSettings = async () => onSaved(await getSettings());
  const run = async (what: string, f: () => Promise<unknown>) => {
    setErr(null);
    setBusy(what);
    try { await f(); await refreshSettings(); await reload(); } catch (e) { setErr(e); } finally { setBusy(null); }
  };
  const patch = async (p: Partial<typeof sh>) => onSaved(await patchSettings({ sharing: { ...sh, ...p } }));

  const connect = () => pick != null && run('connect', async () => { const i = await shareConnect(pick); flash(t('share.connected', { name: i.public_name ?? '' })); });
  const disconnect = () => run('disconnect', async () => { await shareDisconnect(); setMe(null); flash(t('share.disconnected')); });
  const delMe = () => run('delete', async () => { await shareDeleteMe(); setMe(null); setConfirmDel(false); flash(t('share.deleted')); });
  const showMe = () => run('me', async () => setMe(me ? null : await shareMe()));
  const saveName = async (n: string | null) => {
    setNameErr(null);
    setBusy('name');
    try { const i = await shareSetName(n); setInfo(i); setName(i.display_name ?? ''); await refreshSettings(); flash(t('share.name_saved')); }
    catch (e) { setNameErr(e); } finally { setBusy(null); }
  };
  const saveServer = () => patch({ server_url: server.trim() }).then(reload);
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

  const connected = !!info?.connected;
  const noServer = info != null && !info.server_url;
  const advOpen = adv || noServer;
  const blockToggle = (k: keyof ShareBlocks) => (
    <label className="toggle" key={k}>
      <input type="checkbox" checked={sh.blocks[k]} data-testid={`share-block-${k}`}
        onChange={(e) => patch({ blocks: { ...sh.blocks, [k]: e.target.checked } })} />
      <span className="sw" />{t(`share.block.${k}`)}<span className="muted small"> — {t(`share.block_d.${k}`)}</span>
    </label>
  );

  return (
    <section className="card setting" data-testid="share-card">
      <div className="set-ico"><IconShare size={18} /></div>
      <div className="set-body">
        <h3>{t('share.title')}</h3>
        <p>{t('share.desc')}</p>

        <div className="share-what" data-testid="share-what">
          <div><b>{t('share.sent_head')}</b> {t('share.sent_list')}</div>
          <div><b>{t('share.never_head')}</b> {t('share.never_list')}</div>
        </div>

        {!connected && (
          <div className="share-connect">
            {info?.reconnect && <span className="hint bad" data-testid="share-reconnect"><i />{t('share.reconnect')}</span>}
            {noServer && <span className="hint bad" data-testid="share-no-server"><i />{t('share.no_server')}</span>}
            {chars.length === 0 ? (
              <span className="muted" data-testid="share-need-esi">{t('share.need_esi')}</span>
            ) : (
              <div className="field-row">
                {chars.length > 1 && (
                  <select className="input select" value={pick ?? ''} onChange={(e) => setPick(Number(e.target.value))} data-testid="share-char">
                    {chars.map((c) => <option key={c.char_id} value={c.char_id}>{c.name}</option>)}
                  </select>
                )}
                <button className="btn primary" onClick={connect} disabled={busy != null || pick == null || noServer} data-testid="share-connect">
                  {busy === 'connect' ? t('share.connecting') : chars.length === 1 ? t('share.enable_as', { name: chars[0].name }) : t('share.enable')}
                </button>
              </div>
            )}
            <span className="muted small">{t('share.token_note')}</span>
          </div>
        )}

        {connected && info && (
          <div className="share-on" data-testid="share-on">
            <div className="share-who" data-testid="share-who">
              {rich('share.you_are', { name: info.public_name ?? '' })}
              {info.char_name && <span className="muted"> · {t('share.via', { name: info.char_name })}</span>}
            </div>
            {info.forbidden && <span className="hint bad" data-testid="share-forbidden"><i />{t('share.err.forbidden')}</span>}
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

              <span className="lbl">{t('share.mode')}</span>
              <div className="field-col" data-testid="share-mode">
                <Segmented value={sh.mode} onChange={(m) => patch({ mode: m })} options={MODES.map((m) => ({ v: m, label: t(`share.mode.${m}`) }))} />
                <span className="muted small">{t(`share.mode_d.${sh.mode}`)}</span>
              </div>

              <span className="lbl">{t('share.blocks')}</span>
              <div className="toggles share-blocks">{(['combat', 'fit', 'loot'] as const).map(blockToggle)}</div>
            </div>

            <div className="share-status muted small" data-testid="share-status">
              {t('share.counts', { sent: fmtNum(info.counts.sent), queued: fmtNum(info.counts.queued), error: fmtNum(info.counts.error) })}
              {info.last_error && <> · <span data-raw>{info.last_error}</span></>}
            </div>
            {info.reconnect && <span className="hint bad" data-testid="share-reconnect"><i />{t('share.reconnect')}</span>}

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

        <button className="link-btn" onClick={() => setAdv(!adv)} data-testid="share-adv">
          <IconChevron size={13} className={advOpen ? 'rot' : ''} />{t('share.advanced')}
        </button>
        {advOpen && (
          <div className="field-col share-adv">
            <div className="field-row">
              <input className="input mono" value={server} onChange={(e) => setServer(e.target.value)} spellCheck={false} data-testid="share-server"
                placeholder={info?.builtin_server ? t('share.server_builtin', { url: info.builtin_server }) : 'https://…'} />
              <button className="btn" onClick={saveServer} disabled={server.trim() === sh.server_url}>{t('common.save')}</button>
            </div>
            <span className="muted small">{t('share.server_hint')}</span>
            {info?.server_error && <ShareErr e={info.server_error} testid="share-server-err" />}
          </div>
        )}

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
