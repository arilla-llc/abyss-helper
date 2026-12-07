// Лут забега и разбивка «Сегодня»: общие компоненты главного окна и оверлея.
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { DayStats, EsiSyncInfo, RunLoot } from './types';
import { fmtDur, fmtIsk, fmtIskSigned, fmtTime, parseLocal, plural } from './format';

/** Количество: целое — как есть, дробное (распределено на несколько забегов) — «≈12». */
export function fmtQty(q: number): string {
  if (Math.abs(q - Math.round(q)) < 1e-6) return Math.round(q).toLocaleString('ru-RU');
  return '≈' + (q < 10 ? q.toFixed(1).replace('.', ',') : Math.round(q).toLocaleString('ru-RU'));
}

/** Сколько осталось до следующей синхронизации ESI: «12:34» или null. */
export function syncIn(sync: EsiSyncInfo | null | undefined, now: string): string | null {
  if (!sync?.next_sync) return null;
  const s = (parseLocal(sync.next_sync).getTime() - parseLocal(now).getTime()) / 1000;
  return s > 0 ? fmtDur(s) : 'скоро';
}

/** Подпись источника лута забега. */
export function lootSource(l: RunLoot | null | undefined, sync: EsiSyncInfo | null | undefined, now: string): string {
  if (!l) return 'нет данных — забег до подключения ESI';
  switch (l.attribution) {
    case 'clipboard': {
      const wait = (l.unconfirmed?.length ?? 0) + (l.unconfirmed_burned?.length ?? 0) > 0 ? ' · уже в итоге дня, ESI подтвердит позже' : '';
      return (l.copy_before ? 'точно по буферу: копии трюма до входа и после выхода' : 'точно по буферу: копия трюма после выхода (сравнение с предыдущей)') + wait;
    }
    case 'exact':
      return `по ESI: единственный забег между снимками ассетов${l.late ? ' · лут пришёл со следующим снимком' : ''}`;
    case 'split':
      return `оценка по ESI: распределено на ${l.runs_in_window} ${plural(l.runs_in_window, 'забег', 'забега', 'забегов')} (лут — по времени, филаменты — по одному)`;
    case 'pending': {
      const t = syncIn(sync, now);
      return `ждём синхронизацию ESI${t ? ` (следующая через ${t})` : ''}`;
    }
  }
  return '';
}

/** «Лут +X · филамент −Y · итог +Z». */
export function LootSummary({ l }: { l: RunLoot }) {
  return (
    <span className="loot-sum">
      Лут <b className="num pos">+{fmtIsk(l.isk_loot)}</b>
      <span className="sep">·</span>филамент <b className="num neg">{l.isk_burned ? '−' + fmtIsk(l.isk_burned) : '—'}</b>
      <span className="sep">·</span>итог <b className={`num ${l.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(l.isk_net)}</b>
      {l.isk_mine != null && (
        <><span className="sep">·</span><span className="share-tag" title="С учётом делёжки лута: группа с другими игроками / общий лут своих окон">ваша доля {l.share_label ?? ''}</span>{' '}
          <b className={`num ${l.isk_mine >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(l.isk_mine)}</b></>
      )}
    </span>
  );
}

/** Итог забега для пользователя: с долей, если она есть. */
export const mineNet = (l: RunLoot) => l.isk_mine ?? l.isk_net;

/** Предметы забега: лут, сожжённый филамент, мутированные. */
export function LootItems({ l }: { l: RunLoot }) {
  return (
    <div className="loot-items">
      {l.items.map((i) => (
        <div className="li-row" key={i.type_id}>
          <span className="nm" title={i.name}>{i.name}</span>
          <span className="r num">{fmtQty(i.qty)}</span>
          <span className="r num pos">{i.isk != null ? '+' + fmtIsk(i.isk) : 'без цены'}</span>
        </div>
      ))}
      {l.mutated > 0 && (
        <div className="li-row"><span className="nm">Мутированные модули</span><span className="r num">{l.mutated}</span><span className="r muted">без цены</span></div>
      )}
      {l.burned.map((b) => (
        <div className="li-row burn" key={'b' + b.name}>
          <span className="nm" title={`${b.name} Filament`}>{b.name} <span className="muted">· филамент сожжён{l.burn_esi ? ' (по ESI)' : ''}</span></span>
          <span className="r num">{fmtQty(b.qty)}</span>
          <span className="r num neg">−{fmtIsk(b.isk)}</span>
        </div>
      ))}
      {l.items.length === 0 && l.burned.length === 0 && l.mutated === 0 && <div className="li-row"><span className="nm muted">Ничего не выпало</span></div>}
    </div>
  );
}

/** Копии трюма до/после. */
export function CopiesNote({ l }: { l: RunLoot }) {
  return (
    <span className="copies-note">
      Копии трюма: до входа {l.copy_before ? <b>✓ {fmtTime(l.copy_before)}</b> : <span className="muted">нет</span>}
      {' · '}после выхода {l.copy_after ? <b>✓ {fmtTime(l.copy_after)}</b> : <span className="muted">нет</span>}
    </span>
  );
}

/** Строка лута в карточке последнего забега: итог, источник, раскрывающийся список предметов. */
export function RunLootLine({ l, sync, now }: { l: RunLoot | null | undefined; sync?: EsiSyncInfo | null; now: string }) {
  const [open, setOpen] = useState(false);
  const has = l && l.attribution !== 'pending';
  return (
    <div className={`run-loot${l ? ' a-' + l.attribution : ''}`}>
      {has ? <LootSummary l={l!} /> : <span className="loot-sum muted">{l ? 'Лут и расходы появятся после синхронизации ESI' : 'Лут забега неизвестен'}</span>}
      <div className="loot-src">
        <i className={`src-dot ${l?.attribution ?? 'none'}`} />
        <span>{lootSource(l, sync, now)}</span>
        {has && (
          <button className="link-btn" onClick={() => setOpen(!open)}>
            {open ? 'скрыть предметы' : `предметы (${l!.items.length + l!.burned.length + (l!.mutated ? 1 : 0)})`}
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
export function dayCaption(t: DayStats): string | null {
  const d = t.detail;
  if (!d) return null;
  let s = `лут ${fmtIsk(d.loot)} − филаменты ${fmtIsk(d.burned)}`;
  if (d.estimate) s += ` (${d.estimate >= 0 ? '+' : '−'} оценка ${fmtIsk(Math.abs(d.estimate))})`;
  if (d.share_adjust) s += ` ${d.share_adjust >= 0 ? '+' : '−'} доли группы ${fmtIsk(Math.abs(d.share_adjust))}`;
  if (d.clipboard) s += ` · по трюму ${fmtIskSigned(d.clipboard)} ждёт ESI`;
  return s;
}

/** Разбивка «Сегодня +X ISK». */
export function TodayBreakdown({ t, sync, now }: { t: DayStats; sync?: EsiSyncInfo | null; now: string }) {
  const d = t.detail;
  if (!d) return <div className="tb"><div className="tb-note">Учёт лута по ESI не подключён — итог дня неизвестен.</div></div>;
  const loot = d.items.filter((i) => i.kind === 'loot');
  const burn = d.items.filter((i) => i.kind === 'burn');
  const mut = d.items.filter((i) => i.kind === 'mutated').reduce((a, i) => a + i.qty, 0);
  const left = syncIn(sync, now);
  return (
    <div className="tb">
      <div className="tb-head">Сегодня <b className={`num ${(t.isk_net ?? 0) >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(t.isk_net)} ISK</b></div>
      <div className="tb-sec">
        <div className="tb-line"><span>Выпало <span className="muted">· снимки ассетов ESI и копии трюма, Jita</span></span><b className="num pos">+{fmtIsk(d.loot)}</b></div>
        {loot.map((i) => (
          <div className="tb-item" key={'l' + i.type_id}><span className="nm">{i.name}{i.parts.some((p) => p.source === 'clipboard') && <span className="muted" title="По копии трюма — ESI ещё не подтвердил"> · трюм</span>}</span><span className="num">{i.qty.toLocaleString('ru-RU')}</span><span className="num">{fmtIsk(i.isk)}</span></div>
        ))}
        {mut > 0 && <div className="tb-item"><span className="nm">Мутированные модули</span><span className="num">{mut}</span><span className="muted">без цены</span></div>}
        <div className="tb-line"><span>Сожжено филаментов</span><b className="num neg">−{fmtIsk(d.burned)}</b></div>
        {burn.map((i) => (
          <div className="tb-item" key={'b' + i.type_id}><span className="nm">{i.name}</span><span className="num">{i.qty}</span><span className="num">−{fmtIsk(i.isk)}</span></div>
        ))}
      </div>
      {!!d.clipboard && (
        <div className="tb-sec">
          <div className="tb-line"><span>По копиям трюма <span className="muted">· {d.clipboard_runs} {plural(d.clipboard_runs ?? 0, 'забег', 'забега', 'забегов')}, ESI ещё не подтвердил</span></span><b className={`num ${d.clipboard >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.clipboard)}</b></div>
          <div className="tb-note">Уже входит в итог. Когда ESI покажет те же предметы, они не добавятся второй раз — только то, чего в копии не было.</div>
        </div>
      )}
      {!!d.share_adjust && (
        <div className="tb-sec">
          <div className="tb-line"><span>Доли группы <span className="muted">· лут делили с другими</span></span><b className={`num ${d.share_adjust >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.share_adjust)}</b></div>
        </div>
      )}
      {d.estimate !== 0 && (
        <div className="tb-sec">
          <div className="tb-line"><span>Оценка по истории <span className="muted">· часть дня до подключения ESI{d.baseline_at ? ` (${fmtTime(d.baseline_at)})` : ''}</span></span><b className={`num ${d.estimate >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(d.estimate)}</b></div>
          <div className="tb-note">
            Доля дня по времени в абиссе от: продаж лута {fmtIsk(d.estimate_sold)} + склада при подключении {fmtIsk(d.estimate_stock)} − купленных филаментов {fmtIsk(d.estimate_burned)}.
          </div>
        </div>
      )}
      <div className="tb-sec">
        <div className="tb-line"><span>Привязано к забегам <span className="muted">· {d.attributed_runs} {plural(d.attributed_runs, 'забег', 'забега', 'забегов')}</span></span><b className="num">{fmtIskSigned(d.attributed)}</b></div>
        <div className="tb-line"><span>Не привязано <span className="muted">· контракты, окна без забегов, лишние филаменты</span></span><b className="num">{fmtIskSigned(d.unattributed)}</b></div>
        {d.pending_runs > 0 && <div className="tb-note">Ещё {d.pending_runs} {plural(d.pending_runs, 'забег', 'забега', 'забегов')} после последнего снимка — лут появится после синхронизации.</div>}
      </div>
      <div className="tb-foot">
        ESI: снимок ассетов {d.snapshot_at ? fmtTime(d.snapshot_at) : '—'}
        {sync?.last_sync && <> · синхронизация {fmtTime(sync.last_sync)}</>}
        {left && <> · следующая через {left}</>}
      </div>
      <div className="tb-note">Оценка игры «в трюме» включает и несожжённые филаменты, поэтому с этой цифрой не совпадает.</div>
    </div>
  );
}
