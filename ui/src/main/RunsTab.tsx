import { Fragment, useEffect, useMemo, useState } from 'react';
import type { Enemy, EsiSyncInfo, GroupLootGap, RoomSummary, RunGroup, RunStatus, RunSummary, ShareStatus } from '../types';
import { getRuns, getSnapshot, setGroupSplit, setRunShare, setRunTier, shareInfo, shareStatuses, subscribeShare } from '../api';
import { ShareRunDialog } from './ShareRun';
import { isShareQuota } from './ShareSettings';
import { FilamentGrid, StatusChip, TierChip, WeatherChip } from '../common';
import { parseFilament, tierByFilament } from '../tiers';
import { fmtDate, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime, fmtWeekday, localDay, statusLabel } from '../format';
import { t } from '../i18n';
import { shareLabel } from '../rust';
import { MobAbilities } from '../threats';
import { CopiesNote, LootItems, LootSummary, lootSource, mineNet } from '../loot';
import { IconChevron, IconShare } from '../icons';
import { PageHead, Segmented } from './MainWindow';
import { FitPanel, shipFitLabel } from './FitView';

const LIMIT = 1200;

const SHORT: Record<string, string> = {
  Tessella: 'Tess', Ephialtes: 'Eph', Lucid: 'Luc', Lucifer: 'Lcf', Kikimora: 'Kiki', Damavik: 'Dmv', Leshak: 'Lsk',
};
function roomLabel(spawn: string, frac: number): string {
  if (frac > 0.2) return spawn;
  if (frac < 0.07) return '';
  return spawn.split('+').map((s) => SHORT[s] ?? s.slice(0, 3)).join('+');
}

/** Комнаты полосками пропорционально длительности на шкале 20 минут. */
export function RoomStrip({ run, labels = true }: { run: RunSummary; labels?: boolean }) {
  return (
    <div className="strip" title={t('runs.strip_title')}>
      {run.rooms.map((r) => (
        <div
          key={r.idx}
          className={`seg-room r${r.idx}${r.duration_s >= 360 ? ' long' : ''}`}
          style={{ width: `${(r.duration_s / LIMIT) * 100}%` }}
          title={t('runs.room_title', { n: r.idx, spawn: r.spawn, t: fmtShort(r.duration_s) })}
        >
          {labels && <span>{roomLabel(r.spawn, r.duration_s / LIMIT)}</span>}
        </div>
      ))}
    </div>
  );
}

/** Враги комнаты: из enemy_stats или (старые забеги) по именам. */
function roomEnemies(room: RoomSummary): Enemy[] {
  if (room.enemy_stats?.length) return room.enemy_stats;
  const m = new Map<string, number>();
  room.enemies.forEach((n) => m.set(n, (m.get(n) ?? 0) + 1));
  return [...m.keys()].map((name) => ({ name, family: '', hits_out: 0, hits_in: 0 }));
}

/** Свёрнуто: «5 типов · Lucid Deepwatcher, Lucid Warden, …». */
function enemiesShort(room: RoomSummary) {
  const e = roomEnemies(room);
  if (!e.length) return '—';
  const first = e.slice(0, 2).map((x) => x.name).join(', ');
  return `${t('runs.types', { n: e.length })} · ${first}${e.length > 2 ? ', …' : ''}`;
}

/** Итог забега в строке списка. */
function NetCell({ r }: { r: RunSummary }) {
  const l = r.loot;
  if (!l) return <span className="net num muted" title={t('runs.net_none')}>—</span>;
  if (l.attribution === 'pending') return <span className="net num muted" title={t('runs.net_pending')}>…</span>;
  const mark = l.attribution === 'split' ? '≈' : '';
  const net = mineNet(l);
  const tip = `${t('loot.loot')} +${fmtIsk(l.isk_loot)} · ${t('loot.filament')} −${fmtIsk(l.isk_burned)}${l.isk_supplies ? ` · ${t('loot.supplies')} −${fmtIsk(l.isk_supplies)}` : ''} — ${lootSource(l, null, '')}`
    + (l.isk_mine != null ? '\n' + t('runs.net_share', { net: fmtIskSigned(l.isk_net), s: shareLabel(l.share_label), mine: fmtIskSigned(l.isk_mine) }) : '');
  return (
    <span className={`net num ${net >= 0 ? 'pos' : 'neg'}`} title={tip}>
      {l.isk_mine != null && <i className="share-mark">{l.share_label?.split(' ')[0]}</i>}
      {mark}{fmtIskSigned(net)}{l.attribution === 'clipboard' && <i className="clip-mark" title={t('runs.clip_mark')}>✓</i>}
    </span>
  );
}

/** Почему у окна группы нет данных о луте — одной фразой. */
export const gapWhy = (x: GroupLootGap) => t(`runs.gap.${x.reason}`);
const gapsText = (g: RunGroup) => (g.missing ?? []).map((x) => t('runs.gap_who', { name: x.char_name, why: gapWhy(x) })).join('; ');

/** Группа своих окон: состав, время, общий итог, «делить поровну / у каждого свой», доля каждого и — если лут
 *  известен не у всех окон — одна честная строка, по скольким окнам он учтён и почему остальных нет. */
function GroupBox({ g, onChange }: { g: RunGroup; onChange: () => void }) {
  const pick = (m: 'split' | 'own') => setGroupSplit(g.id, m).then(onChange).catch(console.error);
  const n = g.run_ids.length;
  const miss = g.missing ?? [];
  return (
    <div className="rd-group" data-testid="grp-box">
      <span className="lbl">{t('runs.group')}</span>
      <b>{g.chars.join(' + ')}</b>
      <span className="muted">· {t('runs.group_time')} <span className="num">{fmtShort(g.duration_s)}</span>{g.isk_net != null && <> · {t('runs.group_net')} <b className={`num ${g.isk_net >= 0 ? 'pos' : 'neg'}`} data-testid="grp-net">{fmtIskSigned(g.isk_net)}</b></>}</span>
      <span className="spacer" />
      <Segmented value={g.split ?? 'own'} onChange={pick} options={[{ v: 'split' as const, label: t('ov.split_n', { n }) }, { v: 'own' as const, label: t('ov.split_own') }]} />
      {g.split === 'split' && g.per_pilot != null && (
        <div className="grp-line" data-testid="grp-each">{t('runs.grp_each_lbl', { n })} <b className={`num ${g.per_pilot >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(g.per_pilot)}</b>
          {miss.length > 0 && <span className="muted"> · {t('runs.grp_each_note')}</span>}</div>
      )}
      {miss.length > 0 && (
        <div className="grp-line grp-partial" data-testid="grp-partial">
          <span className="warn-ic">!</span>
          {g.isk_net == null ? t('runs.grp_no_loot', { who: gapsText(g) }) : t('runs.grp_partial', { k: g.loot_known ?? n - miss.length, n, who: gapsText(g) })}
        </div>
      )}
    </div>
  );
}

/** В абисс входит не больше трёх кораблей (фрегаты — до 3, эсминцы — до 2, крейсер — 1). */
export const MAX_PARTY = 3;
const PARTY_SIZES = [1, 2, 3];

/** «Сколько человек делили лут» — доля 1/N. */
function ShareBox({ r, onChange }: { r: RunSummary; onChange: () => void }) {
  const p = r.party;
  const size = p?.size != null ? Math.min(p.size, MAX_PARTY) : null; // старые данные могли хранить 4–5
  const own = r.group?.run_ids.length ?? 1;
  const set = (n: number | null) => setRunShare(r.id, n).then(onChange).catch(console.error);
  // флот из одних своих окон группы — не «делили с другими игроками»
  const own_chars = r.group?.chars ?? [];
  const others = (p?.others ?? []).filter((o) => !own_chars.includes(o));
  const seen = others.length ? t('runs.seen', { who: others.join(', ') }) : p?.sources.length && (!r.group || r.group.outsiders) ? t('runs.seen_fleet') : null;
  return (
    <div className="rd-share">
      <span className="lbl">{t('runs.shared')}</span>
      <div className="seg-mini">
        {PARTY_SIZES.filter((n) => n >= own).map((n) => (
          <button key={n} className={(size ?? own) === n ? 'on' : ''} onClick={() => set(n)} title={n === own ? t('runs.own_only') : t('ov.share_n', { s: `${own}/${n}` })}>{n}</button>
        ))}
      </div>
      {size != null && size > own && <span className="share-tag">{t('loot.your_share', { s: `${own}/${size}` })}</span>}
      {seen && <span className="muted">· {t('runs.looks_group', { seen })}</span>}
      {size != null && <button className="link-btn" onClick={() => set(null)}>{t('runs.reset')}</button>}
    </div>
  );
}

function LootBlock({ r, sync, now, onChange }: { r: RunSummary; sync: EsiSyncInfo | null; now: string; onChange: () => void }) {
  const l = r.loot;
  return (
    <div className="rd-loot">
      {r.group && <GroupBox g={r.group} onChange={onChange} />}
      <div className="rd-loot-head">
        {l && l.attribution !== 'pending' ? <LootSummary l={l} /> : <span className="muted">{l ? t('runs.loot_after_sync') : t('runs.loot_none')}</span>}
      </div>
      <div className="loot-src"><i className={`src-dot ${l?.attribution ?? 'none'}`} /><span>{lootSource(l, sync, now)}</span></div>
      {l && l.attribution !== 'pending' && <LootItems l={l} />}
      {l && <CopiesNote l={l} />}
      <ShareBox r={r} onChange={onChange} />
    </div>
  );
}

type ShareKind = 'sent' | 'queued' | 'error' | 'none';
const shareKind = (st: ShareStatus | undefined): ShareKind =>
  !st || st.status === 'declined' ? 'none' : st.status;
const GLYPH: Record<ShareKind, string> = { sent: '✓', queued: '…', error: '!', none: '·' };

/** Значок обмена в строке забега: отправлен / в очереди / ошибка / не отправлялся. */
function ShareMark({ st }: { st: ShareStatus | undefined }) {
  const k = shareKind(st);
  return <i className={`share-st s-${k}`} data-testid="share-st" data-status={k} title={t(`share.st.${k}`)}>↑{GLYPH[k]}</i>;
}

/** В деталях забега: статус обмена и «Поделиться…» — окно с выбором блоков и предпросмотром. Работает в любом
 *  режиме обмена; сервер не подключён — окно предложит подключить. */
function RunShareBox({ r, st, connected, onDone }: { r: RunSummary; st: ShareStatus | undefined; connected: boolean; onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const k = shareKind(st);
  const can = r.status !== 'active' && r.ended_at != null;
  if (!can) return null;
  return (
    <div className="rd-sharebox" data-testid="share-box">
      <span className="lbl">{t('share.title_short')}</span>
      {connected && <span className={`share-st s-${k}`}>{t(`share.st.${k}`)}</span>}
      {k === 'error' && st?.error && (isShareQuota(st.error)
        ? <span className="muted small" data-testid="share-quota">{t('share.err.quota')}</span>
        : <span className="muted small" data-raw>{st.error}</span>)}
      <button className={k === 'sent' || k === 'queued' ? 'link-btn' : 'btn sm'} onClick={() => setOpen(true)} data-testid="share-run">
        {k === 'error' ? t('share.retry') : k === 'sent' || k === 'queued' ? t('share.run.again') : t('share.run.btn')}
      </button>
      {open && <ShareRunDialog run={r} status={st} onClose={() => setOpen(false)} onSent={onDone} />}
    </div>
  );
}

/** Строка списка: одиночный забег или групповой забег своих окон (2–3 корабля) — одна строка на группу. */
type Entry = { key: string; start: string; run: RunSummary; members: RunSummary[] | null };

/** Забеги → строки: окна одной группы (по `group_id`) сливаются в одну строку, порядок — по началу группы. */
export function toEntries(runs: RunSummary[]): Entry[] {
  const byGroup = new Map<string, RunSummary[]>();
  runs.forEach((r) => { if (r.group_id) byGroup.set(r.group_id, [...(byGroup.get(r.group_id) ?? []), r]); });
  const out: Entry[] = [];
  const done = new Set<string>();
  runs.forEach((r) => {
    const ms = r.group_id ? byGroup.get(r.group_id)! : null;
    if (!ms || ms.length < 2) { out.push({ key: r.id, start: r.started_at, run: r, members: null }); return; }
    if (done.has(r.group_id!)) return;
    done.add(r.group_id!);
    const sorted = [...ms].sort((a, b) => a.started_at.localeCompare(b.started_at) || a.id.localeCompare(b.id));
    out.push({ key: 'g:' + r.group_id, start: sorted[0].started_at, run: leadOf(sorted), members: sorted });
  });
  return out.sort((a, b) => b.start.localeCompare(a.start));
}

/** Ведущее окно группы: больше всего комнат (их и показываем), затем пройден, затем дольше. */
function leadOf(ms: RunSummary[]): RunSummary {
  const score = (r: RunSummary) => [r.rooms.length, r.status === 'completed' ? 1 : 0, r.duration_s];
  return [...ms].sort((a, b) => { const x = score(a), y = score(b); return y[0] - x[0] || y[1] - x[1] || y[2] - x[2]; })[0];
}

/** Тир группы — по окну, у которого он достовернее (сожжённый филамент → журнал → прочее). */
const TIER_RANK: Record<string, number> = { cargo: 4, esi: 3, overmind: 2, manual: 1 };
function tierRun(ms: RunSummary[], lead: RunSummary): RunSummary {
  return [...ms].sort((a, b) => (TIER_RANK[b.tier_source ?? ''] ?? 0) - (TIER_RANK[a.tier_source ?? ''] ?? 0))[0] ?? lead;
}

/** Статус группы: основной (пройден, если хоть кто-то прошёл) и сколько окон с иным исходом (потерян и т.п.). */
const ST_ORDER: RunStatus[] = ['active', 'lost', 'unclear', 'single_room', 'completed'];
export function groupStatus(ms: RunSummary[]): { main: RunStatus; extra: [RunStatus, number][] } {
  const cnt = new Map<RunStatus, number>();
  ms.forEach((r) => cnt.set(r.status, (cnt.get(r.status) ?? 0) + 1));
  const main: RunStatus = cnt.has('active') ? 'active' : cnt.has('completed') ? 'completed' : ST_ORDER.find((s) => cnt.has(s)) ?? ms[0].status;
  const extra = ST_ORDER.filter((s) => s !== main && cnt.has(s)).map((s): [RunStatus, number] => [s, cnt.get(s)!]);
  return { main, extra };
}

/** «Gila ×3» или «Gila, Ishtar». */
function shipsLabel(ms: RunSummary[]): string {
  const names = ms.map((r) => r.ship_name).filter((s): s is string => !!s);
  if (!names.length) return '';
  const uniq = [...new Set(names)];
  return uniq.length === 1 && names.length > 1 ? `${uniq[0]} ×${names.length}` : uniq.join(', ');
}

/** Короткие имена участников: первое слово, если оно у всех разное. */
function shortNames(ms: RunSummary[]): string[] {
  const first = ms.map((r) => r.char_name.split(' ')[0]);
  return new Set(first).size === first.length ? first : ms.map((r) => r.char_name);
}

function GroupStatusCell({ ms }: { ms: RunSummary[] }) {
  const s = groupStatus(ms);
  return (
    <>
      <StatusChip status={s.main} />
      {s.extra.map(([st, n]) => (
        <small key={st} className={`st-extra s-${st}`} data-testid="grp-st-extra">{st === 'lost' ? t('runs.grp_lost', { n }) : t('runs.grp_st_n', { s: statusLabel(st), n })}</small>
      ))}
    </>
  );
}

/** Итог группы в строке: общий итог, «K/N», если лут известен не у всех окон; мелко — доля на пилота. */
function GroupNetCell({ g, ms }: { g: RunGroup | null | undefined; ms: RunSummary[] }) {
  const n = ms.length;
  if (!g || g.isk_net == null) {
    const pending = ms.some((r) => r.loot?.attribution === 'pending');
    return <span className="net num muted" data-testid="grp-net-cell" title={g ? gapsText(g) : t('runs.net_none')}>{pending ? '…' : '—'}</span>;
  }
  const partial = (g.missing?.length ?? 0) > 0;
  const tip = t('runs.grp_net_tip', { net: fmtIskSigned(g.isk_net), n })
    + (g.per_pilot != null ? '\n' + t('runs.grp_each_lbl', { n }) + ' ' + fmtIskSigned(g.per_pilot) : '')
    + (partial ? '\n' + t('runs.grp_partial', { k: g.loot_known ?? n - g.missing!.length, n, who: gapsText(g) }) : '');
  return (
    <span className={`net num grp-net ${g.isk_net >= 0 ? 'pos' : 'neg'}`} title={tip} data-testid="grp-net-cell">
      <span>{partial && <i className="part-mark" data-testid="grp-part-mark">{g.loot_known ?? n - g.missing!.length}/{n}</i>}{fmtIskSigned(g.isk_net)}</span>
      {g.split === 'split' && g.per_pilot != null && <small className="per-pilot" data-testid="grp-per-pilot">{t('runs.grp_per', { v: fmtIskSigned(g.per_pilot) })}</small>}
    </span>
  );
}

/** Обмен для группы: состояние по всем окнам — «отправлено», «отправлено 2 из 3» и т.п. */
function groupShareKind(ms: RunSummary[], shares: Record<string, ShareStatus>): { k: ShareKind; sent: number } {
  const ks = ms.map((r) => shareKind(shares[r.id]));
  const sent = ks.filter((k) => k === 'sent').length;
  const k: ShareKind = sent === ms.length ? 'sent' : ks.includes('error') ? 'error' : ks.includes('queued') ? 'queued' : sent > 0 ? 'sent' : 'none';
  return { k, sent };
}

function GroupShareMark({ ms, shares }: { ms: RunSummary[]; shares: Record<string, ShareStatus> }) {
  const { k, sent } = groupShareKind(ms, shares);
  const part = sent > 0 && sent < ms.length;
  const title = part ? t('share.grp_sent', { k: sent, n: ms.length }) : t(`share.st.${k}`);
  return <i className={`share-st s-${k}${part ? ' part' : ''}`} data-testid="share-st" data-status={part ? 'partial' : k} title={title}>↑{part ? `${sent}/${ms.length}` : GLYPH[k]}</i>;
}

function GroupShareBox({ ms, shares, connected, onOpen }: { ms: RunSummary[]; shares: Record<string, ShareStatus>; connected: boolean; onOpen: () => void }) {
  if (ms.some((r) => r.status === 'active' || r.ended_at == null)) return null;
  const { k, sent } = groupShareKind(ms, shares);
  const part = sent > 0 && sent < ms.length;
  return (
    <div className="rd-sharebox" data-testid="share-box">
      <span className="lbl">{t('share.title_short')}</span>
      {connected && <span className={`share-st s-${k}`} data-testid="grp-share-state">{part ? t('share.grp_sent', { k: sent, n: ms.length }) : t(`share.st.${k}`)}</span>}
      <button className={k === 'sent' && !part ? 'link-btn' : 'btn sm'} onClick={onOpen} data-testid="share-run">
        {k === 'error' ? t('share.retry') : k === 'sent' && !part ? t('share.run.again') : t('share.run.btn_group', { n: ms.length })}
      </button>
    </div>
  );
}

/** Комнаты забега: спавн, враги (раскрываются), время, урон. */
function RoomsTable({ r, rooms, toggleRoom }: { r: RunSummary; rooms: Set<string>; toggleRoom: (k: string) => void }) {
  return (
    <>
      <div className="rd-head"><span>#</span><span>{t('runs.h_spawn')}</span><span>{t('runs.h_enemies')}</span><span className="r">{t('runs.h_time')}</span><span className="r">{t('runs.h_out')}</span><span className="r">{t('runs.h_in')}</span></div>
      {r.rooms.map((room) => {
        const k = `${r.id}:${room.idx}`;
        const on = rooms.has(k);
        const en = roomEnemies(room);
        return (
          <Fragment key={room.idx}>
            <div className={`rd-row click${on ? ' open' : ''}`} role="button" tabIndex={0} onClick={() => toggleRoom(k)}
              onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggleRoom(k); } }}
              title={on ? t('common.collapse') : t('runs.show_enemies')}>
              <span><i className={`sw r${room.idx}`} />{room.idx}</span>
              <b>{room.spawn}</b>
              <span className="muted en"><IconChevron size={11} className="rchev" />{enemiesShort(room)}</span>
              <span className="r num">{fmtShort(room.duration_s)}</span>
              <span className="r num">{fmtNum(room.dmg_out)}</span>
              <span className="r num">{fmtNum(room.dmg_in)}</span>
            </div>
            {on && (
              <div className="rd-enemies">
                <div className="re-head"><span>{t('runs.e_enemy')}</span><span>{t('runs.e_does')}</span><span className="r">{t('runs.e_hits')}</span><span className="r">{t('runs.e_in')}</span></div>
                {en.map((e) => (
                  <div className="re-row" key={e.name}>
                    <span className="en-name">{e.name}</span>
                    <span className="re-abil"><MobAbilities e={e} /></span>
                    <span className="r num">{e.hits_out || e.hits_in ? fmtNum(e.hits_out) : '—'}</span>
                    <span className="r num" title={e.dmg_in ? t('runs.hits', { n: e.hits_in, v: fmtNum(e.hits_in) }) : undefined}>{e.dmg_in ? fmtNum(e.dmg_in) : e.hits_out || e.hits_in ? fmtNum(e.hits_in) : '—'}</span>
                  </div>
                ))}
                {en.length === 0 && <div className="re-row"><span className="muted">{t('runs.no_fight')}</span></div>}
              </div>
            )}
          </Fragment>
        );
      })}
    </>
  );
}

/** Лут окна в разбивке группы: при «делить на N» — доля (есть у каждого, даже без своих данных); иначе — свой итог
 *  или «нет данных» с причиной. */
function MemberLoot({ r, g }: { r: RunSummary; g: RunGroup }) {
  const l = r.loot;
  const gap = g.missing?.find((x) => x.run_id === r.id);
  const own = l && l.attribution !== 'pending' ? t('runs.grp_own', { v: fmtIskSigned(l.isk_net) }) : gap ? gapWhy(gap) : t('runs.net_none');
  if (g.split === 'split' && g.per_pilot != null) {
    return (
      <span className={`r num m-loot ${g.per_pilot >= 0 ? 'pos' : 'neg'}`} data-testid="member-loot" title={`${t('runs.grp_each_lbl', { n: g.run_ids.length })} ${fmtIskSigned(g.per_pilot)}\n${own}`}>
        <i className="share-mark">1/{g.run_ids.length}</i>{fmtIskSigned(g.per_pilot)}{gap && <i className="nodata-mark" data-testid="member-nodata" title={gapWhy(gap)}>!</i>}
      </span>
    );
  }
  if (l && l.attribution === 'pending') return <span className="r num muted m-loot" data-testid="member-loot" title={t('runs.net_pending')}>…</span>;
  if (!l) return <span className="r muted m-loot small" data-testid="member-loot" title={gap ? gapWhy(gap) : t('runs.net_none')}>{t('runs.no_data')}</span>;
  const net = mineNet(l);
  return <span className={`r num m-loot ${net >= 0 ? 'pos' : 'neg'}`} data-testid="member-loot" title={lootSource(l, null, '')}>{fmtIskSigned(net)}{l.attribution === 'clipboard' && <i className="clip-mark">✓</i>}</span>;
}

/** Раскрытие группы: блок группы, комнаты один раз, участники (по клику — фит, лут по предметам), обмен. */
function GroupDetail({ ms, lead, sync, now, rooms, toggleRoom, shares, shareOn, onShare, onChange }: {
  ms: RunSummary[]; lead: RunSummary; sync: { s: EsiSyncInfo | null; now: string }; now: string; rooms: Set<string>; toggleRoom: (k: string) => void;
  shares: Record<string, ShareStatus>; shareOn: boolean; onShare: () => void; onChange: () => void;
}) {
  const [mem, setMem] = useState<string | null>(null);
  const g = lead.group;
  const n = ms.length;
  // «Делили лут» — только если во флоте были чужие игроки (или уже ответили, что делили с ними)
  const party = g ? g.outsiders || (lead.party?.size ?? 0) > n : false;
  return (
    <div className="run-detail grp-detail" data-testid="grp-detail">
      {g && <GroupBox g={g} onChange={onChange} />}
      {party && <ShareBox r={lead} onChange={onChange} />}
      <div className="grp-sub">{new Set(ms.map((m) => m.rooms.length)).size > 1 ? t('runs.grp_rooms', { name: lead.char_name }) : t('runs.grp_rooms_all')}</div>
      <RoomsTable r={lead} rooms={rooms} toggleRoom={toggleRoom} />
      <div className="grp-sub">{t('runs.grp_members')}</div>
      <div className="gm-head"><span /><span>{t('runs.h_pilot')}</span><span>{t('runs.h_ship')}</span><span className="r">{t('runs.h_time')}</span><span className="r">{t('runs.h_out')}</span><span className="r">{t('runs.h_in')}</span><span className="r">{t('runs.h_loot')}</span><span>{t('runs.h_tier')}</span></div>
      {ms.map((r) => {
        const on = mem === r.id;
        const l = r.loot;
        const gap = g?.missing?.find((x) => x.run_id === r.id);
        return (
          <Fragment key={r.id}>
            <div className={`gm-row${on ? ' open' : ''}`} role="button" tabIndex={0} data-testid="grp-member" title={t('runs.grp_member_open')}
              onClick={() => setMem(on ? null : r.id)} onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setMem(on ? null : r.id); } }}>
              <IconChevron size={11} className="rchev" />
              <b className="gm-name">{r.char_name}{r.status !== 'completed' && <> <StatusChip status={r.status} /></>}</b>
              <span className="muted gm-ship">{shipFitLabel(r) ?? '—'}</span>
              <span className="r num">{fmtShort(r.duration_s)}</span>
              <span className="r num">{fmtNum(r.dmg_out)}</span>
              <span className="r num">{fmtNum(r.dmg_in)}</span>
              {g ? <MemberLoot r={r} g={g} /> : <NetCell r={r} />}
              <span><TierChip tier={r.tier} source={r.tier_source} weather={r.weather} filament={r.filament} short /></span>
            </div>
            {on && (
              <div className="gm-detail" data-testid="grp-member-detail">
                <div className="rd-foot muted">
                  {r.ship_name && <>{t('runs.ship', { s: r.ship_name })} · </>}{t('runs.foot', { a: fmtTime(r.started_at), b: fmtTime(r.ended_at), d: fmtNum(r.dmg_in) })}
                </div>
                <div className="rd-loot">
                  <div className="rd-loot-head">
                    {l && l.attribution !== 'pending' ? <LootSummary l={l} /> : <span className="muted">{l ? t('runs.loot_after_sync') : `${t('runs.loot_none')} — ${gap ? gapWhy(gap) : t('loot.src.none')}`}</span>}
                  </div>
                  {l && <div className="loot-src"><i className={`src-dot ${l.attribution}`} /><span>{lootSource(l, sync.s, now)}</span></div>}
                  {l && l.attribution !== 'pending' && <LootItems l={l} />}
                  {l && <CopiesNote l={l} />}
                </div>
                {(r.fit_hash || r.ship_item_id) && <FitPanel hash={r.fit_hash} stale={r.fit_stale} title={t('fit.entry')} />}
              </div>
            )}
          </Fragment>
        );
      })}
      <GroupShareBox ms={ms} shares={shares} connected={shareOn} onOpen={onShare} />
    </div>
  );
}

export default function RunsTab() {
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [who, setWho] = useState<number>(0);
  const [edit, setEdit] = useState<string | null>(null);
  const [rooms, setRooms] = useState<Set<string>>(new Set());
  const [sync, setSync] = useState<{ s: EsiSyncInfo | null; now: string }>({ s: null, now: new Date().toISOString().slice(0, 19) });
  useEffect(() => { getSnapshot().then((x) => setSync({ s: x.esi_sync ?? null, now: x.now })).catch(() => {}); }, []);
  const toggleRoom = (k: string) => setRooms((cur) => { const n = new Set(cur); if (n.has(k)) n.delete(k); else n.add(k); return n; });

  const reload = () => getRuns(500, 0).then(setRuns).catch(() => setRuns([]));
  useEffect(() => { reload(); }, []);
  // обмен результатами: значки — только когда обмен подключён
  const [shareOn, setShareOn] = useState(false);
  const [shareDlg, setShareDlg] = useState<RunSummary[] | null>(null);
  const [shares, setShares] = useState<Record<string, ShareStatus>>({});
  const reloadShare = () => {
    shareInfo().then((i) => setShareOn(i.connected)).catch(() => {});
    shareStatuses().then(setShares).catch(() => {});
  };
  useEffect(() => { reloadShare(); return subscribeShare(reloadShare); }, []);
  // тир группы правится сразу у всех её окон (у окна с тиром по сожжённому филаменту ядро правку не примет)
  const saveTier = (ids: string[], tier: number | null, weather: string | null) => {
    setEdit(null);
    Promise.all(ids.map((id) => setRunTier(id, tier, weather))).then(reload).catch(console.error);
  };

  const chars = useMemo(() => {
    const m = new Map<number, string>();
    runs?.forEach((r) => m.set(r.char_id, r.char_name));
    return [...m.entries()];
  }, [runs]);

  const entries = useMemo(() => toEntries(runs ?? []), [runs]);
  const days = useMemo(() => {
    // группа находится, если в ней есть выбранный персонаж
    const list = entries.filter((e) => !who || (e.members ?? [e.run]).some((r) => r.char_id === who));
    const g = new Map<string, Entry[]>();
    list.forEach((e) => {
      const k = localDay(e.start);
      g.set(k, [...(g.get(k) ?? []), e]);
    });
    return [...g.entries()];
  }, [entries, who]);

  return (
    <div className="page">
      <PageHead
        title={t('nav.runs')}
        sub={runs ? t('runs.in_history', { n: entries.length }) : '…'}
        right={chars.length > 1 && (
          <Segmented value={who} onChange={setWho} options={[{ v: 0, label: t('common.all') }, ...chars.map(([id, n]) => ({ v: id, label: n }))]} />
        )}
      />
      <div className="legend-row">
        <span><i className="sw r1" />{t('ov.room')} 1</span>
        <span><i className="sw r2" />{t('ov.room')} 2</span>
        <span><i className="sw r3" />{t('ov.room')} 3</span>
        <span className="muted">· {t('runs.legend')}</span>
      </div>
      {runs && runs.length === 0 && <div className="empty card">{t('runs.empty')}</div>}
      {days.map(([day, list]) => {
        const comp = list.filter((e) => (e.members ? groupStatus(e.members).main : e.run.status) === 'completed');
        const dur = (e: Entry) => (e.members ? e.run.group?.duration_s ?? e.run.duration_s : e.run.duration_s);
        const avg = comp.length ? comp.reduce((a, e) => a + dur(e), 0) / comp.length : null;
        return (
          <section className="day" key={day}>
            <header className="day-head">
              <b>{fmtDate(day + 'T12:00:00')}</b><span className="muted">{fmtWeekday(day)}</span>
              <span className="spacer" />
              <span className="muted">{t('runs.n', { n: list.length })}{avg != null && <> · {t('ov.avg')} <span className="num">{fmtShort(avg)}</span></>}</span>
            </header>
            <div className="card runs">
              {list.map((e) => {
                const ms = e.members;
                const r = e.run; // одиночный забег или ведущее окно группы (больше всего комнат)
                const tr = ms ? tierRun(ms, r) : r;
                const ids = ms ? ms.map((m) => m.id) : [r.id];
                const active = (ms ?? [r]).some((m) => m.status === 'active');
                const isOpen = open === e.key;
                const toggle = () => setOpen(isOpen ? null : e.key);
                const names = ms ? shortNames(ms) : [];
                return (
                <Fragment key={e.key}>
                  <div role="button" tabIndex={0} className={`run-row${isOpen ? ' open' : ''}${ms ? ' grp' : ''}`} data-group={ms ? ms.length : undefined} onClick={toggle}
                    onKeyDown={(ev) => { if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); toggle(); } }}>
                    <IconChevron size={14} className="chev" />
                    <span className="num t">{fmtTime(e.start)}</span>
                    {ms ? (
                      <span className="char grp-char" title={`${t('runs.grp_title')}: ${ms.map((m) => m.char_name + (m.ship_name ? ` (${m.ship_name})` : '')).join(', ')}`}>
                        <span className="grp-line1"><b className="grp-n" data-testid="grp-ships">{t('runs.grp_ships', { n: ms.length })}</b>{shipsLabel(ms) && <span className="grp-ship"> · {shipsLabel(ms)}</span>}</span>
                        <small className="grp-names" data-testid="grp-names">{names.join(' · ')}</small>
                      </span>
                    ) : (
                      <span className="char">{r.char_name}{r.ship_name && <small className="fit-tag" title={r.fit_stale && !r.fit_hash ? t('runs.fit_stale') : undefined}>{shipFitLabel(r)}</small>}</span>
                    )}
                    <span className="st">
                      {ms ? <GroupStatusCell ms={ms} /> : <StatusChip status={r.status} />}
                      {shareOn && !active && (ms ? <GroupShareMark ms={ms} shares={shares} /> : <ShareMark st={shares[r.id]} />)}
                    </span>
                    <span className="tr"><TierChip tier={tr.tier} source={tr.tier_source} weather={tr.weather} filament={tr.filament} short
                      title={tr.tier == null ? t('runs.tier_set') : undefined}
                      onClick={() => setEdit(edit === e.key ? null : e.key)} /></span>
                    <span className="wt"><WeatherChip weather={tr.weather} level={tr.weather_level} short /></span>
                    <RoomStrip run={r} />
                    <span className="dur num">{fmtShort(ms ? r.group?.duration_s ?? r.duration_s : r.duration_s)}</span>
                    {ms ? <GroupNetCell g={r.group} ms={ms} /> : <NetCell r={r} />}
                    {/* «Поделиться» прямо в строке — не раскрывая забег; у группы — одна кнопка на все окна */}
                    {!active ? (
                      <button className={`share-row s-${ms ? groupShareKind(ms, shares).k : shareKind(shares[r.id])}`} data-testid="share-row"
                        title={(shareOn ? (ms ? (() => { const x = groupShareKind(ms, shares); return x.sent > 0 && x.sent < ms.length ? t('share.grp_sent', { k: x.sent, n: ms.length }) : t(`share.st.${x.k}`); })() : t(`share.st.${shareKind(shares[r.id])}`)) : t('share.run.btn')) + ' — ' + t('share.run.btn')}
                        onClick={(ev) => { ev.stopPropagation(); setShareDlg(ms ?? [r]); }} onKeyDown={(ev) => ev.stopPropagation()}>
                        <IconShare size={14} />
                      </button>
                    ) : <span />}
                  </div>
                  {tr.filament_candidates.length > 0 && edit !== e.key && (
                    <div className="run-cands">
                      <span className="muted">{t('runs.cands')}</span>
                      {tr.filament_candidates.map((c) => {
                        const f = parseFilament(c);
                        return (
                          <button key={c} className="cand" disabled={!f} onClick={() => f && saveTier(ids, f.tier, f.weather)}>{c}</button>
                        );
                      })}
                    </div>
                  )}
                  {edit === e.key && (
                    <div className="run-tier-edit">
                      <div className="rte-head">
                        <b>{t('runs.fil_head')}</b>
                        <span className="muted">{t(`runs.fil_src.${tr.tier_source === 'cargo' || tr.tier_source === 'manual' || tr.tier_source === 'esi' || tr.tier_source === 'overmind' ? tr.tier_source : 'none'}`)}</span>
                        <span className="spacer" />
                        <button className="btn ghost sm" onClick={() => setEdit(null)}>{t('common.close')}</button>
                      </div>
                      {/* достоверный тир ручной выбор не перекрывает: по сожжённому филаменту — не правится вовсе,
                          по Овермайнду из журнала — можно уточнить только погоду того же тира */}
                      {tierByFilament(tr.tier_source) && <p className="muted rte-locked" data-testid="tier-locked">{t('runs.fil_locked')}</p>}
                      {tr.tier_source === 'overmind' && tr.tier != null && <p className="muted rte-locked" data-testid="tier-log-lock">{t('runs.fil_log_lock', { n: tr.tier })}</p>}
                      {tr.filament_candidates.length > 0 && !tierByFilament(tr.tier_source) && (
                        <div className="run-cands inline">
                          <span className="muted">{t('runs.cands_esi')}</span>
                          {tr.filament_candidates.map((c) => {
                            const f = parseFilament(c);
                            return <button key={c} className="cand" disabled={!f} onClick={() => f && saveTier(ids, f.tier, f.weather)}>{c}</button>;
                          })}
                        </div>
                      )}
                      {!tierByFilament(tr.tier_source) && (
                        <FilamentGrid value={tr.tier != null && (tr.tier_source === 'manual' || (tr.tier_source === 'overmind' && tr.filament)) ? { tier: tr.tier, weather: tr.weather } : null}
                          onPick={(t, w) => saveTier(ids, t, w)}
                          onReset={tr.tier_source === 'manual' || (tr.tier_source === 'overmind' && tr.filament) ? () => saveTier(ids, null, null) : undefined}
                          resetLabel={t('runs.tier_reset')} />
                      )}
                    </div>
                  )}
                  {isOpen && ms && (
                    <GroupDetail ms={ms} lead={r} sync={sync} now={sync.now} rooms={rooms} toggleRoom={toggleRoom}
                      shares={shares} shareOn={shareOn} onShare={() => setShareDlg(ms)} onChange={reload} />
                  )}
                  {isOpen && !ms && (
                    <div className="run-detail">
                      <RoomsTable r={r} rooms={rooms} toggleRoom={toggleRoom} />
                      <div className="rd-foot muted">
                        {r.ship_name && <>{t('runs.ship', { s: r.ship_name })} · </>}{t('runs.foot', { a: fmtTime(r.started_at), b: fmtTime(r.ended_at), d: fmtNum(r.dmg_in) })}
                      </div>
                      <LootBlock r={r} sync={sync.s} now={sync.now} onChange={reload} />
                      <RunShareBox r={r} st={shares[r.id]} connected={shareOn} onDone={reloadShare} />
                      {(r.fit_hash || r.ship_item_id) && <FitPanel hash={r.fit_hash} stale={r.fit_stale} title={t('fit.entry')} />}
                    </div>
                  )}
                </Fragment>
                );
              })}
            </div>
          </section>
        );
      })}
      {shareDlg && <ShareRunDialog run={shareDlg[0]} group={shareDlg.length > 1 ? shareDlg : undefined} status={shares[shareDlg[0].id]} statuses={shares}
        onClose={() => setShareDlg(null)} onSent={reloadShare} />}
    </div>
  );
}
