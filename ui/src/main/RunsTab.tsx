import { Fragment, useEffect, useMemo, useState } from 'react';
import type { Enemy, EsiSyncInfo, RoomSummary, RunSummary, ShareStatus } from '../types';
import { getRuns, getSnapshot, setGroupSplit, setRunShare, setRunTier, shareInfo, shareStatuses, subscribeShare } from '../api';
import { ShareRunDialog } from './ShareRun';
import { isShareQuota } from './ShareSettings';
import { FilamentGrid, StatusChip, TierChip, WeatherChip } from '../common';
import { parseFilament, tierByFilament } from '../tiers';
import { fmtDate, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime, fmtWeekday, localDay } from '../format';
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

/** Группа своих окон: общий итог и «делить поровну / у каждого свой». */
function GroupBox({ r, onChange }: { r: RunSummary; onChange: () => void }) {
  const g = r.group;
  if (!g) return null;
  const pick = (m: 'split' | 'own') => setGroupSplit(g.id, m).then(onChange).catch(console.error);
  return (
    <div className="rd-group">
      <span className="lbl">{t('runs.group')}</span>
      <b>{g.chars.join(' + ')}</b>
      <span className="muted">· {t('runs.group_time')} <span className="num">{fmtShort(g.duration_s)}</span>{g.isk_net != null && <> · {t('runs.group_net')} <b className={`num ${g.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(g.isk_net)}</b></>}</span>
      <span className="spacer" />
      <Segmented value={g.split ?? 'own'} onChange={pick} options={[{ v: 'split' as const, label: t('ov.split_n', { n: g.run_ids.length }) }, { v: 'own' as const, label: t('ov.split_own') }]} />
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
  const seen = p?.others.length ? t('runs.seen', { who: p.others.join(', ') }) : p?.sources.length ? t('runs.seen_fleet') : null;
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
      <GroupBox r={r} onChange={onChange} />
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
  const [shareDlg, setShareDlg] = useState<RunSummary | null>(null);
  const [shares, setShares] = useState<Record<string, ShareStatus>>({});
  const reloadShare = () => {
    shareInfo().then((i) => setShareOn(i.connected)).catch(() => {});
    shareStatuses().then(setShares).catch(() => {});
  };
  useEffect(() => { reloadShare(); return subscribeShare(reloadShare); }, []);
  const saveTier = (id: string, tier: number | null, weather: string | null) => {
    setEdit(null);
    setRunTier(id, tier, weather).then(reload).catch(console.error);
  };

  const chars = useMemo(() => {
    const m = new Map<number, string>();
    runs?.forEach((r) => m.set(r.char_id, r.char_name));
    return [...m.entries()];
  }, [runs]);

  const days = useMemo(() => {
    const list = (runs ?? []).filter((r) => !who || r.char_id === who);
    const g = new Map<string, RunSummary[]>();
    list.forEach((r) => {
      const k = localDay(r.started_at);
      g.set(k, [...(g.get(k) ?? []), r]);
    });
    return [...g.entries()];
  }, [runs, who]);

  return (
    <div className="page">
      <PageHead
        title={t('nav.runs')}
        sub={runs ? t('runs.in_history', { n: runs.length }) : '…'}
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
        const comp = list.filter((r) => r.status === 'completed');
        const avg = comp.length ? comp.reduce((a, r) => a + r.duration_s, 0) / comp.length : null;
        return (
          <section className="day" key={day}>
            <header className="day-head">
              <b>{fmtDate(day + 'T12:00:00')}</b><span className="muted">{fmtWeekday(day)}</span>
              <span className="spacer" />
              <span className="muted">{t('runs.n', { n: list.length })}{avg != null && <> · {t('ov.avg')} <span className="num">{fmtShort(avg)}</span></>}</span>
            </header>
            <div className="card runs">
              {list.map((r) => (
                <Fragment key={r.id}>
                  <div role="button" tabIndex={0} className={`run-row${open === r.id ? ' open' : ''}`} onClick={() => setOpen(open === r.id ? null : r.id)}
                    onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setOpen(open === r.id ? null : r.id); } }}>
                    <IconChevron size={14} className="chev" />
                    <span className="num t">{fmtTime(r.started_at)}</span>
                    <span className="char">{r.char_name}{r.group_id && <small className="grp-tag" title={t('runs.grp_title')}>👥 {r.group?.run_ids.length ?? 2}</small>}{r.ship_name && <small className="fit-tag" title={r.fit_stale && !r.fit_hash ? t('runs.fit_stale') : undefined}>{shipFitLabel(r)}</small>}</span>
                    <span className="st"><StatusChip status={r.status} />{shareOn && r.status !== 'active' && <ShareMark st={shares[r.id]} />}</span>
                    <span className="tr"><TierChip tier={r.tier} source={r.tier_source} weather={r.weather} filament={r.filament} short
                      title={r.tier == null ? t('runs.tier_set') : undefined}
                      onClick={() => setEdit(edit === r.id ? null : r.id)} /></span>
                    <span className="wt"><WeatherChip weather={r.weather} level={r.weather_level} short /></span>
                    <RoomStrip run={r} />
                    <span className="dur num">{fmtShort(r.duration_s)}</span>
                    <NetCell r={r} />
                    {/* «Поделиться» прямо в строке — не раскрывая забег */}
                    {r.status !== 'active' ? (
                      <button className={`share-row s-${shareKind(shares[r.id])}`} data-testid="share-row"
                        title={t(shareOn ? `share.st.${shareKind(shares[r.id])}` : 'share.run.btn') + ' — ' + t('share.run.btn')}
                        onClick={(e) => { e.stopPropagation(); setShareDlg(r); }} onKeyDown={(e) => e.stopPropagation()}>
                        <IconShare size={14} />
                      </button>
                    ) : <span />}
                  </div>
                  {r.filament_candidates.length > 0 && edit !== r.id && (
                    <div className="run-cands">
                      <span className="muted">{t('runs.cands')}</span>
                      {r.filament_candidates.map((c) => {
                        const f = parseFilament(c);
                        return (
                          <button key={c} className="cand" disabled={!f} onClick={() => f && saveTier(r.id, f.tier, f.weather)}>{c}</button>
                        );
                      })}
                    </div>
                  )}
                  {edit === r.id && (
                    <div className="run-tier-edit">
                      <div className="rte-head">
                        <b>{t('runs.fil_head')}</b>
                        <span className="muted">{t(`runs.fil_src.${r.tier_source === 'cargo' || r.tier_source === 'manual' || r.tier_source === 'esi' || r.tier_source === 'overmind' ? r.tier_source : 'none'}`)}</span>
                        <span className="spacer" />
                        <button className="btn ghost sm" onClick={() => setEdit(null)}>{t('common.close')}</button>
                      </div>
                      {/* достоверный тир ручной выбор не перекрывает: по сожжённому филаменту — не правится вовсе,
                          по Овермайнду из журнала — можно уточнить только погоду того же тира */}
                      {tierByFilament(r.tier_source) && <p className="muted rte-locked" data-testid="tier-locked">{t('runs.fil_locked')}</p>}
                      {r.tier_source === 'overmind' && r.tier != null && <p className="muted rte-locked" data-testid="tier-log-lock">{t('runs.fil_log_lock', { n: r.tier })}</p>}
                      {r.filament_candidates.length > 0 && !tierByFilament(r.tier_source) && (
                        <div className="run-cands inline">
                          <span className="muted">{t('runs.cands_esi')}</span>
                          {r.filament_candidates.map((c) => {
                            const f = parseFilament(c);
                            return <button key={c} className="cand" disabled={!f} onClick={() => f && saveTier(r.id, f.tier, f.weather)}>{c}</button>;
                          })}
                        </div>
                      )}
                      {!tierByFilament(r.tier_source) && (
                        <FilamentGrid value={r.tier != null && (r.tier_source === 'manual' || (r.tier_source === 'overmind' && r.filament)) ? { tier: r.tier, weather: r.weather } : null}
                          onPick={(t, w) => saveTier(r.id, t, w)}
                          onReset={r.tier_source === 'manual' || (r.tier_source === 'overmind' && r.filament) ? () => saveTier(r.id, null, null) : undefined}
                          resetLabel={t('runs.tier_reset')} />
                      )}
                    </div>
                  )}
                  {open === r.id && (
                    <div className="run-detail">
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
                      <div className="rd-foot muted">
                        {r.ship_name && <>{t('runs.ship', { s: r.ship_name })} · </>}{t('runs.foot', { a: fmtTime(r.started_at), b: fmtTime(r.ended_at), d: fmtNum(r.dmg_in) })}
                      </div>
                      <LootBlock r={r} sync={sync.s} now={sync.now} onChange={reload} />
                      <RunShareBox r={r} st={shares[r.id]} connected={shareOn} onDone={reloadShare} />
                      {(r.fit_hash || r.ship_item_id) && <FitPanel hash={r.fit_hash} stale={r.fit_stale} title={t('fit.entry')} />}
                    </div>
                  )}
                </Fragment>
              ))}
            </div>
          </section>
        );
      })}
      {shareDlg && <ShareRunDialog run={shareDlg} status={shares[shareDlg.id]} onClose={() => setShareDlg(null)} onSent={reloadShare} />}
    </div>
  );
}
