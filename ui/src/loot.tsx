// Лут забега и разбивка «Сегодня»: общие компоненты главного окна и оверлея.
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { DayStats, EsiSyncInfo, RunLoot } from './types';
import { fmtDec, fmtDur, fmtIsk, fmtIskSigned, fmtQtyNum, fmtTime, parseLocal } from './format';
import { kindLabel } from './supplies';
import { rich, t } from './i18n';
import { shareLabel } from './rust';

/** Количество: целое — как есть, дробное (распределено на несколько забегов) — «≈12». */
export function fmtQty(q: number): string {
  if (Math.abs(q - Math.round(q)) < 1e-6) return fmtQtyNum(Math.round(q));
  return '≈' + (q < 10 ? fmtDec(q, 1) : fmtQtyNum(Math.round(q)));
}

/** Сколько осталось до следующей синхронизации ESI: «12:34» или null. */
export function syncIn(sync: EsiSyncInfo | null | undefined, now: string): string | null {
  if (!sync?.next_sync) return null;
  const s = (parseLocal(sync.next_sync).getTime() - parseLocal(now).getTime()) / 1000;
  return s > 0 ? fmtDur(s) : t('loot.soon');
}

/** Подпись источника лута забега. */
export function lootSource(l: RunLoot | null | undefined, sync: EsiSyncInfo | null | undefined, now: string): string {
  if (!l) return t('loot.src.none');
  switch (l.attribution) {
    case 'clipboard': {
      const wait = (l.unconfirmed?.length ?? 0) + (l.unconfirmed_burned?.length ?? 0) > 0 ? t('loot.src.clip_wait') : '';
      const part = l.partial ? t('loot.src.clip_partial') : '';
      // 0.5.1: свежая копия «до» (≤ 15 мин до входа) — рост расходников в луте, иначе — перезарядка
      const sup = l.fresh ? t('loot.src.clip_fresh') : t('loot.src.clip_refill');
      return (l.copy_before ? t('loot.src.clip_pair') : t('loot.src.clip_after')) + sup + wait + part;
    }
    case 'exact':
      return t('loot.src.exact') + (l.late ? t('loot.src.late') : '');
    case 'split':
      return t('loot.src.split', { n: l.runs_in_window });
    case 'pending': {
      const left = syncIn(sync, now);
      return left ? t('loot.src.pending_in', { t: left }) : t('loot.src.pending');
    }
  }
  return '';
}

/** «Лут +X · филамент −Y · итог +Z». */
export function LootSummary({ l }: { l: RunLoot }) {
  return (
    <span className="loot-sum">
      {t('loot.loot')} <b className="num pos">+{fmtIsk(l.isk_loot)}</b>
      <span className="sep">·</span>{t('loot.filament')} <b className="num neg">{l.isk_burned ? '−' + fmtIsk(l.isk_burned) : '—'}</b>
      {!!l.isk_supplies && <><span className="sep">·</span>{t('loot.supplies')} <b className="num neg" data-testid="loot-supplies">−{fmtIsk(l.isk_supplies)}</b></>}
      <span className="sep">·</span>{t('loot.net')} <b className={`num ${l.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(l.isk_net)}</b>
      {l.isk_mine != null && (
        <><span className="sep">·</span><span className="share-tag" title={t('loot.share_title')}>{t('loot.your_share', { s: shareLabel(l.share_label) })}</span>{' '}
          <b className={`num ${l.isk_mine >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(l.isk_mine)}</b></>
      )}
    </span>
  );
}

/** Итог забега для пользователя: с долей, если она есть. */
export const mineNet = (l: RunLoot) => l.isk_mine ?? l.isk_net;

/** Мутированные, не перечисленные строками (ESI считает их штуками без типа). */
const mutatedRest = (l: RunLoot) => Math.max(0, l.mutated - l.items.filter((i) => i.mutated).reduce((a, i) => a + Math.round(i.qty), 0));

/** Сколько строк в списке предметов забега. */
export const lootRows = (l: RunLoot) => l.items.length + l.burned.length + (mutatedRest(l) ? 1 : 0) + (l.supplies?.length ?? 0);

/** Предметы забега: лут, сожжённый филамент, мутированные, потраченные расходники. */
export function LootItems({ l }: { l: RunLoot }) {
  return (
    <div className="loot-items">
      {l.items.map((i) => (
        <div className="li-row" key={i.type_id}>
          <span className="nm" title={i.name}>{i.name}{i.mutated && <span className="muted"> · {t('loot.mutated_one')}</span>}</span>
          <span className="r num">{fmtQty(i.qty)}</span>
          <span className={`r num ${i.isk != null ? 'pos' : 'muted'}`}>{i.isk != null ? '+' + fmtIsk(i.isk) : t('common.no_price')}</span>
        </div>
      ))}
      {mutatedRest(l) > 0 && (
        <div className="li-row"><span className="nm">{t('loot.mutated_mods')}</span><span className="r num">{mutatedRest(l)}</span><span className="r muted">{t('common.no_price')}</span></div>
      )}
      {l.burned.map((b) => (
        <div className="li-row burn" key={'b' + b.name}>
          <span className="nm" title={`${b.name} Filament`}>{b.name} <span className="muted">· {t('loot.burned')}{l.burn_esi ? t('loot.burned_esi') : ''}</span></span>
          <span className="r num">{fmtQty(b.qty)}</span>
          <span className="r num neg">−{fmtIsk(b.isk)}</span>
        </div>
      ))}
      {(l.supplies ?? []).map((x) => (
        <div className="li-row burn supply" key={'s' + x.type_id}>
          <span className="nm" title={x.name}>{x.name} <span className="muted">· {t('loot.spent', { kind: kindLabel(x.kind) })}</span></span>
          <span className="r num">{fmtQty(x.qty)}</span>
          <span className={`r num ${x.isk != null ? 'neg' : 'muted'}`}>{x.isk != null ? '−' + fmtIsk(x.isk) : t('common.no_price')}</span>
        </div>
      ))}
      {l.items.length === 0 && l.burned.length === 0 && l.mutated === 0 && <div className="li-row"><span className="nm muted">{t('loot.nothing')}</span></div>}
    </div>
  );
}

/** Копии трюма до/после. */
export function CopiesNote({ l }: { l: RunLoot }) {
  return (
    <span className="copies-note">
      {t('loot.copies')} {l.copy_before ? <b>✓ {fmtTime(l.copy_before)}</b> : <span className="muted">{t('loot.copy_none')}</span>}
      {' · '}{t('loot.copy_after')} {l.copy_after ? <b>✓ {fmtTime(l.copy_after)}</b> : <span className="muted">{t('loot.copy_none')}</span>}
    </span>
  );
}

/** Строка лута в карточке последнего забега: итог, источник, раскрывающийся список предметов. */
export function RunLootLine({ l, sync, now }: { l: RunLoot | null | undefined; sync?: EsiSyncInfo | null; now: string }) {
  const [open, setOpen] = useState(false);
  const has = l && l.attribution !== 'pending';
  return (
    <div className={`run-loot${l ? ' a-' + l.attribution : ''}`}>
      {has ? <LootSummary l={l!} /> : <span className="loot-sum muted">{l ? t('loot.after_sync') : t('loot.unknown')}</span>}
      <div className="loot-src">
        <i className={`src-dot ${l?.attribution ?? 'none'}`} />
        <span>{lootSource(l, sync, now)}</span>
        {has && (
          <button className="link-btn" onClick={() => setOpen(!open)}>
            {open ? t('loot.hide_items') : t('loot.items', { n: lootRows(l!) })}
          </button>
        )}
      </div>
      {has && open && <LootItems l={l!} />}
    </div>
  );
}

/** Всплывающая панель: открывается наведением, закрепляется кликом. */
export function Popover({ label, children, className, align = 'left' }: { label: ReactNode; children: ReactNode; className?: string; align?: 'left' | 'right' | 'up' }) {
  const [hover, setHover] = useState(false);
  const [pinned, setPinned] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!pinned) return;
    const f = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setPinned(false); };
    document.addEventListener('mousedown', f);
    return () => document.removeEventListener('mousedown', f);
  }, [pinned]);
  return (
    <span ref={ref} className={`pop-wrap ${className ?? ''}`} onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}>
      <button type="button" className={`pop-trigger${pinned ? ' on' : ''}`} onClick={() => setPinned(!pinned)}>{label}</button>
      {(hover || pinned) && <div className={`pop ${align}`} onMouseDown={(e) => e.stopPropagation()}>{children}</div>}
    </span>
  );
}

/** Подпись под итогом дня: «лут A − филаменты B (+ оценка C)». */
export function dayCaption(td: DayStats): string | null {
  const d = td.detail;
  if (!d) return null;
  let s = t('day.cap', { loot: fmtIsk(d.loot), burned: fmtIsk(d.burned) });
  if (d.supplies) s += t('day.cap_sup', { v: fmtIsk(d.supplies) });
  if (d.estimate) s += t('day.cap_est', { sign: d.estimate >= 0 ? '+' : '−', v: fmtIsk(Math.abs(d.estimate)) });
  if (d.share_adjust) s += t('day.cap_share', { sign: d.share_adjust >= 0 ? '+' : '−', v: fmtIsk(Math.abs(d.share_adjust)) });
  if (d.clipboard) s += t('day.cap_clip', { v: fmtIskSigned(d.clipboard) });
  return s;
}

/** Разбивка «Сегодня +X ISK». */
export function TodayBreakdown({ t: td, sync, now }: { t: DayStats; sync?: EsiSyncInfo | null; now: string }) {
  const d = td.detail;
  if (!d) return <div className="tb"><div className="tb-note">{t('tb.no_esi')}</div></div>;
  const loot = d.items.filter((i) => i.kind === 'loot');
  const burn = d.items.filter((i) => i.kind === 'burn');
  const sup = d.items.filter((i) => i.kind === 'supply');
  const mut = d.items.filter((i) => i.kind === 'mutated').reduce((a, i) => a + i.qty, 0);
  const left = syncIn(sync, now);
  return (
    <div className="tb">
      <div className="tb-head">{t('tb.today')} <b className={`num ${(td.isk_net ?? 0) >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(td.isk_net)} ISK</b></div>
      <div className="tb-sec">
        <div className="tb-line"><span>{rich('tb.dropped')}</span><b className="num pos">+{fmtIsk(d.loot)}</b></div>
        {loot.map((i) => (
          <div className="tb-item" key={'l' + i.type_id}><span className="nm">{i.name}{i.parts.some((p) => p.source === 'clipboard') && <span className="muted" title={t('tb.clip_title')}> · {t('src.clipboard')}</span>}</span><span className="num">{fmtQtyNum(i.qty)}</span><span className="num">{fmtIsk(i.isk)}</span></div>
        ))}
        {mut > 0 && <div className="tb-item"><span className="nm">{t('loot.mutated_mods')}</span><span className="num">{mut}</span><span className="muted">{t('common.no_price')}</span></div>}
        <div className="tb-line"><span>{t('tb.burned')}</span><b className="num neg">−{fmtIsk(d.burned)}</b></div>
        {burn.map((i) => (
          <div className="tb-item" key={'b' + i.type_id}><span className="nm">{i.name}</span><span className="num">{i.qty}</span><span className="num">−{fmtIsk(i.isk)}</span></div>
        ))}
        {!!d.supplies && <div className="tb-line"><span>{rich('tb.supplies')}</span><b className="num neg">−{fmtIsk(d.supplies)}</b></div>}
        {sup.map((i) => (
          <div className="tb-item" key={'s' + i.type_id}><span className="nm">{i.name}</span><span className="num">{fmtQtyNum(i.qty)}</span><span className="num">{i.isk != null ? '−' + fmtIsk(i.isk) : t('common.no_price')}</span></div>
        ))}
      </div>
      {!!d.clipboard && (
        <div className="tb-sec">
          <div className="tb-line"><span>{rich('tb.clip', { n: d.clipboard_runs ?? 0 })}</span><b className={`num ${d.clipboard >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.clipboard)}</b></div>
          <div className="tb-note">{t('tb.clip_note')}</div>
        </div>
      )}
      {!!d.share_adjust && (
        <div className="tb-sec">
          <div className="tb-line"><span>{rich('tb.share')}</span><b className={`num ${d.share_adjust >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.share_adjust)}</b></div>
        </div>
      )}
      {d.estimate !== 0 && (
        <div className="tb-sec">
          <div className="tb-line"><span>{rich('tb.estimate', { at: d.baseline_at ? ` (${fmtTime(d.baseline_at)})` : '' })}</span><b className={`num ${d.estimate >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.estimate)}</b></div>
          <div className="tb-note">
            {t('tb.estimate_note', { sold: fmtIsk(d.estimate_sold), stock: fmtIsk(d.estimate_stock), burned: fmtIsk(d.estimate_burned) })}
          </div>
        </div>
      )}
      <div className="tb-sec">
        <div className="tb-line"><span>{rich('tb.attributed', { n: d.attributed_runs })}</span><b className="num">{fmtIskSigned(d.attributed)}</b></div>
        <div className="tb-line"><span>{rich('tb.unattributed')}</span><b className="num">{fmtIskSigned(d.unattributed)}</b></div>
        {d.pending_runs > 0 && <div className="tb-note">{t('tb.pending', { n: d.pending_runs })}</div>}
      </div>
      <div className="tb-foot">
        {t('tb.foot_snap', { t: d.snapshot_at ? fmtTime(d.snapshot_at) : '—' })}
        {sync?.last_sync && <> · {t('tb.foot_sync', { t: fmtTime(sync.last_sync) })}</>}
        {left && <> · {t('tb.foot_next', { t: left })}</>}
      </div>
      <div className="tb-note">{t('tb.game_note')}</div>
    </div>
  );
}
