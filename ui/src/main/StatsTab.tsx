import { useEffect, useMemo, useState } from 'react';
import type { ProfitItem, ProfitMode, ProfitReport, RunSummary, Snapshot, Stats, UseStat } from '../types';
import { fmtAvg, KIND_RU, MIN_SUPPLY_RUNS } from '../supplies';
import { getProfit, getRuns, getSnapshot, getStats } from '../api';
import { dayCaption, Popover, TodayBreakdown } from '../loot';
import { fmtDayShort, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime, localDay, plural } from '../format';
import { TierChip, WEATHER_RU } from '../common';
import { PageHead, Segmented } from './MainWindow';
import { Kpi } from './NowTab';
import { FitPanel, fitShort } from './FitView';
import { THREAT_LABEL } from '../threats';
import { DayColumns, DayLine, IskColumns, RoomBars, ShipRows, SpawnBars, WeatherRows } from './charts';

export default function StatsTab({ onSettings }: { onSettings?: () => void }) {
  const [stats, setStats] = useState<Stats | null>(null);
  const [profit, setProfit] = useState<ProfitReport | null>(null);
  const [days, setDays] = useState<number>(0);
  const [who, setWho] = useState<number>(0);
  const [runs, setRuns] = useState<RunSummary[]>([]);
  const [tier, setTier] = useState<number>(-1); // -1 — все тиры
  const [mode, setMode] = useState<ProfitMode>('earned');

  const [snap, setSnap] = useState<Snapshot | null>(null);
  useEffect(() => { getRuns(500, 0).then(setRuns).catch(() => {}); getSnapshot().then(setSnap).catch(() => {}); }, []);
  useEffect(() => {
    getStats(who || undefined, days || undefined, tier >= 0 ? tier : undefined).then(setStats).catch(() => setStats(null));
  }, [who, days, tier]);
  useEffect(() => {
    getProfit(days || undefined, who || undefined, mode, tier >= 0 ? tier : undefined).then(setProfit).catch(() => setProfit(null));
  }, [who, days, tier, mode]);

  // только тиры, которые встречаются в истории
  const tiers = useMemo(() => [...new Set(runs.map((r) => r.tier).filter((t): t is number => t != null))].sort((a, b) => a - b), [runs]);

  const chars = useMemo(() => {
    const m = new Map<number, string>();
    runs.forEach((r) => m.set(r.char_id, r.char_name));
    return [...m.entries()];
  }, [runs]);

  return (
    <div className="page">
      <PageHead
        title="Статистика"
        sub="Время считается по пройденным забегам"
        right={
          <div className="filters">
            {chars.length > 1 && <Segmented value={who} onChange={setWho} options={[{ v: 0, label: 'Все' }, ...chars.map(([id, n]) => ({ v: id, label: n }))]} />}
            {tiers.length > 0 && <Segmented value={tier} onChange={setTier} options={[{ v: -1, label: 'Все T' }, ...tiers.map((t) => ({ v: t, label: `T${t}` }))]} />}
            <Segmented value={days} onChange={setDays} options={[{ v: 7, label: '7 дней' }, { v: 30, label: '30 дней' }, { v: 0, label: 'Всё' }]} />
          </div>
        }
      />
      {!stats ? <div className="loading">Загрузка…</div> : stats.total_runs === 0 ? (
        <div className="empty card">За выбранный период забегов нет.</div>
      ) : (
        <>
          <div className="kpis">
            <Kpi label="Всего забегов" value={String(stats.total_runs)} />
            <Kpi label="Среднее" value={fmtShort(stats.avg_s)} />
            <Kpi label="Медиана" value={fmtShort(stats.median_s)} />
            <Kpi label="Лучший" value={fmtShort(stats.best_s)} accent />
          </div>
          {profit && <ProfitBlock p={profit} mode={mode} onMode={setMode} tier={tier >= 0 ? tier : null} onSettings={onSettings} today={snap} />}
          {stats.by_tier.length > 0 && (
            <section className="card panel">
              <h2>По тирам <span className="muted">· филамент вручную, по ESI или по Овермайнду</span></h2>
              <TierTable rows={stats.by_tier} />
            </section>
          )}
          {(stats.by_fit?.length ?? 0) > 0 && (
            <section className="card panel">
              <h2>По фитам <span className="muted">· фит корабля на входе в абисс (ассеты ESI)</span></h2>
              <FitTable rows={stats.by_fit!} />
            </section>
          )}
          {(stats.by_mob?.length ?? 0) > 0 && (
            <section className="card panel">
              <h2>По мобам <span className="muted">· за комнату, где встречался; сверху — кто больнее бьёт и сильнее нейтит</span></h2>
              <MobTable rows={stats.by_mob!} />
            </section>
          )}
          {(stats.by_consumable?.length ?? 0) > 0 && (
            <section className="card panel" data-testid="use-stats">
              <h2>Расход за забег <span className="muted">· заряды и расходники по копиям трюма до и после; в профит не входит</span></h2>
              <UseTable rows={stats.by_consumable!} />
            </section>
          )}
          <div className="grid-2">
            <section className="card panel">
              <h2>Среднее по комнатам</h2>
              <RoomBars values={stats.room_avg_s} />
            </section>
            <section className="card panel">
              <h2>Погода</h2>
              <WeatherRows rows={stats.by_weather} />
            </section>
          </div>
          <section className="card panel">
            <h2>Спавны <span className="muted">· время комнаты</span></h2>
            <SpawnBars rows={stats.by_spawn} />
          </section>
          {stats.by_ship.some((r) => r.ship !== 'Неизвестно') && (
            <section className="card panel">
              <h2>Корабли <span className="muted">· по данным ESI на входе в абисс</span></h2>
              <ShipRows rows={stats.by_ship} />
            </section>
          )}
          <div className="grid-2">
            <section className="card panel">
              <h2>Забегов в день</h2>
              <DayColumns rows={stats.by_day} />
            </section>
            <section className="card panel">
              <h2>Среднее время по дням</h2>
              <DayLine rows={stats.by_day} overall={stats.avg_s} />
            </section>
          </div>
        </>
      )}
    </div>
  );
}

const SRC_TAG: Record<string, string> = { history: 'продажи', stock: 'склад', exact: 'точно', clipboard: 'трюм' };
const SRC_TIP: Record<string, string> = {
  history: 'продано до подключения ESI (история кошелька)',
  stock: 'лежало на складе в момент подключения (по Jita)',
  exact: 'точный учёт по снимкам ассетов (по Jita или цене продажи)',
  clipboard: 'по копиям трюма (Ctrl+C) — ESI ещё не подтвердил; подтвердит — второй раз не посчитается',
};

/** Метка состава строки: «продажи», «склад», «точно» или их сочетание. */
function SrcTag({ i }: { i: ProfitItem }) {
  const parts = i.parts?.length ? i.parts : [{ source: i.source === 'mixed' ? 'exact' : i.source, qty: i.qty, isk: i.isk }];
  const label = parts.map((p) => SRC_TAG[p.source] ?? p.source).join(' + ');
  const tip = parts.map((p) => `${SRC_TAG[p.source] ?? p.source}: ${p.qty.toLocaleString('ru-RU')} шт · ${fmtIsk(p.isk)} — ${SRC_TIP[p.source] ?? ''}`).join('\n');
  return <span className={`src-tag${parts.length === 1 && parts[0].source === 'exact' ? ' exact' : ''}`} title={tip}>{label}</span>;
}

function ProfitBlock({ p, mode, onMode, tier, onSettings, today }: { p: ProfitReport; mode: ProfitMode; onMode: (m: ProfitMode) => void; tier: number | null; onSettings?: () => void; today?: Snapshot | null }) {
  if (!p.has_data) {
    return (
      <div className="card esi-empty">
        <span>Подключите EVE API — появятся профит по дням, ISK в час и список того, что выпало.</span>
        {onSettings && <button className="btn" onClick={onSettings}>Настройки</button>}
      </div>
    );
  }
  const earned = mode === 'earned';
  const bd = p.breakdown ?? { sold: 0, stock: 0, dropped: 0, burned: p.isk_out };
  const loot = p.items.filter((i) => i.kind === 'loot');
  const top = loot.slice(0, 8);
  const rest = loot.slice(8);
  const restIsk = rest.reduce((a, i) => a + (i.isk ?? 0), 0);
  const fils = p.filaments ?? [];
  const burnQty = fils.length ? fils.reduce((a, f) => a + f.burned_qty, 0) : p.items.filter((i) => i.kind === 'burn').reduce((a, i) => a + i.qty, 0);
  const spareQty = fils.reduce((a, f) => a + f.spare_qty, 0);
  const spareIsk = fils.reduce((a, f) => a + f.spare_isk, 0);
  const hasHist = p.history.isk_in !== 0 || p.history.isk_out !== 0;
  const stock = p.stock;
  const baseDay = p.baseline_at ? fmtDayShort(localDay(p.baseline_at)) : null;
  const split = [
    bd.sold ? `продано ${fmtIsk(bd.sold)}` : '',
    bd.stock ? `на складе ${fmtIsk(bd.stock)}` : '',
    bd.dropped ? `выпало ${fmtIsk(bd.dropped)}` : '',
    `филаменты −${fmtIsk(bd.burned)}`,
    bd.shared ? `доли группы ${fmtIskSigned(bd.shared)}` : '',
  ].filter(Boolean).join(' · ');
  const hint = earned
    ? 'Сколько заработано в каждый день игры: до подключения ESI — оценка (продажи + склад − филаменты) по времени в абиссе, после — точный учёт.'
    : 'Реальные ISK по датам сделок: продажи лута − покупки филаментов (до подключения), после — точный учёт. Склад не учитывается.';
  return (
    <>
      <div className="profit-bar">
        <div className="hint">{hint}{tier != null && <> <b>T{tier}: оценка по доле времени</b> забегов этого тира в каждом дне; предметы и филаменты — за все тиры.</>}</div>
        {today?.today.isk_net != null && (
          <span className="today-chip" title={dayCaption(today.today) ?? undefined}>
            Сегодня <Popover align="right" label={<b className={`num ${today.today.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(today.today.isk_net)}</b>}>
              <TodayBreakdown t={today.today} sync={today.esi_sync} now={today.now} />
            </Popover>
          </span>
        )}
        <Segmented value={mode} onChange={onMode} options={[{ v: 'earned' as ProfitMode, label: 'Заработано' }, { v: 'cash' as ProfitMode, label: 'Деньги' }]} />
      </div>
      <div className={`kpis isk${stock ? ' five' : ''}`}>
        <Kpi label={tier != null ? `Профит · T${tier}` : 'Профит'} value={fmtIskSigned(p.isk_net)} sub={split} tone={p.isk_net >= 0 ? 'pos' : 'neg'}
          title={earned ? 'Заработано за период: продано + лут на складе в момент подключения + выпало после − сожжённые филаменты' : 'Денежный поток: продажи и выпавшее − филаменты по датам сделок'} />
        <Kpi label="ISK в час" value={fmtIsk(p.isk_per_hour)} sub={earned ? 'заработано / время в абиссе' : 'деньги / время в абиссе'} />
        <Kpi label="Лут" value={fmtIsk(p.isk_in)} sub={earned ? (bd.stock ? 'продано + на складе при подключении' : 'продано + выпало по Jita') : 'продано + выпало по Jita'}
          title={earned ? 'Продано до подключения (по цене сделок) + лут на складе в момент подключения (по Jita) + выпало после подключения' : undefined} />
        <Kpi label="Филаменты" value={bd.burned ? '−' + fmtIsk(bd.burned) : '0'} sub={tier != null ? `доля T${tier} по времени забегов` : `${burnQty} ${plural(burnQty, 'сожжён', 'сожжено', 'сожжено')}${!earned && hasHist ? ' · до подключения — по датам покупки' : ''}`}
          sub2={tier == null && spareQty > 0 ? `куплено впрок: ${spareQty} шт на ${fmtIsk(spareIsk)}` : undefined} />
        {stock && (
          <Kpi label="Лут на складе" value={fmtIsk(stock.isk)} sub={`по Jita на ${fmtTime(stock.at)}${earned ? '' : ' · не доход'}`}
            title={earned ? 'Склад сейчас. В «Заработано» входит склад в момент подключения; выпавшее после — в точном учёте' : undefined} />
        )}
      </div>
      <div className="grid-2">
        <section className="card panel">
          <h2>{earned ? 'Заработано по дням' : 'Деньги по дням'} <span className="muted">· ISK{tier != null ? ` · T${tier}` : ''}</span></h2>
          {p.days.length ? <IskColumns rows={p.days} height={290} estimate={earned} /> : <div className="empty">Пока нет данных — первый снимок ассетов только запомнил состояние.</div>}
          {p.days.length > 0 && (
            <div className="isk-legend">
              <span><i className="sw" />точный учёт <b>{fmtIskSigned(p.exact.isk_net)}</b></span>
              {hasHist && (earned
                ? <span className="wrap"><i className="sw hist" /><span>оценка: продажи + склад − филаменты, распределено по времени в абиссе (до подключения{baseDay ? ` ${baseDay}` : ''})&nbsp;<b>{fmtIskSigned(p.history.isk_net)}</b></span></span>
                : <span><i className="sw hist" />по истории продаж (до подключения{baseDay ? ` ${baseDay}` : ''})&nbsp;<b>{fmtIskSigned(p.history.isk_net)}</b></span>)}
            </div>
          )}
        </section>
        <section className="card panel">
          <h2>Что выпало <span className="muted">· по стоимости{tier != null ? ' · все тиры' : ''}</span></h2>
          <div className="loot-table">
            <div className="loot-head"><span>Предмет</span><span className="r">Кол-во</span><span className="r">ISK</span></div>
            {top.map((i) => (
              <div className="loot-row" key={`l${i.type_id}`}>
                <span className="nm stacked" title={i.name}><span className="t">{i.name}</span>{(hasHist || i.source !== 'exact') && <SrcTag i={i} />}</span>
                <span className="r num">{i.qty.toLocaleString('ru-RU')}</span>
                <span className="r num isk">{fmtIsk(i.isk)}</span>
              </div>
            ))}
            {rest.length > 0 && (
              <div className="loot-row"><span className="nm muted">Ещё {rest.length} {plural(rest.length, 'предмет', 'предмета', 'предметов')}</span><span /><span className="r num isk">{fmtIsk(restIsk)}</span></div>
            )}
            {loot.length === 0 && <div className="empty">За период ничего не выпало.</div>}
            {(p.mutated > 0 || p.unpriced > 0 || hasHist) && (
              <div className="loot-note">
                {p.mutated > 0 && <>Выпало {p.mutated} {plural(p.mutated, 'мутированный модуль', 'мутированных модуля', 'мутированных модулей')} — цена не определена. </>}
                {p.unpriced > 0 && <>Без цены: {p.unpriced} шт. </>}
                {hasHist && (earned
                  ? <>«продажи» — продано до подключения ESI (по цене сделки), «склад» — лежало на складе в момент подключения (по Jita), «точно» — по снимкам ассетов.</>
                  : <>«продажи» — сделки кошелька до подключения ESI по цене продажи, «точно» — по снимкам ассетов.</>)}
              </div>
            )}
          </div>
        </section>
      </div>
      {fils.length > 0 && <FilamentPanel rows={fils} />}
      {stock && <StockPanel s={stock} baseline={p.stock_baseline} baseDay={baseDay} />}
    </>
  );
}

function FilamentPanel({ rows }: { rows: NonNullable<ProfitReport['filaments']> }) {
  const t = rows.reduce((a, r) => ({ b: a.b + r.bought_isk, s: a.s + r.burned_isk }), { b: 0, s: 0 });
  return (
    <section className="card panel">
      <h2>Филаменты <span className="muted">· куплено / сожжено за период, осталось — на складе сейчас</span></h2>
      <div className="fil-table">
        <div className="fil-head"><span>Вид</span><span className="r">Куплено</span><span className="r">На сумму</span><span className="r">Сожжено</span><span className="r">ISK</span><span className="r">Осталось</span></div>
        {rows.map((r) => (
          <div className="fil-row" key={r.type_id}>
            <span className="nm" title={r.label}>
              {r.tier != null ? <TierChip tier={r.tier} source="manual" weather={r.weather} title={r.label} /> : <span className="chip">{r.label}</span>}
              <span className="t">{r.label}</span>
            </span>
            <span className="r num">{r.bought_qty || '—'}</span>
            <span className="r num">{r.bought_isk ? fmtIsk(r.bought_isk) : '—'}</span>
            <span className="r num">{r.burned_qty || '—'}</span>
            <span className="r num isk out">{r.burned_isk ? '−' + fmtIsk(r.burned_isk) : '—'}</span>
            <span className="r num">{r.left_qty}{r.spare_qty > 0 && <span className="spare" title={`куплено впрок: ${r.spare_qty} шт на ${fmtIsk(r.spare_isk)}`}> · впрок {r.spare_qty}</span>}</span>
          </div>
        ))}
        <div className="fil-row total"><span className="nm muted">Итого</span><span /><span className="r num">{fmtIsk(t.b)}</span><span /><span className="r num isk out">−{fmtIsk(t.s)}</span><span /></div>
      </div>
      <div className="loot-note">Сожжённые до подключения ESI = куплено − осталось на складе в момент подключения (по цене покупки). Покупка сама по себе не расход: в профит идут только сожжённые.</div>
    </section>
  );
}

function StockPanel({ s, baseline, baseDay }: { s: NonNullable<ProfitReport['stock']>; baseline: number | null; baseDay: string | null }) {
  const top = s.items.slice(0, 5);
  const rest = s.items.slice(5);
  const fils = s.filaments.reduce((a, f) => a + f.qty, 0);
  return (
    <section className="card panel">
      <h2>На складе <span className="muted">· оценка по Jita на {fmtTime(s.at)}{baseline != null && baseDay ? ` · при подключении ${baseDay} — ${fmtIsk(baseline)}` : ''}</span></h2>
      <div className="stock-panel">
        <div className="loot-table">
          <div className="loot-head"><span>Лут</span><span className="r">Кол-во</span><span className="r">ISK</span></div>
          {top.map((i) => (
            <div className="loot-row" key={i.type_id}>
              <span className="nm" title={i.name}>{i.name}</span>
              <span className="r num">{i.qty.toLocaleString('ru-RU')}</span>
              <span className="r num isk">{fmtIsk(i.isk)}</span>
            </div>
          ))}
          {rest.length > 0 && <div className="loot-row"><span className="nm muted">Ещё {rest.length} {plural(rest.length, 'предмет', 'предмета', 'предметов')}</span><span /><span className="r num isk">{fmtIsk(rest.reduce((a, i) => a + (i.isk ?? 0), 0))}</span></div>}
          {s.items.length === 0 && <div className="empty">Абисс-лута на складе нет.</div>}
          {(s.mutated > 0 || s.unpriced > 0) && (
            <div className="loot-note">
              {s.mutated > 0 && <>Мутированных модулей: {s.mutated} — без цены. </>}
              {s.unpriced > 0 && <>Без цены: {s.unpriced} шт.</>}
            </div>
          )}
        </div>
        <div>
          <span className="lbl">Филаменты · {fils} шт.</span>
          <div className="stock-fils">
            {s.filaments.map((f) => (
              <span className="fil" key={f.type_id} title={f.label}>
                {f.tier != null ? <TierChip tier={f.tier} source="manual" weather={f.weather} title={f.label} /> : <span className="chip">{f.label}</span>}
                <span className="num">×{f.qty}</span>
              </span>
            ))}
            {s.filaments.length === 0 && <span className="muted">Филаментов нет.</span>}
          </div>
        </div>
      </div>
    </section>
  );
}

function TierTable({ rows }: { rows: Stats['by_tier'] }) {
  const max = Math.max(...rows.map((r) => r.runs), 1);
  const anyIsk = rows.some((r) => r.isk_per_hour != null);
  return (
    <div className="tier-table">
      <div className="tier-head"><span>Тир</span><span>Забегов</span><span className="r">Кол-во</span><span className="r">Среднее</span><span className="r">ISK в час</span></div>
      {rows.map((r) => (
        <div className="tier-row" key={`${r.tier}|${r.weather}`}>
          <span>{r.tier == null ? <span className="muted">Тир неизвестен{r.weather ? ` · ${WEATHER_RU[r.weather] ?? r.weather}` : ''}</span> : <TierChip tier={r.tier} source="manual" weather={r.weather} title={`T${r.tier} ${r.weather ?? ''}`} />}</span>
          <div className="track"><div className="fill" style={{ width: `${(r.runs / max) * 100}%` }} /></div>
          <span className="r num">{r.runs}</span>
          <span className="r num">{fmtShort(r.avg_s)}</span>
          <span className="r num">{fmtIsk(r.isk_per_hour)}</span>
        </div>
      ))}
      {anyIsk && <div className="tier-note">ISK в час по тиру — доля дневного профита (ESI) пропорционально времени забегов этого тира.</div>}
    </div>
  );
}

function FitTable({ rows }: { rows: NonNullable<Stats['by_fit']> }) {
  const [open, setOpen] = useState<string | null>(null);
  const anyIsk = rows.some((r) => r.isk_per_hour != null);
  return (
    <div className="fit-table">
      <div className="fit-thead"><span>Корабль</span><span>Фит</span><span className="r">Забегов</span><span className="r">Среднее</span><span className="r">Лучший</span><span className="r">ISK в час</span></div>
      {rows.map((r, i) => {
        const cont = i > 0 && rows[i - 1].ship === r.ship;
        return (
          <div key={r.fit_hash}>
            <div className="fit-trow">
              <span className={`ship${cont ? ' cont' : ''}`} title={r.ship}>{cont ? '〃' : r.ship}</span>
              <span className="fitc">
                <button className={`chip tier click${open === r.fit_hash ? ' sure' : ''}`} onClick={() => setOpen(open === r.fit_hash ? null : r.fit_hash)} title="Показать фит">
                  <b>{fitShort(r.fit_hash)}</b>
                </button>
                {r.diff && <span className="diff" title={r.diff}>{r.diff.split(/ (?=[+−])/).map((d, k) => <span key={k} className={d.startsWith('+') ? 'add' : d.startsWith('−') ? 'del' : ''}>{d}</span>)}</span>}
              </span>
              <span className="r num">{r.runs}</span>
              <span className="r num">{fmtShort(r.avg_s)}</span>
              <span className="r num">{fmtShort(r.best_s)}</span>
              <span className="r num">{fmtIsk(r.isk_per_hour)}</span>
            </div>
            {open === r.fit_hash && <div className="fit-open"><FitPanel hash={r.fit_hash} title="Фит" /></div>}
          </div>
        );
      })}
      <div className="fit-note">Фиты одного корабля сравниваются с самым частым: «+» — добавлено, «−» — убрано.{anyIsk ? ' ISK в час — доля дневного профита (ESI) пропорционально времени забегов с этим фитом.' : ''}</div>
    </div>
  );
}

/** «Расход за забег»: по кораблю и тиру — тип, среднее, максимум, p90. */
function UseTable({ rows }: { rows: UseStat[] }) {
  const groups = new Map<string, UseStat[]>();
  rows.forEach((r) => { const k = `${r.ship}|${r.tier}`; groups.set(k, [...(groups.get(k) ?? []), r]); });
  return (
    <div className="use-table">
      {[...groups.values()].map((g) => (
        <div key={`${g[0].ship}|${g[0].tier}`} className="use-group">
          <div className="use-gh">
            <b>{g[0].ship}</b>
            {g[0].tier != null ? <TierChip tier={g[0].tier} source="manual" short /> : <span className="muted">тир ?</span>}
            <span className="muted">{g[0].runs} {plural(g[0].runs, 'забег', 'забега', 'забегов')} с копиями трюма{g[0].runs < MIN_SUPPLY_RUNS ? ' · мало данных для предупреждений' : ''}</span>
          </div>
          <div className="use-row use-head"><span>Расходник</span><span className="r">Среднее</span><span className="r">Максимум</span><span className="r" title="9 забегов из 10 тратили не больше">p90</span></div>
          {[...g].sort((a, b) => b.avg - a.avg).map((r) => (
            <div key={r.type_id} className="use-row">
              <span className="t">{r.name} <span className="muted">· {KIND_RU[r.kind]}</span></span>
              <span className="r num">{fmtAvg(r.avg)}</span>
              <span className="r num">{fmtNum(r.max)}</span>
              <span className="r num muted">{fmtNum(r.p90)}</span>
            </div>
          ))}
        </div>
      ))}
      <div className="tier-note">Расход — убыль в трюме между копиями до входа и после выхода (заряженное в оружие копия не видит: смена заряда не считается расходом). Предупреждение «может не хватить» — от {MIN_SUPPLY_RUNS} забегов: по максимуму, с 5 забегов — p90 × 1,1.</div>
    </div>
  );
}

/** «По мобам»: комнат, нейт и урон за комнату, как часто скрамит, способности по справочнику. */
function MobTable({ rows }: { rows: NonNullable<Stats['by_mob']> }) {
  const [all, setAll] = useState(false);
  const shown = all ? rows : rows.slice(0, 15);
  const max = Math.max(...rows.map((r) => r.danger), 1);
  const k = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1).replace('.', ',')}к` : String(Math.round(n)));
  return (
    <div className="mob-table">
      <div className="mob-head">
        <span>Моб</span><span className="r">Комнат</span><span className="r" title="Средний урон по нам за комнату">Урон по нам</span>
        <span className="r" title="Средний нейт за комнату, ГДж">Нейт, ГДж</span><span className="r" title="Доля комнат, где скрамил нас">Скрам</span>
        <span className="r" title="Наш средний урон по нему за комнату">Наш урон</span><span>Способности <span className="muted">(ⓘ справочник)</span></span>
      </div>
      {shown.map((r) => {
        const nolog = r.rooms_logged === 0;
        return (
          <div className="mob-row" key={r.name}>
            <span className="mob-name" title={`${r.name} · ${r.family}`}>
              <span className="mob-bar" style={{ width: `${(r.danger / max) * 100}%` }} />{r.name}
            </span>
            <span className="r num">{r.rooms}</span>
            <span className="r num">{nolog ? '—' : k(r.dmg_in_avg)}</span>
            <span className="r num">{nolog || !r.neut_avg ? '—' : k(r.neut_avg)}</span>
            <span className="r num">{nolog || !r.scram_share ? '—' : `${Math.round(r.scram_share * 100)}%`}</span>
            <span className="r num">{nolog ? '—' : k(r.dmg_out_avg)}</span>
            <span className="mob-abil">
              {r.abilities.length ? r.abilities.map((a) => <span key={a} className="th-tag ref" title="по справочнику">ⓘ {THREAT_LABEL[a]}</span>) : <span className="muted">—</span>}
            </span>
          </div>
        );
      })}
      {rows.length > 15 && <button className="btn ghost sm mob-more" onClick={() => setAll(!all)}>{all ? 'Свернуть' : `Ещё ${rows.length - 15}`}</button>}
      <div className="tier-note">Нейт, урон и скрам — по журналу боя (у забегов до этой версии их нет — «—»). Сетки, пейнтеры, дампы и ремонт своих в журнал не пишутся — это справочник (EVE University, Signal Cartel wiki).</div>
    </div>
  );
}
