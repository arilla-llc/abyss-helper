// «Сейчас» — экран между забегами: «Готов к заходу?» по каждому персонажу, разбор последнего забега,
// итог за сегодня. Идущий забег — одной строкой (подробности — в оверлее).
import { useEffect, useState, type ReactNode } from 'react';
import type { CharLive, EsiCharacter, Readiness, RunSummary, Snapshot } from '../types';
import { esiCharacters, subscribeEsi } from '../api';
import { StatusChip, TierChip, WeatherChip } from '../common';
import { fmtAgo, fmtDur, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime, plural } from '../format';
import { IconAlert, IconAnchor } from '../icons';
import { PageHead } from './MainWindow';
import { FitPanel, fitShort, shipFitLabel } from './FitView';
import { dayCaption, Popover, RunLootLine, TodayBreakdown } from '../loot';
import { EsiConnectCard } from './EsiConnectCard';
import { threatLines } from '../threats';
import { fmtAvg, KIND_RU, MIN_SUPPLY_RUNS, supplyText, supplyTitle } from '../supplies';

export default function NowTab({ snap, onSettings }: { snap: Snapshot | null; onSettings: () => void }) {
  const [esi, setEsi] = useState<EsiCharacter[] | null>(null);
  useEffect(() => {
    esiCharacters().then(setEsi).catch(() => setEsi([]));
    return subscribeEsi(setEsi);
  }, []);
  if (!snap) return <div className="loading">Загрузка…</div>;
  const live = snap.chars.filter((c) => c.run);
  const idle = snap.chars.filter((c) => !c.run);
  const t = snap.today;
  // разбор — самый свежий завершённый забег
  const last = snap.chars.map((c) => c.last_run).filter((r): r is RunSummary => !!r)
    .sort((a, b) => (b.ended_at ?? b.started_at).localeCompare(a.ended_at ?? a.started_at))[0];
  return (
    <div className="page">
      <PageHead
        title="Сейчас"
        sub={live.length ? `${live.length} ${plural(live.length, 'персонаж', 'персонажа', 'персонажей')} в абиссе` : 'Между забегами'}
        right={<span className="clock num">{fmtTime(snap.now)}</span>}
      />
      <EsiConnectCard onSettings={onSettings} />
      {!snap.logs_ok && (
        <div className="banner warn">
          <IconAlert size={18} />
          <div><b>Логи не найдены.</b> Укажите папку с логами EVE в настройках — обычно это <code>Documents\EVE\logs</code>.</div>
          <button className="btn" onClick={onSettings}>Настройки</button>
        </div>
      )}
      {live.map((c) => <InAbyssRow key={c.char_id} c={c} />)}
      {idle.length > 0 && (
        <section className="section">
          <h2>Готов к заходу?</h2>
          <div className="ready-grid">
            {idle.map((c) => <ReadyCard key={c.char_id} c={c} esi={esi} />)}
          </div>
        </section>
      )}
      {last && <LastRunReview run={last} snap={snap} />}
      <section className="section">
        <h2>Сегодня</h2>
        <div className="kpis">
          <Kpi label="Забегов" value={String(t.runs)} sub={`${t.completed} ${plural(t.completed, 'пройден', 'пройдено', 'пройдено')}`} />
          <Kpi label="Среднее" value={fmtShort(t.avg_s)} />
          <Kpi label="В абиссе всего" value={fmtDur(t.total_s)} sub={t.best_s != null ? `лучший ${fmtShort(t.best_s)}` : undefined} />
          <div className={`kpi isk-today${t.isk_net != null ? (t.isk_net >= 0 ? ' pos' : ' neg') : ''}`}>
            <span className="kpi-label">Итог ISK{t.isk_per_hour != null ? ` · ${fmtIsk(t.isk_per_hour)}/час` : ''}</span>
            {t.isk_net != null ? (
              <span className="kpi-value num">
                <Popover label={fmtIskSigned(t.isk_net)} align="right"><TodayBreakdown t={t} sync={snap.esi_sync} now={snap.now} /></Popover>
              </span>
            ) : <span className="kpi-value num">—</span>}
            <span className="kpi-sub">{t.isk_net != null ? dayCaption(t) ?? 'по учёту лута ESI' : 'подключите ESI в настройках'}</span>
          </div>
        </div>
      </section>
    </div>
  );
}

export function Kpi({ label, value, sub, sub2, accent, tone, title }: { label: string; value: string; sub?: string; sub2?: string; accent?: boolean; tone?: 'pos' | 'neg'; title?: string }) {
  return (
    <div className={`kpi${accent ? ' accent' : ''}${tone ? ` ${tone}` : ''}`} title={title}>
      <span className="kpi-label">{label}</span>
      <span className="kpi-value num">{value}</span>
      {sub && <span className="kpi-sub">{sub}</span>}
      {sub2 && <span className="kpi-sub faint">{sub2}</span>}
    </div>
  );
}

/** Персонаж в абиссе — коротко; всё нужное в забеге — в оверлее. */
function InAbyssRow({ c }: { c: CharLive }) {
  const run = c.run!;
  return (
    <div className={`card inabyss v-${run.verdict}`} data-testid="in-abyss">
      <i className="pulse-dot" />
      <b>{c.name}</b>
      <span>в абиссе, комната <b className="num">{run.room}/{run.rooms_total}</b>{run.spawn ? <> · {run.spawn}</> : null}</span>
      <span className="muted num">{fmtDur(run.left_s)} до закрытия</span>
      <span className="spacer" />
      <span className="muted">см. оверлей</span>
    </div>
  );
}

type Mark = 'ok' | 'bad' | 'warn' | 'info';
function Check({ mark, children, testid }: { mark: Mark; children: ReactNode; testid?: string }) {
  const icon = mark === 'ok' ? '✓' : mark === 'bad' ? '✗' : mark === 'warn' ? '⚠' : '·';
  return (
    <li className={`chk ${mark}`} data-testid={testid}>
      <i className="chk-i">{icon}</i>
      <div className="chk-body">{children}</div>
    </li>
  );
}

function esiOf(esi: EsiCharacter[] | null, id: number): 'ok' | 'expired' | 'none' | null {
  if (!esi) return null;
  const e = esi.find((x) => x.char_id === id);
  if (!e) return 'none';
  return e.error ? 'expired' : 'ok';
}

const srcText = (src: 'copy' | 'esi' | null | undefined, at?: string | null) =>
  src === 'copy' ? 'по копии трюма' : src === 'esi' ? `по данным API на ${fmtTime(at)}` : '';

/** «Готов к заходу?»: трюм скопирован, филамент, EVE API, фит, хватит ли зарядов. */
function ReadyCard({ c, esi }: { c: CharLive; esi: EsiCharacter[] | null }) {
  const r: Readiness | null | undefined = c.ready;
  const [fitOpen, setFitOpen] = useState(false);
  const api = esiOf(esi, c.char_id);
  const lr = c.last_run;
  const shorts = r?.supplies.filter((s) => s.status === 'short') ?? [];
  return (
    <section className="card ready" data-testid="ready">
      <header>
        <IconAnchor size={15} />
        <h3>{c.name}</h3>
        <span className="muted">{c.system ?? '—'}</span>
      </header>
      <ul className="checklist">
        {/* трюм */}
        {r?.cargo_ok
          ? <Check mark="ok" testid="chk-cargo">Трюм скопирован <span className="muted">в {fmtTime(r.cargo_copy_at)}</span></Check>
          : <Check mark="bad" testid="chk-cargo">
              {r?.cargo_copy_at && lr ? 'После последнего забега копии трюма не было' : 'Трюм ещё не копировали'}
              <span className="sub">в трюме: выделить всё → <kbd>Ctrl+C</kbd> — посчитаю лут и расход зарядов</span>
            </Check>}
        {/* филамент */}
        {r?.filament
          ? <Check mark={r.filament_qty === 0 ? 'bad' : 'ok'} testid="chk-filament">
              Филамент: <b>{r.filament}</b>
              {r.filament_qty != null && <span className="sub">{r.filament_qty === 0 ? 'таких нет' : `${fmtNum(r.filament_qty)} шт.`} {srcText(r.filament_src, r.filament_at)}{r.filament_src === 'esi' ? ' (трюм и склад)' : ''}</span>}
            </Check>
          : <Check mark="bad" testid="chk-filament">Филамент не выбран <span className="sub">кнопка «T5 Эл» в оверлее — тир для прогноза и учёта</span></Check>}
        {/* EVE API */}
        {api === 'ok' && <Check mark="ok" testid="chk-esi">EVE API подключён</Check>}
        {(api === 'none' || api === 'expired') && (
          <Check mark="bad" testid="chk-esi">{api === 'expired' ? 'Вход в EVE API устарел' : 'EVE API не подключён'} <span className="sub">без него не видно фит, корабль и склад — «Настройки → ESI»</span></Check>
        )}
        {/* фит */}
        {r?.ship_name ? (
          <Check mark="info" testid="chk-fit">
            <button className="link-btn inline" onClick={() => setFitOpen(!fitOpen)} title="Фит последнего забега">
              {r.ship_name}{r.fit_hash ? ` · фит ${fitShort(r.fit_hash)}` : ' · фит ?'} {fitOpen ? '▾' : '▸'}
            </button>
          </Check>
        ) : <Check mark="info" testid="chk-fit"><span className="muted">Корабль и фит появятся после забега с EVE API</span></Check>}
        {/* заряды */}
        {r && r.ship_name && <SupplyCheckLine r={r} shorts={shorts} />}
      </ul>
      {fitOpen && r?.ship_name && <FitPanel hash={r.fit_hash} charId={r.fit_hash ? undefined : c.char_id} stale={!r.fit_hash} title="Фит последнего забега" />}
    </section>
  );
}

function SupplyCheckLine({ r, shorts }: { r: Readiness; shorts: Readiness['supplies'] }) {
  const [open, setOpen] = useState(false);
  const known = r.supplies.filter((s) => s.status !== 'few');
  if (r.supply_runs < MIN_SUPPLY_RUNS) {
    return (
      <Check mark="info" testid="chk-supply">
        Заряды: мало данных <span className="num">({r.supply_runs}/{MIN_SUPPLY_RUNS})</span>
        <span className="sub">нужно {MIN_SUPPLY_RUNS} забега с копией трюма до и после{r.tier != null ? ` на этом корабле в T${r.tier}` : ''}</span>
      </Check>
    );
  }
  const head = shorts.length
    ? shorts.map((s) => <div key={s.type_id} className="supply-warn" title={supplyTitle(s)} data-testid="supply-warn">{supplyText(s)}</div>)
    : known.some((s) => s.status === 'unknown')
      ? <>Заряды: не знаю, сколько в трюме <span className="sub">скопируй трюм или дождись синхронизации API</span></>
      : <>Заряды и расходники: хватает <span className="sub">по {r.supply_runs} {plural(r.supply_runs, 'забегу', 'забегам', 'забегам')}{r.tier != null ? ` T${r.tier}` : ''} · {srcText(r.supply_src, r.supply_at)}</span></>;
  return (
    <Check mark={shorts.length ? 'warn' : known.some((s) => s.status === 'unknown') ? 'info' : 'ok'} testid="chk-supply">
      {head}
      {shorts.length > 0 && <span className="sub">{srcText(r.supply_src, r.supply_at)}</span>}
      <button className="link-btn" onClick={() => setOpen(!open)}>{open ? 'скрыть' : `все расходники (${r.supplies.length})`}</button>
      {open && (
        <div className="supply-table">
          <div className="st-head"><span>Расходник</span><span className="r">в трюме</span><span className="r">нужно</span><span className="r">сред. / макс</span></div>
          {r.supplies.map((s) => (
            <div key={s.type_id} className={`st-row s-${s.status}`} title={supplyTitle(s)}>
              <span className="t">{s.name} <span className="muted">· {KIND_RU[s.kind]}</span></span>
              <span className="r num">{s.have != null ? fmtNum(s.have) : '?'}{s.loaded ? <span className="muted"> +{fmtNum(s.loaded)}</span> : null}</span>
              <span className="r num">{fmtNum(s.need)}</span>
              <span className="r num muted">{fmtAvg(s.avg)} / {fmtNum(s.max)}</span>
            </div>
          ))}
        </div>
      )}
    </Check>
  );
}

/** Разбор последнего забега: итог, время по комнатам, кто скрамил/нейтил, расход, фит. */
function LastRunReview({ run, snap }: { run: RunSummary; snap: Snapshot }) {
  const [fitOpen, setFitOpen] = useState(false);
  const maxRoom = Math.max(...run.rooms.map((r) => r.duration_s), 1);
  return (
    <section className="section">
      <h2>Последний забег</h2>
      <div className="card review" data-testid="last-run">
        <header className="review-head">
          <b>{run.char_name}</b>
          <span className="muted">{fmtTime(run.started_at)} · {fmtAgo(run.ended_at ?? run.started_at, snap.now)}</span>
          <b className="num review-dur">{fmtShort(run.duration_s)}</b>
          <StatusChip status={run.status} />
          <TierChip tier={run.tier} source={run.tier_source} weather={run.weather} filament={run.filament} short />
          <WeatherChip weather={run.weather} level={run.weather_level} />
          <span className="spacer" />
          {shipFitLabel(run) && (
            <button className="link-btn" onClick={() => setFitOpen(!fitOpen)} title="Фит забега">{shipFitLabel(run)} {fitOpen ? '▾' : '▸'}</button>
          )}
        </header>
        <RunLootLine l={run.loot} sync={snap.esi_sync} now={snap.now} />
        <div className="review-rooms">
          {run.rooms.map((room) => {
            const lines = threatLines(room.threats).filter((l) => !l.kinds.includes('dps') || l.log.length);
            return (
              <div key={room.idx} className="rv-room" data-testid="review-room">
                <span className="rv-n">Комната {room.idx}</span>
                <div className="rv-bar"><div className={`rv-fill r${room.idx}`} style={{ width: `${(room.duration_s / maxRoom) * 100}%` }}><span>{room.spawn}</span></div></div>
                <b className="num rv-t">{fmtShort(room.duration_s)}</b>
                <div className="rv-threats">
                  {lines.length ? lines.map((l) => (
                    <span key={l.title} className={`rv-th k-${l.kinds[0]}`}>
                      {l.icon} {l.title}: {l.log.slice(0, 2).map((m) => m.name + (m.amount != null && l.kinds.includes('neut') ? ` ${fmtNum(m.amount)} ГДж` : m.amount != null && l.kinds.includes('scram') && m.amount > 1 ? ` ×${m.amount}` : m.amount != null && l.kinds.includes('dps') ? ` ${fmtNum(m.amount)}` : '')).join(', ')}
                    </span>
                  )) : <span className="muted">никто не скрамил и не нейтил</span>}
                </div>
              </div>
            );
          })}
        </div>
        {(run.consumables?.length ?? 0) > 0 && (
          <div className="review-use" data-testid="review-use">
            <span className="lbl">Расход за забег</span>
            {run.consumables!.map((x) => <span key={x.type_id} className="use-chip">{x.name} <b className="num">{fmtNum(x.qty)}</b></span>)}
          </div>
        )}
        {fitOpen && <FitPanel hash={run.fit_hash} charId={run.fit_hash ? undefined : run.char_id} stale={run.fit_stale} title="Фит забега" />}
      </div>
    </section>
  );
}
