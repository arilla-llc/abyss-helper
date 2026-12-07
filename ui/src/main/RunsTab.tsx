import { Fragment, useEffect, useMemo, useState } from 'react';
import type { Enemy, EsiSyncInfo, RoomSummary, RunSummary } from '../types';
import { getRuns, getSnapshot, setGroupSplit, setRunShare, setRunTier } from '../api';
import { FilamentGrid, StatusChip, TierChip, WeatherChip } from '../common';
import { parseFilament } from '../tiers';
import { fmtDate, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime, fmtWeekday, localDay, plural } from '../format';
import { MobAbilities } from '../threats';
import { CopiesNote, LootItems, LootSummary, lootSource, mineNet } from '../loot';
import { IconChevron } from '../icons';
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
    <div className="strip" title="Шкала — 20 минут">
      {run.rooms.map((r) => (
        <div
          key={r.idx}
          className={`seg-room r${r.idx}${r.duration_s >= 360 ? ' long' : ''}`}
          style={{ width: `${(r.duration_s / LIMIT) * 100}%` }}
          title={`Комната ${r.idx}: ${r.spawn} — ${fmtShort(r.duration_s)}`}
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
  return `${e.length} ${plural(e.length, 'тип', 'типа', 'типов')} · ${first}${e.length > 2 ? ', …' : ''}`;
}

/** Итог забега в строке списка. */
function NetCell({ r }: { r: RunSummary }) {
  const l = r.loot;
  if (!l) return <span className="net num muted" title="Нет данных о луте — забег до подключения ESI">—</span>;
  if (l.attribution === 'pending') return <span className="net num muted" title="Ждём синхронизацию ESI">…</span>;
  const mark = l.attribution === 'split' ? '≈' : '';
  const net = mineNet(l);
  const tip = `Лут +${fmtIsk(l.isk_loot)} · филамент −${fmtIsk(l.isk_burned)} — ${lootSource(l, null, '')}`
    + (l.isk_mine != null ? `\nИтог забега ${fmtIskSigned(l.isk_net)} · ваша доля ${l.share_label ?? ''}: ${fmtIskSigned(l.isk_mine)}` : '');
  return (
    <span className={`net num ${net >= 0 ? 'pos' : 'neg'}`} title={tip}>
      {l.isk_mine != null && <i className="share-mark">{l.share_label?.split(' ')[0]}</i>}
      {mark}{fmtIskSigned(net)}{l.attribution === 'clipboard' && <i className="clip-mark" title="Точно по копиям трюма">✓</i>}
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
      <span className="lbl">Забег группой</span>
      <b>{g.chars.join(' + ')}</b>
      <span className="muted">· время группы <span className="num">{fmtShort(g.duration_s)}</span>{g.isk_net != null && <> · общий итог <b className={`num ${g.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(g.isk_net)}</b></>}</span>
      <span className="spacer" />
      <Segmented value={g.split ?? 'own'} onChange={pick} options={[{ v: 'split' as const, label: `Делить на ${g.run_ids.length}` }, { v: 'own' as const, label: 'У каждого свой' }]} />
    </div>
  );
}

/** «Сколько человек делили лут» — доля 1/N. */
function ShareBox({ r, onChange }: { r: RunSummary; onChange: () => void }) {
  const p = r.party;
  const size = p?.size ?? null;
  const own = r.group?.run_ids.length ?? 1;
  const set = (n: number | null) => setRunShare(r.id, n).then(onChange).catch(console.error);
  const seen = p?.others.length ? `видны: ${p.others.join(', ')}` : p?.sources.length ? 'флот (ESI / чат флота)' : null;
  return (
    <div className="rd-share">
      <span className="lbl">Делили лут</span>
      <div className="seg-mini">
        {[1, 2, 3, 4, 5].filter((n) => n >= own).map((n) => (
          <button key={n} className={(size ?? own) === n ? 'on' : ''} onClick={() => set(n)} title={n === own ? 'Только свои окна' : `Ваша доля ${own}/${n}`}>{n}</button>
        ))}
      </div>
      {size != null && size > own && <span className="share-tag">ваша доля {own}/{size}</span>}
      {seen && <span className="muted">· похоже на группу — {seen}</span>}
      {size != null && <button className="link-btn" onClick={() => set(null)}>сбросить</button>}
    </div>
  );
}

function LootBlock({ r, sync, now, onChange }: { r: RunSummary; sync: EsiSyncInfo | null; now: string; onChange: () => void }) {
  const l = r.loot;
  return (
    <div className="rd-loot">
      <GroupBox r={r} onChange={onChange} />
      <div className="rd-loot-head">
        {l && l.attribution !== 'pending' ? <LootSummary l={l} /> : <span className="muted">{l ? 'Лут появится после синхронизации ESI' : 'Лут: нет данных'}</span>}
      </div>
      <div className="loot-src"><i className={`src-dot ${l?.attribution ?? 'none'}`} /><span>{lootSource(l, sync, now)}</span></div>
      {l && l.attribution !== 'pending' && <LootItems l={l} />}
      {l && <CopiesNote l={l} />}
      <ShareBox r={r} onChange={onChange} />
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
        title="Забеги"
        sub={runs ? `${runs.length} ${plural(runs.length, 'забег', 'забега', 'забегов')} в истории` : '…'}
        right={chars.length > 1 && (
          <Segmented value={who} onChange={setWho} options={[{ v: 0, label: 'Все' }, ...chars.map(([id, n]) => ({ v: id, label: n }))]} />
        )}
      />
      <div className="legend-row">
        <span><i className="sw r1" />Комната 1</span>
        <span><i className="sw r2" />Комната 2</span>
        <span><i className="sw r3" />Комната 3</span>
        <span className="muted">· длина полосы — доля от 20 минут · справа итог ISK: ✓ точно по трюму, ≈ поделено между забегами, ⅓ — ваша доля в группе</span>
      </div>
      {runs && runs.length === 0 && <div className="empty card">Забегов пока нет. Они появятся, как только трекер увидит вход в абисс в логах.</div>}
      {days.map(([day, list]) => {
        const comp = list.filter((r) => r.status === 'completed');
        const avg = comp.length ? comp.reduce((a, r) => a + r.duration_s, 0) / comp.length : null;
        return (
          <section className="day" key={day}>
            <header className="day-head">
              <b>{fmtDate(day + 'T12:00:00')}</b><span className="muted">{fmtWeekday(day)}</span>
              <span className="spacer" />
              <span className="muted">{list.length} {plural(list.length, 'забег', 'забега', 'забегов')}{avg != null && <> · ср. <span className="num">{fmtShort(avg)}</span></>}</span>
            </header>
            <div className="card runs">
              {list.map((r) => (
                <Fragment key={r.id}>
                  <div role="button" tabIndex={0} className={`run-row${open === r.id ? ' open' : ''}`} onClick={() => setOpen(open === r.id ? null : r.id)}
                    onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); setOpen(open === r.id ? null : r.id); } }}>
                    <IconChevron size={14} className="chev" />
                    <span className="num t">{fmtTime(r.started_at)}</span>
                    <span className="char">{r.char_name}{r.group_id && <small className="grp-tag" title="Забег группой своих окон">👥 {r.group?.run_ids.length ?? 2}</small>}{r.ship_name && <small className="fit-tag" title={r.fit_stale && !r.fit_hash ? 'Фит не снят — уточнится после синхронизации ассетов' : undefined}>{shipFitLabel(r)}</small>}</span>
                    <span className="st"><StatusChip status={r.status} /></span>
                    <span className="tr"><TierChip tier={r.tier} source={r.tier_source} weather={r.weather} filament={r.filament} short
                      title={r.tier == null ? 'Тир неизвестен — нажмите, чтобы указать' : undefined}
                      onClick={() => setEdit(edit === r.id ? null : r.id)} /></span>
                    <span className="wt"><WeatherChip weather={r.weather} level={r.weather_level} short /></span>
                    <RoomStrip run={r} />
                    <span className="dur num">{fmtShort(r.duration_s)}</span>
                    <NetCell r={r} />
                  </div>
                  {r.filament_candidates.length > 0 && edit !== r.id && (
                    <div className="run-cands">
                      <span className="muted">Филамент по ESI — один из:</span>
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
                        <b>Филамент забега</b>
                        <span className="muted">{r.tier_source === 'manual' ? 'выбран вручную' : r.tier_source === 'esi' ? 'по ESI' : r.tier_source === 'overmind' ? 'сейчас — по Овермайнду' : 'тир не определён'}</span>
                        <span className="spacer" />
                        <button className="btn ghost sm" onClick={() => setEdit(null)}>Закрыть</button>
                      </div>
                      {r.filament_candidates.length > 0 && (
                        <div className="run-cands inline">
                          <span className="muted">Варианты по ESI:</span>
                          {r.filament_candidates.map((c) => {
                            const f = parseFilament(c);
                            return <button key={c} className="cand" disabled={!f} onClick={() => f && saveTier(r.id, f.tier, f.weather)}>{c}</button>;
                          })}
                        </div>
                      )}
                      <FilamentGrid value={r.tier != null && r.tier_source === 'manual' ? { tier: r.tier, weather: r.weather } : null}
                        onPick={(t, w) => saveTier(r.id, t, w)}
                        onReset={r.tier_source === 'manual' ? () => saveTier(r.id, null, null) : undefined}
                        resetLabel="Сбросить — определять автоматически" />
                    </div>
                  )}
                  {open === r.id && (
                    <div className="run-detail">
                      <div className="rd-head"><span>#</span><span>Спавн</span><span>Враги</span><span className="r">Время</span><span className="r">Нанесено</span><span className="r">Получено</span></div>
                      {r.rooms.map((room) => {
                        const k = `${r.id}:${room.idx}`;
                        const on = rooms.has(k);
                        const en = roomEnemies(room);
                        return (
                          <Fragment key={room.idx}>
                            <div className={`rd-row click${on ? ' open' : ''}`} role="button" tabIndex={0} onClick={() => toggleRoom(k)}
                              onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggleRoom(k); } }}
                              title={on ? 'Свернуть' : 'Показать всех врагов'}>
                              <span><i className={`sw r${room.idx}`} />{room.idx}</span>
                              <b>{room.spawn}</b>
                              <span className="muted en"><IconChevron size={11} className="rchev" />{enemiesShort(room)}</span>
                              <span className="r num">{fmtShort(room.duration_s)}</span>
                              <span className="r num">{fmtNum(room.dmg_out)}</span>
                              <span className="r num">{fmtNum(room.dmg_in)}</span>
                            </div>
                            {on && (
                              <div className="rd-enemies">
                                <div className="re-head"><span>Враг</span><span>Что делает</span><span className="r">Наши попадания</span><span className="r">По нам</span></div>
                                {en.map((e) => (
                                  <div className="re-row" key={e.name}>
                                    <span className="en-name">{e.name}</span>
                                    <span className="re-abil"><MobAbilities e={e} /></span>
                                    <span className="r num">{e.hits_out || e.hits_in ? fmtNum(e.hits_out) : '—'}</span>
                                    <span className="r num" title={e.dmg_in ? `${fmtNum(e.hits_in)} попаданий` : undefined}>{e.dmg_in ? fmtNum(e.dmg_in) : e.hits_out || e.hits_in ? fmtNum(e.hits_in) : '—'}</span>
                                  </div>
                                ))}
                                {en.length === 0 && <div className="re-row"><span className="muted">Боя не было</span></div>}
                              </div>
                            )}
                          </Fragment>
                        );
                      })}
                      <div className="rd-foot muted">
                        {r.ship_name && <>Корабль {r.ship_name} · </>}Вход {fmtTime(r.started_at)} · выход {fmtTime(r.ended_at)} · получено урона {fmtNum(r.dmg_in)}
                      </div>
                      <LootBlock r={r} sync={sync.s} now={sync.now} onChange={reload} />
                      {(r.fit_hash || r.ship_item_id) && <FitPanel hash={r.fit_hash} stale={r.fit_stale} title="Фит на входе" />}
                    </div>
                  )}
                </Fragment>
              ))}
            </div>
          </section>
        );
      })}
    </div>
  );
}
