// «Забеги» → «Поделиться…»: ручная отправка одного забега. Блоки выбираются именно для этого забега
// (по умолчанию — из настроек), предпросмотр показывает ровно тот пакет, который уйдёт (его собирает Rust,
// `share_preview`). Работает в любом режиме обмена; сервер не подключён — здесь же предлагается подключить
// (подключение из ручной отправки режим не включает: остаётся «Не делиться»).
import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import type { RunSummary, ShareBlocks, ShareInfo, ShareStatus } from '../types';
import { getSettings, shareInfo, sharePreview, shareSend, sharingOf } from '../api';
import { fmtIsk, fmtShort } from '../format';
import { t } from '../i18n';
import { IconX } from '../icons';
import { ShareAlwaysNever, ShareBlocksPicker, ShareConnectBox, ShareErr } from './ShareSettings';

type Packet = Record<string, unknown>;
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const obj = (v: unknown): Packet | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Packet) : null);
const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0);

/** Кратко «что уйдёт» по блокам — из самого пакета. */
export function summarize(p: Packet) {
  const rooms = arr(p.rooms).map(obj).filter((r): r is Packet => !!r);
  const fight = rooms.filter((r) => r.dmg_out != null || r.dmg_in != null);
  const fit = obj(p.fit);
  const loot = obj(p.loot);
  return {
    hour: typeof p.started_hour === 'string' ? p.started_hour.replace('T', ' ').replace(':00:00Z', ':00') : String(p.started_hour ?? ''),
    duration_s: num(p.duration_s),
    ship: typeof p.ship_name === 'string' ? p.ship_name : null,
    tier: typeof p.tier === 'number' ? p.tier : null,
    // откуда тир: cargo | esi | log — определила программа; manual / recent / нет — не подтверждён
    tierSource: typeof p.tier_source === 'string' && ['cargo', 'esi', 'log'].includes(p.tier_source) ? p.tier_source : 'manual',
    weather: typeof p.weather === 'string' ? p.weather : null,
    rooms: rooms.length,
    group: num(p.group_size),
    known: num(p.group_known),
    share: typeof p.share === 'number' ? p.share : null,
    combat: fight.length ? { rooms: fight.length, mobs: fight.reduce((a, r) => a + arr(r.enemies).length, 0) } : null,
    fit: fit ? { ship: typeof fit.ship_name === 'string' ? fit.ship_name : '', modules: (['high', 'med', 'low', 'rig', 'subsystem'] as const).reduce((a, k) => a + arr(fit[k]).length, 0), drones: arr(fit.drones).length } : null,
    loot: loot ? { items: arr(loot.items).length, isk: num(loot.isk_loot), burned: num(loot.isk_burned) } : null,
  };
}

/** `group` — групповой забег своих окон: отправляются все окна сразу (у каждого свой пакет того же формата, с общим
 *  идентификатором группы), предпросмотр — по выбранному окну. */
export function ShareRunDialog({ run: first, group, status, statuses, onClose, onSent }: {
  run: RunSummary; group?: RunSummary[]; status: ShareStatus | undefined; statuses?: Record<string, ShareStatus>; onClose: () => void; onSent: () => void;
}) {
  const list = group && group.length > 1 ? group : [first];
  const [curId, setCurId] = useState(first.id);
  const run = list.find((r) => r.id === curId) ?? first;
  const [info, setInfo] = useState<ShareInfo | null>(null);
  const [blocks, setBlocks] = useState<ShareBlocks | null>(null);
  const [packet, setPacket] = useState<Packet | null>(null);
  const [err, setErr] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    shareInfo().then(setInfo).catch(() => {});
    // блоки по умолчанию — из настроек; дальше выбор только для этого забега
    getSettings().then((s) => setBlocks({ ...sharingOf(s).blocks })).catch(() => setBlocks({ combat: true, fit: true, loot: true }));
  }, []);
  const key = blocks ? JSON.stringify(blocks) : '';
  useEffect(() => {
    if (!blocks) return;
    let alive = true;
    sharePreview(run.id, blocks).then((p) => { if (alive) { setPacket(p.packet); setErr(null); } }).catch((e) => { if (alive) { setPacket(null); setErr(e); } });
    return () => { alive = false; };
  }, [run.id, key]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const send = async () => {
    if (!blocks) return;
    setErr(null); setBusy(true);
    try { await shareSend(list.map((r) => r.id), blocks); onSent(); onClose(); } catch (e) { setErr(e); } finally { setBusy(false); }
  };
  const connected = !!info?.connected && !info.reconnect;
  const s = packet ? summarize(packet) : null;
  const st = (r: RunSummary) => (statuses ? statuses[r.id] : r.id === first.id ? status : undefined);
  const sent = list.some((r) => !!st(r)?.sent || st(r)?.status === 'queued');
  const line = (k: keyof ShareBlocks) => {
    if (!blocks || !s) return '…';
    if (!blocks[k]) return t('share.run.p_off');
    if (k === 'combat') return s.combat ? t('share.run.p_combat', { n: s.combat.rooms, m: s.combat.mobs }) : t('share.run.p_none.combat');
    if (k === 'fit') return s.fit ? t('share.run.p_fit', { ship: s.fit.ship, n: s.fit.modules, d: s.fit.drones }) : t('share.run.p_none.fit');
    return s.loot ? t('share.run.p_loot', { n: s.loot.items, isk: fmtIsk(s.loot.isk), burned: fmtIsk(s.loot.burned) }) : t('share.run.p_none.loot');
  };

  // в body: у карточек списка есть backdrop-filter — внутри них position: fixed считался бы от карточки
  return createPortal(
    <div className="modal-back" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }} data-testid="share-dialog-back">
      <div className="modal share-dialog" role="dialog" aria-modal="true" aria-label={t('share.run.title')} data-testid="share-dialog">
        <h4>{t('share.run.title')}<span className="spacer" /><button className="btn ghost sm icon" onClick={onClose} title={t('common.close')} data-testid="share-dialog-close"><IconX size={13} /></button></h4>

        <span className="share-h">{t('share.run.blocks')}</span>
        {blocks && (
          <ShareBlocksPicker value={blocks} onChange={setBlocks} prefix="share-run-block"
            extra={(k) => <span data-testid={`share-preview-${k}`} data-state={!blocks[k] ? 'off' : s?.[k] ? 'on' : 'none'}>{line(k)}</span>} />
        )}

        {list.length > 1 && (
          <div className="share-grp" data-testid="share-dialog-group">
            <span className="muted">{t('share.run.grp_note', { n: list.length })}</span>
            <div className="seg-mini share-grp-pick">
              {list.map((r) => (
                <button key={r.id} className={r.id === run.id ? 'on' : ''} onClick={() => setCurId(r.id)} data-testid="share-dialog-member">{r.char_name}</button>
              ))}
            </div>
          </div>
        )}
        <span className="share-h">{t('share.run.preview')}</span>
        <div className="share-preview" data-testid="share-preview">
          {s && (
            <div data-testid="share-preview-base">
              {t('share.run.p_base', { hour: s.hour, dur: fmtShort(s.duration_s), n: s.rooms })}
              {s.ship && <> · <span data-raw>{s.ship}</span></>}
              {s.tier != null && <> · T{s.tier}{s.weather ? ` ${t(`weather.${s.weather}`)}` : ''} <span className="muted" data-testid="share-preview-tier-src" data-src={s.tierSource}>({t(`share.run.p_tier_${s.tierSource}`)})</span></>}
              {s.group > 1 && <> · <span data-testid="share-preview-group">{s.known > 0 ? t('share.run.p_group_known', { n: s.group, k: s.known }) : t('share.run.p_group', { n: s.group })}</span></>}
            </div>
          )}
          {!s && err == null && <span className="muted">{t('common.loading')}</span>}
          <ShareAlwaysNever />
          {packet && (
            <details data-testid="share-preview-json">
              <summary>{t('share.run.json')}</summary>
              <pre className="share-json" data-raw>{JSON.stringify(packet, null, 2)}</pre>
            </details>
          )}
        </div>

        {sent && <span className="muted small" data-testid="share-resend-note">{t('share.run.resend_note')}</span>}
        {err != null && <ShareErr e={err} testid="share-dialog-err" />}

        {info && !connected ? (
          <div className="share-dialog-connect" data-testid="share-dialog-connect">
            <span className="hint bad"><i />{t('share.run.not_connected')}</span>
            <ShareConnectBox info={info} mode="off" label={t('share.connect_send_btn')} onCancel={onClose}
              onDone={async (i) => { setInfo(i); await send(); }} />
          </div>
        ) : (
          <div className="field-row modal-btns">
            <button className="btn primary" onClick={send} disabled={busy || !packet || !info} data-testid="share-send">{busy ? '…' : t('share.run.send')}</button>
            <button className="btn ghost" onClick={onClose} data-testid="share-cancel">{t('share.cancel')}</button>
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
