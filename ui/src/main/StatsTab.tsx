import { useEffect, useMemo, useState } from 'react';
import type { ProfitItem, ProfitMode, ProfitReport, RunSummary, Settings, Snapshot, Stats, UseStat } from '../types';
import { fmtAvg, kindLabel, MIN_SUPPLY_RUNS } from '../supplies';
import { getProfit, getRuns, getSettings, getSnapshot, getStats } from '../api';
import { AccountingControls } from './Accounting';
import { dayCaption, Popover, TodayBreakdown } from '../loot';
import { fmtDayShort, fmtDec, fmtIsk, fmtIskSigned, fmtNum, fmtQtyNum, fmtShort, fmtTime, localDay } from '../format';
import { rich, t } from '../i18n';
import { fitDiff, shipName } from '../rust';
import { TierChip, weatherName } from '../common';
import { PageHead, Segmented } from './MainWindow';
import { Kpi } from './NowTab';
import { FitPanel, fitShort } from './FitView';
import { threatLabel } from '../threats';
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
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => { getRuns(500, 0).then(setRuns).catch(() => {}); getSnapshot().then(setSnap).catch(() => {}); getSettings().then(setSettings).catch(() => {}); }, []);
  // начало учёта и оценка по истории меняют все отчёты
  const acct = `${settings?.stats_from ?? ''}|${settings?.include_estimate ? 1 : 0}`;
  const est = !!settings?.include_estimate;
  useEffect(() => {
    getStats(who || undefined, days || undefined, tier >= 0 ? tier : undefined).then(setStats).catch(() => setStats(null));
  }, [who, days, tier, acct]);
  useEffect(() => {
    getProfit(days || undefined, who || undefined, est ? mode : 'earned', tier >= 0 ? tier : undefined).then(setProfit).catch(() => setProfit(null));
  }, [who, days, tier, mode, acct]);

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
        title={t('nav.stats')}
        sub={t('stats.sub')}
        right={
          <div className="filters">
            {chars.length > 1 && <Segmented value={who} onChange={setWho} options={[{ v: 0, label: t('common.all') }, ...chars.map(([id, n]) => ({ v: id, label: n }))]} />}
            {tiers.length > 0 && <Segmented value={tier} onChange={setTier} options={[{ v: -1, label: t('stats.all_t') }, ...tiers.map((t) => ({ v: t, label: `T${t}` }))]} />}
            <Segmented value={days} onChange={setDays} options={[{ v: 7, label: t('stats.d7') }, { v: 30, label: t('stats.d30') }, { v: 0, label: t('stats.all_time') }]} />
          </div>
        }
      />
      <AccountingControls s={settings} onChange={setSettings} compact />
      {!stats ? <div className="loading">{t('common.loading')}</div> : stats.total_runs === 0 ? (
        <div className="empty card">{settings?.stats_from ? t('stats.empty_from', { d: fmtDayShort(settings.stats_from) }) : t('stats.empty')}</div>
      ) : (
        <>
          <div className="kpis">
            <Kpi label={t('stats.k_total')} value={String(stats.total_runs)} />
            <Kpi label={t('now.k_avg')} value={fmtShort(stats.avg_s)} />
            <Kpi label={t('stats.k_median')} value={fmtShort(stats.median_s)} />
            <Kpi label={t('stats.k_best')} value={fmtShort(stats.best_s)} accent />
          </div>
          {profit && <ProfitBlock p={profit} mode={est ? mode : 'earned'} onMode={setMode} est={est} tier={tier >= 0 ? tier : null} onSettings={onSettings} today={snap} />}
          {stats.by_tier.length > 0 && (
            <section className="card panel">
              <h2>{rich('stats.h_tiers')}</h2>
              <TierTable rows={stats.by_tier} />
            </section>
          )}
          {(stats.by_fit?.length ?? 0) > 0 && (
            <section className="card panel">
              <h2>{rich('stats.h_fits')}</h2>
              <FitTable rows={stats.by_fit!} />
            </section>
          )}
          {(stats.by_mob?.length ?? 0) > 0 && (
            <section className="card panel">
              <h2>{rich('stats.h_mobs')}</h2>
              <MobTable rows={stats.by_mob!} />
            </section>
          )}
          {(stats.by_consumable?.length ?? 0) > 0 && (
            <section className="card panel" data-testid="use-stats">
              <h2>{rich('stats.h_use')}</h2>
              <UseTable rows={stats.by_consumable!} />
            </section>
          )}
          <div className="grid-2">
            <section className="card panel">
              <h2>{t('stats.h_rooms')}</h2>
              <RoomBars values={stats.room_avg_s} />
            </section>
            <section className="card panel">
              <h2>{t('stats.h_weather')}</h2>
              <WeatherRows rows={stats.by_weather} />
            </section>
          </div>
          <section className="card panel">
            <h2>{rich('stats.h_spawns')}</h2>
            <SpawnBars rows={stats.by_spawn} />
          </section>
          {stats.by_ship.some((r) => r.ship !== 'Неизвестно') && (
            <section className="card panel">
              <h2>{rich('stats.h_ships')}</h2>
              <ShipRows rows={stats.by_ship} />
            </section>
          )}
          <div className="grid-2">
            <section className="card panel">
              <h2>{t('stats.h_per_day')}</h2>
              <DayColumns rows={stats.by_day} />
            </section>
            <section className="card panel">
              <h2>{t('stats.h_avg_day')}</h2>
              <DayLine rows={stats.by_day} overall={stats.avg_s} />
            </section>
          </div>
        </>
      )}
    </div>
  );
}

const SRCS = ['history', 'stock', 'exact', 'clipboard'];
const srcTag = (s: string) => (SRCS.includes(s) ? t(`src.${s}`) : s);
const srcTip = (s: string) => (SRCS.includes(s) ? t(`src.tip.${s}`) : '');

/** Метка состава строки: «продажи», «склад», «точно» или их сочетание. */
function SrcTag({ i }: { i: ProfitItem }) {
  const parts = i.parts?.length ? i.parts : [{ source: i.source === 'mixed' ? 'exact' : i.source, qty: i.qty, isk: i.isk }];
  const label = parts.map((p) => srcTag(p.source)).join(' + ');
  const tip = parts.map((p) => t('src.line', { src: srcTag(p.source), q: fmtQtyNum(p.qty), isk: fmtIsk(p.isk), tip: srcTip(p.source) })).join('\n');
  return <span className={`src-tag${parts.length === 1 && parts[0].source === 'exact' ? ' exact' : ''}`} title={tip}>{label}</span>;
}

function ProfitBlock({ p, mode, onMode, est, tier, onSettings, today }: { p: ProfitReport; mode: ProfitMode; onMode: (m: ProfitMode) => void; est: boolean; tier: number | null; onSettings?: () => void; today?: Snapshot | null }) {
  if (!p.has_data) {
    return (
      <div className="card esi-empty">
        <span>{t('stats.no_esi')}</span>
        {onSettings && <button className="btn" onClick={onSettings}>{t('common.settings')}</button>}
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
    bd.sold ? t('bd.sold', { v: fmtIsk(bd.sold) }) : '',
    bd.stock ? t('bd.stock', { v: fmtIsk(bd.stock) }) : '',
    bd.dropped ? t('bd.dropped', { v: fmtIsk(bd.dropped) }) : '',
    t('bd.burned', { v: fmtIsk(bd.burned) }),
    bd.supplies ? t('bd.supplies', { v: fmtIsk(bd.supplies) }) : '',
    bd.shared ? t('bd.shared', { v: fmtIskSigned(bd.shared) }) : '',
  ].filter(Boolean).join(' · ');
  const hint = !est
    ? t('stats.hint_exact')
    : earned
      ? t('stats.hint_earned')
      : t('stats.hint_cash');
  return (
    <>
      <div className="profit-bar">
        <div className="hint">{hint}{tier != null && <> {rich('stats.hint_tier', { tier })}</>}</div>
        {today?.today.isk_net != null && (
          <span className="today-chip" title={dayCaption(today.today) ?? undefined}>
            {t('tb.today')} <Popover align="right" label={<b className={`num ${today.today.isk_net >= 0 ? 'pos' : 'neg'}`}>{fmtIskSigned(today.today.isk_net)}</b>}>
              <TodayBreakdown t={today.today} sync={today.esi_sync} now={today.now} />
            </Popover>
          </span>
        )}
        {est && <Segmented value={mode} onChange={onMode} options={[{ v: 'earned' as ProfitMode, label: t('stats.earned') }, { v: 'cash' as ProfitMode, label: t('stats.cash') }]} />}
      </div>
      <div className={`kpis isk${stock ? ' five' : ''}`}>
        <div className="kpi iskh-big" data-testid="stats-iskh" title={t('stats.iskh_title')}>
          <span className="kpi-label">{t('stats.iskh')}{tier != null ? ` · T${tier}` : ''}</span>
          <span className="kpi-value num">{fmtIsk(p.isk_per_hour)}</span>
          <span className="kpi-sub">{t('stats.iskh_sub')}</span>
        </div>
        <Kpi label={tier != null ? `${t('stats.profit')} · T${tier}` : t('stats.profit')} value={fmtIskSigned(p.isk_net)} sub={split} tone={p.isk_net >= 0 ? 'pos' : 'neg'}
          title={!est ? t('stats.profit_t_exact') : earned ? t('stats.profit_t_earned') : t('stats.profit_t_cash')} />
        <Kpi label={t('loot.loot')} value={fmtIsk(p.isk_in)} sub={earned && bd.stock ? t('stats.loot_sub_stock') : t('stats.loot_sub')}
          title={earned ? t('stats.loot_title') : undefined} />
        <Kpi label={t('stats.filaments')} value={bd.burned ? '−' + fmtIsk(bd.burned) : '0'} sub={tier != null ? t('stats.fil_tier', { tier }) : t('stats.fil_burned', { n: burnQty }) + (!earned && hasHist ? t('stats.fil_hist') : '')}
          sub2={tier == null && spareQty > 0 ? t('stats.spare', { n: spareQty, v: fmtIsk(spareIsk) }) : undefined} />
        {stock && (
          <Kpi label={t('stats.stock')} value={fmtIsk(stock.isk)} sub={t('stats.stock_at', { t: fmtTime(stock.at) }) + (earned ? '' : t('stats.not_income'))}
            title={earned ? t('stats.stock_title') : undefined} />
        )}
      </div>
      <div className="grid-2">
        <section className="card panel">
          <h2>{!est ? t('stats.h_profit') : earned ? t('stats.h_earned') : t('stats.h_cash')} <span className="muted">· ISK{tier != null ? ` · T${tier}` : ''}</span></h2>
          {p.days.length ? <IskColumns rows={p.days} height={290} estimate={earned} /> : <div className="empty">{t('stats.no_days')}</div>}
          {p.days.length > 0 && (
            <div className="isk-legend">
              <span><i className="sw" />{t('stats.lg_exact')} <b>{fmtIskSigned(p.exact.isk_net)}</b></span>
              {hasHist && (earned
                ? <span className="wrap"><i className="sw hist" /><span>{t('stats.lg_est', { d: baseDay ? ` ${baseDay}` : '' })}&nbsp;<b>{fmtIskSigned(p.history.isk_net)}</b></span></span>
                : <span><i className="sw hist" />{t('stats.lg_hist', { d: baseDay ? ` ${baseDay}` : '' })}&nbsp;<b>{fmtIskSigned(p.history.isk_net)}</b></span>)}
            </div>
          )}
        </section>
        <section className="card panel">
          <h2>{t('stats.h_drops')} <span className="muted">· {t('stats.by_value')}{tier != null ? t('stats.all_tiers') : ''}</span></h2>
          <div className="loot-table">
            <div className="loot-head"><span>{t('stats.c_item')}</span><span className="r">{t('stats.c_qty')}</span><span className="r">ISK</span></div>
            {top.map((i) => (
              <div className="loot-row" key={`l${i.type_id}`}>
                <span className="nm stacked" title={i.name}><span className="t">{i.name}</span>{(hasHist || i.source !== 'exact') && <SrcTag i={i} />}</span>
                <span className="r num">{fmtQtyNum(i.qty)}</span>
                <span className="r num isk">{fmtIsk(i.isk)}</span>
              </div>
            ))}
            {rest.length > 0 && (
              <div className="loot-row"><span className="nm muted">{t('stats.more_items', { n: rest.length })}</span><span /><span className="r num isk">{fmtIsk(restIsk)}</span></div>
            )}
            {loot.length === 0 && <div className="empty">{t('stats.no_drops')}</div>}
            {(p.mutated > 0 || p.unpriced > 0 || hasHist) && (
              <div className="loot-note">
                {p.mutated > 0 && <>{t('stats.mut_dropped', { n: p.mutated })} </>}
                {p.unpriced > 0 && <>{t('stats.unpriced', { n: p.unpriced })} </>}
                {hasHist && (earned
                  ? t('stats.src_note_earned')
                  : t('stats.src_note_cash'))}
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
  const tot = rows.reduce((a, r) => ({ b: a.b + r.bought_isk, s: a.s + r.burned_isk }), { b: 0, s: 0 });
  return (
    <section className="card panel">
      <h2>{rich('stats.h_fils')}</h2>
      <div className="fil-table">
        <div className="fil-head"><span>{t('stats.f_kind')}</span><span className="r">{t('stats.f_bought')}</span><span className="r">{t('stats.f_spent')}</span><span className="r">{t('stats.f_burned')}</span><span className="r">ISK</span><span className="r">{t('stats.f_left')}</span></div>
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
            <span className="r num">{r.left_qty}{r.spare_qty > 0 && <span className="spare" title={t('stats.spare', { n: r.spare_qty, v: fmtIsk(r.spare_isk) })}> · {t('stats.spare_short', { n: r.spare_qty })}</span>}</span>
          </div>
        ))}
        <div className="fil-row total"><span className="nm muted">{t('stats.total')}</span><span /><span className="r num">{fmtIsk(tot.b)}</span><span /><span className="r num isk out">−{fmtIsk(tot.s)}</span><span /></div>
      </div>
      <div className="loot-note">{t('stats.fil_note')}</div>
    </section>
  );
}

function StockPanel({ s, baseline, baseDay }: { s: NonNullable<ProfitReport['stock']>; baseline: number | null; baseDay: string | null }) {
  const top = s.items.slice(0, 5);
  const rest = s.items.slice(5);
  const fils = s.filaments.reduce((a, f) => a + f.qty, 0);
  return (
    <section className="card panel">
      <h2>{t('stats.h_stock')} <span className="muted">· {t('stats.stock_jita', { t: fmtTime(s.at) })}{baseline != null && baseDay ? t('stats.stock_base', { d: baseDay, v: fmtIsk(baseline) }) : ''}</span></h2>
      <div className="stock-panel">
        <div className="loot-table">
          <div className="loot-head"><span>{t('loot.loot')}</span><span className="r">{t('stats.c_qty')}</span><span className="r">ISK</span></div>
          {top.map((i) => (
            <div className="loot-row" key={i.type_id}>
              <span className="nm" title={i.name}>{i.name}</span>
              <span className="r num">{fmtQtyNum(i.qty)}</span>
              <span className="r num isk">{fmtIsk(i.isk)}</span>
            </div>
          ))}
          {rest.length > 0 && <div className="loot-row"><span className="nm muted">{t('stats.more_items', { n: rest.length })}</span><span /><span className="r num isk">{fmtIsk(rest.reduce((a, i) => a + (i.isk ?? 0), 0))}</span></div>}
          {s.items.length === 0 && <div className="empty">{t('stats.stock_empty')}</div>}
          {(s.mutated > 0 || s.unpriced > 0) && (
            <div className="loot-note">
              {s.mutated > 0 && <>{t('stats.stock_mut', { n: s.mutated })} </>}
              {s.unpriced > 0 && <>{t('stats.unpriced', { n: s.unpriced })}</>}
            </div>
          )}
        </div>
        <div>
          <span className="lbl">{t('stats.filaments')} · {t('now.pcs', { v: fils })}</span>
          <div className="stock-fils">
            {s.filaments.map((f) => (
              <span className="fil" key={f.type_id} title={f.label}>
                {f.tier != null ? <TierChip tier={f.tier} source="manual" weather={f.weather} title={f.label} /> : <span className="chip">{f.label}</span>}
                <span className="num">×{f.qty}</span>
              </span>
            ))}
            {s.filaments.length === 0 && <span className="muted">{t('stats.no_fils')}</span>}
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
      <div className="tier-head"><span>{t('stats.c_tier')}</span><span>{t('now.k_runs')}</span><span className="r">{t('stats.c_qty')}</span><span className="r">{t('now.k_avg')}</span><span className="r">{t('stats.iskh')}</span></div>
      {rows.map((r) => (
        <div className="tier-row" key={`${r.tier}|${r.weather}`}>
          <span>{r.tier == null ? <span className="muted">{t('tier.unknown')}{r.weather ? ` · ${weatherName(r.weather)}` : ''}</span> : <TierChip tier={r.tier} source="manual" weather={r.weather} title={`T${r.tier} ${r.weather ?? ''}`} />}</span>
          <div className="track"><div className="fill" style={{ width: `${(r.runs / max) * 100}%` }} /></div>
          <span className="r num">{r.runs}</span>
          <span className="r num">{fmtShort(r.avg_s)}</span>
          <span className="r num">{fmtIsk(r.isk_per_hour)}</span>
        </div>
      ))}
      {anyIsk && <div className="tier-note">{t('stats.tier_note')}</div>}
    </div>
  );
}

function FitTable({ rows }: { rows: NonNullable<Stats['by_fit']> }) {
  const [open, setOpen] = useState<string | null>(null);
  const anyIsk = rows.some((r) => r.isk_per_hour != null);
  return (
    <div className="fit-table">
      <div className="fit-thead"><span>{t('stats.c_ship')}</span><span>{t('fit.fit')}</span><span className="r">{t('now.k_runs')}</span><span className="r">{t('now.k_avg')}</span><span className="r">{t('stats.k_best')}</span><span className="r">{t('stats.iskh')}</span></div>
      {rows.map((r, i) => {
        const cont = i > 0 && rows[i - 1].ship === r.ship;
        return (
          <div key={r.fit_hash}>
            <div className="fit-trow">
              <span className={`ship${cont ? ' cont' : ''}`} title={shipName(r.ship)}>{cont ? '〃' : shipName(r.ship)}</span>
              <span className="fitc">
                <button className={`chip tier click${open === r.fit_hash ? ' sure' : ''}`} onClick={() => setOpen(open === r.fit_hash ? null : r.fit_hash)} title={t('stats.show_fit')}>
                  <b>{fitShort(r.fit_hash)}</b>
                </button>
                {r.diff && <span className="diff" title={fitDiff(r.diff)}>{fitDiff(r.diff).split(/ (?=[+−])/).map((d, k) => <span key={k} className={d.startsWith('+') ? 'add' : d.startsWith('−') ? 'del' : ''}>{d}</span>)}</span>}
              </span>
              <span className="r num">{r.runs}</span>
              <span className="r num">{fmtShort(r.avg_s)}</span>
              <span className="r num">{fmtShort(r.best_s)}</span>
              <span className="r num">{fmtIsk(r.isk_per_hour)}</span>
            </div>
            {open === r.fit_hash && <div className="fit-open"><FitPanel hash={r.fit_hash} title={t('fit.fit')} /></div>}
          </div>
        );
      })}
      <div className="fit-note">{t('stats.fit_note')}{anyIsk ? t('stats.fit_note_isk') : ''}</div>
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
            <b>{shipName(g[0].ship)}</b>
            {g[0].tier != null ? <TierChip tier={g[0].tier} source="manual" short /> : <span className="muted">{t('stats.tier_q')}</span>}
            <span className="muted">{t('stats.use_runs', { n: g[0].runs })}{g[0].runs < MIN_SUPPLY_RUNS ? t('stats.use_few') : ''}</span>
          </div>
          <div className="use-row use-head"><span>{t('now.st_item')}</span><span className="r">{t('now.k_avg')}</span><span className="r">{t('stats.c_max')}</span><span className="r" title={t('stats.p90_title')}>p90</span></div>
          {[...g].sort((a, b) => b.avg - a.avg).map((r) => (
            <div key={r.type_id} className="use-row">
              <span className="t">{r.name} <span className="muted">· {kindLabel(r.kind)}</span></span>
              <span className="r num">{fmtAvg(r.avg)}</span>
              <span className="r num">{fmtNum(r.max)}</span>
              <span className="r num muted">{fmtNum(r.p90)}</span>
            </div>
          ))}
        </div>
      ))}
      <div className="tier-note">{t('stats.use_note', { n: MIN_SUPPLY_RUNS })}</div>
    </div>
  );
}

/** «По мобам»: комнат, нейт и урон за комнату, как часто скрамит, способности по справочнику. */
function MobTable({ rows }: { rows: NonNullable<Stats['by_mob']> }) {
  const [all, setAll] = useState(false);
  const shown = all ? rows : rows.slice(0, 15);
  const max = Math.max(...rows.map((r) => r.danger), 1);
  const k = (n: number) => (n >= 1000 ? t('num.k', { v: fmtDec(n / 1000, 1) }) : String(Math.round(n)));
  return (
    <div className="mob-table">
      <div className="mob-head">
        <span>{t('th.mob')}</span><span className="r">{t('stats.m_rooms')}</span><span className="r" title={t('stats.m_in_t')}>{t('stats.m_in')}</span>
        <span className="r" title={t('stats.m_neut_t')}>{t('stats.m_neut')}</span><span className="r" title={t('stats.m_scram_t')}>{t('stats.m_scram')}</span>
        <span className="r" title={t('stats.m_out_t')}>{t('stats.m_out')}</span><span>{rich('stats.m_abil')}</span>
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
              {r.abilities.length ? r.abilities.map((a) => <span key={a} className="th-tag ref" title={t('th.by_ref')}>ⓘ {threatLabel(a)}</span>) : <span className="muted">—</span>}
            </span>
          </div>
        );
      })}
      {rows.length > 15 && <button className="btn ghost sm mob-more" onClick={() => setAll(!all)}>{all ? t('common.collapse') : t('common.more', { n: rows.length - 15 })}</button>}
      <div className="tier-note">{t('stats.mob_note')}</div>
    </div>
  );
}
