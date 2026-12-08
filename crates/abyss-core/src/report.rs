//! Отчёт о профите (команда `get_profit`) в двух режимах.
//!
//! **«Заработано»** (`ProfitMode::Earned`, по умолчанию) отвечает на вопрос «сколько я заработал в каждый
//! день игры»:
//! - до точки отсчёта (первого снимка ассетов персонажа) точного учёта нет, поэтому за весь период
//!   истории считается оценка: продажи абисс-лута по истории кошелька + лут на складе в момент
//!   подключения (`HistoryInfo.stock_isk`) − сожжённые филаменты (куплено в истории − осталось на
//!   складе в момент подключения, по цене покупки — это и есть события `burn` с `source = history`).
//!   Сумма распределяется по локальным дням пропорционально времени в абиссе (сумма `duration_s`
//!   забегов дня) за период истории — от дня самой старой сделки до точки отсчёта; если забегов в
//!   этом периоде нет — по датам сделок (склад — на день подключения). Такие дни — `source = "estimate"`;
//! - после точки отсчёта — точный учёт (выпало по Jita / продано − сожжено), как в «Деньгах».
//!
//! **«Деньги»** (`ProfitMode::Cash`) — денежный поток по датам сделок: история продаж и покупок
//! до подключения + точный учёт после; склад не учитывается.
//!
//! Выбранный тир: суммы каждого дня умножаются на долю времени забегов этого тира в дне (как `by_tier`).
//!
//! Настройки отчётов ([`ReportOpts`], из `Settings`): оценка «до подключения» (история продаж, склад)
//! учитывается только при `include_estimate` (по умолчанию выключено — только точный учёт: снимки ESI и
//! копии трюма); `stats_from` — «начало учёта»: дни раньше не входят ни в один отчёт (ничего не удаляется).

use crate::ledger::{DayIsk, EventRow};
use crate::model::*;
use crate::profit::{classify, LootClass};
use crate::store::{local_day, per_hour, Store};
use chrono::{Duration, NaiveDateTime};
use std::collections::{BTreeMap, HashMap};

/// Параметры отчёта.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProfitQuery {
    /// Последние N локальных дней; `None` — за всё время.
    pub days: Option<u32>,
    pub mode: ProfitMode,
    /// Только доля забегов этого тира (по времени).
    pub tier: Option<u8>,
}

impl ProfitQuery {
    pub fn earned(days: Option<u32>) -> Self {
        Self { days, mode: ProfitMode::Earned, tier: None }
    }
    pub fn cash(days: Option<u32>) -> Self {
        Self { days, mode: ProfitMode::Cash, tier: None }
    }
}

/// Строка предмета: части по источникам.
#[derive(Default)]
struct ItemAcc {
    name: String,
    parts: BTreeMap<String, (f64, Option<f64>)>,
}
type Items = BTreeMap<(String, i32), ItemAcc>;

fn add_item(items: &mut Items, kind: &str, type_id: i32, name: &str, source: &str, qty: f64, isk: Option<f64>) {
    let it = items.entry((kind.to_string(), type_id)).or_insert_with(|| ItemAcc { name: name.to_string(), ..Default::default() });
    let p = it.parts.entry(source.to_string()).or_insert((0.0, None));
    p.0 += qty;
    if let Some(v) = isk {
        p.1 = Some(p.1.unwrap_or(0.0) + v);
    }
}

fn items_out(m: Items) -> Vec<ProfitItem> {
    let mut v: Vec<ProfitItem> = m
        .into_iter()
        .filter_map(|((kind, type_id), a)| {
            let mut parts: Vec<ItemPart> = a
                .parts
                .into_iter()
                .map(|(source, (q, isk))| ItemPart { source, qty: q.round() as i64, isk })
                .filter(|p| p.qty != 0 || p.isk.is_some_and(|x| x.abs() >= 0.5))
                .collect();
            if parts.is_empty() {
                return None;
            }
            parts.sort_by(|a, b| b.isk.unwrap_or(0.0).total_cmp(&a.isk.unwrap_or(0.0)).then(a.source.cmp(&b.source)));
            let qty = parts.iter().map(|p| p.qty).sum();
            let isk = parts.iter().filter_map(|p| p.isk).fold(None, |acc: Option<f64>, x| Some(acc.unwrap_or(0.0) + x));
            let source = if parts.len() == 1 { parts[0].source.clone() } else { "mixed".to_string() };
            Some(ProfitItem { type_id, name: a.name, kind, qty, isk, source, parts })
        })
        .collect();
    v.sort_by(|a, b| b.isk.unwrap_or(0.0).total_cmp(&a.isk.unwrap_or(0.0)).then(a.name.cmp(&b.name)));
    v
}

/// Накопитель дня. `est_*` — «до подключения»: история продаж («Деньги») или оценка («Заработано»).
#[derive(Default)]
struct DayAcc {
    exact_in: f64,
    exact_out: f64,
    est_in: f64,
    est_out: f64,
    /// Есть точные события дохода/расхода (кроме мутированных).
    has_exact: bool,
    bd: ProfitBreakdown,
    runs: u32,
    run_time_s: i64,
    tier_runs: u32,
    tier_time_s: i64,
    /// Время забегов с известным лутом (после точки отсчёта ESI или по копиям трюма) — для ISK/ч.
    acc_time_s: i64,
    tier_acc_time_s: i64,
    mutated: i64,
    items: Items,
}

impl DayAcc {
    fn scale(&mut self, f: f64) {
        for x in [&mut self.exact_in, &mut self.exact_out, &mut self.est_in, &mut self.est_out] {
            *x *= f;
        }
        let b = &mut self.bd;
        for x in [&mut b.sold, &mut b.stock, &mut b.dropped, &mut b.burned, &mut b.shared, &mut b.supplies] {
            *x *= f;
        }
    }
}

fn add_bd(a: &mut ProfitBreakdown, b: &ProfitBreakdown) {
    a.sold += b.sold;
    a.stock += b.stock;
    a.dropped += b.dropped;
    a.burned += b.burned;
    a.shared += b.shared;
    a.supplies += b.supplies;
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

/// Забеги с известным лутом: после точки отсчёта ESI персонажа или с лутом по копиям трюма.
/// Только их время идёт в ISK/ч (забеги до подключения без копий не разбавляют его нулём).
pub(crate) struct Accounted {
    since: HashMap<u64, String>,
    clip: std::collections::HashSet<String>,
}

impl Accounted {
    pub fn has(&self, r: &RunSummary) -> bool {
        self.clip.contains(&r.id)
            || r.group.as_ref().is_some_and(|g| g.run_ids.iter().any(|x| self.clip.contains(x)))
            || self.since.get(&r.char_id).is_some_and(|s| r.started_at.as_str() >= s.as_str())
    }
}

/// Оценка периода истории одного персонажа.
struct Estimate {
    /// Распределение по дням: день → доля (сумма = 1). Пусто — по датам сделок (`fallback`).
    weights: BTreeMap<String, f64>,
    sold: f64,
    stock: f64,
    burn: f64,
    /// Без забегов: (день, продано, склад, сожжено).
    fallback: Vec<(String, f64, f64, f64)>,
    /// Предметы: (вид, type_id, имя, источник, кол-во, ISK, день — только для `fallback`).
    items: Vec<(String, i32, String, String, i64, Option<f64>, String)>,
}

impl Store {
    /// Какие забеги с известным лутом (для ISK/ч).
    pub(crate) fn accounted(&self) -> Accounted {
        let mut since: HashMap<u64, String> = HashMap::new();
        for c in self.all_ids("esi_history") {
            if let Some(h) = self.history_info(c) {
                since.insert(c, h.baseline_at);
            }
        }
        if let Ok(mut st) = self.db.prepare("SELECT char_id, MIN(from_at) FROM asset_windows GROUP BY char_id") {
            for (c, f) in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map(|it| it.flatten().collect::<Vec<_>>()).unwrap_or_default() {
                since.entry(c as u64).or_insert(f);
            }
        }
        for c in self.snapshot_chars() {
            if let Some(s) = self.snapshot_at(c) {
                since.entry(c).or_insert(s);
            }
        }
        let clip = self
            .db
            .prepare("SELECT run_id FROM run_loot WHERE source='clipboard'")
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        Accounted { since, clip }
    }

    /// Лут на складе в момент подключения по предметам. Для подключений до версии с
    /// `HistoryInfo.stock_items` — восстановлен из склада сейчас: минус выпавшее (точный учёт) и
    /// купленное после подключения, плюс проданное после; ISK приведён к `stock_isk`.
    fn baseline_stock_items(&self, c: u64, h: &HistoryInfo) -> Vec<StockItem> {
        if !h.stock_items.is_empty() || h.stock_isk <= 0.0 {
            return h.stock_items.clone();
        }
        let Some(cur) = self.stock(c) else { return vec![] };
        let mut adj: HashMap<i32, i64> = HashMap::new();
        for ev in self.events_since(Some(c), &h.baseline_at) {
            if ev.source == "exact" && ev.at > h.baseline_at && (ev.kind == "drop" || ev.kind == "sold") {
                *adj.entry(ev.type_id).or_default() -= ev.qty;
            }
        }
        for t in self.wallet_tx_after(c, &h.baseline_at) {
            *adj.entry(t.type_id).or_default() += if t.is_buy { -t.quantity } else { t.quantity };
        }
        let mut out: Vec<StockItem> = cur
            .items
            .iter()
            .filter_map(|i| {
                let q = i.qty + adj.get(&i.type_id).copied().unwrap_or(0);
                (q > 0).then(|| StockItem { type_id: i.type_id, name: i.name.clone(), qty: q, isk: i.isk.map(|v| v / i.qty.max(1) as f64 * q as f64) })
            })
            .collect();
        let sum: f64 = out.iter().filter_map(|i| i.isk).sum();
        if sum > 0.0 {
            let k = h.stock_isk / sum;
            out.iter_mut().for_each(|i| i.isk = i.isk.map(|v| v * k));
        }
        out
    }

    /// Оценка «Заработано» за период истории персонажа `c`.
    fn estimate(&self, c: u64, h: &HistoryInfo, events: &[EventRow], runs: &[RunSummary]) -> Estimate {
        let mut e = Estimate { weights: BTreeMap::new(), sold: 0.0, stock: h.stock_isk, burn: 0.0, fallback: vec![], items: vec![] };
        let base_day = local_day(&h.baseline_at);
        let start_day = match &h.from {
            Some(f) => local_day(f),
            None => parse_iso(&h.baseline_at)
                .map(|t| local_day(&(t - Duration::days(30)).format("%Y-%m-%dT%H:%M:%S").to_string()))
                .unwrap_or_default(),
        };
        let mut time: BTreeMap<String, i64> = BTreeMap::new();
        for r in runs.iter().filter(|r| r.char_id == c && r.started_at < h.baseline_at) {
            let d = local_day(&r.started_at);
            if d >= start_day {
                *time.entry(d).or_default() += r.duration_s;
            }
        }
        let total: i64 = time.values().sum();
        for ev in events.iter().filter(|x| x.char_id == c && x.source == "history") {
            let name = ev.name.clone().unwrap_or_else(|| format!("#{}", ev.type_id));
            let isk = ev.isk.unwrap_or(0.0);
            let day = local_day(&ev.at);
            match ev.kind.as_str() {
                "burn" => {
                    e.burn += isk;
                    e.fallback.push((day.clone(), 0.0, 0.0, isk));
                    e.items.push(("burn".into(), ev.type_id, name, "history".into(), ev.qty, ev.isk, day));
                }
                "mutated" => {}
                _ => {
                    e.sold += isk;
                    e.fallback.push((day.clone(), isk, 0.0, 0.0));
                    e.items.push(("loot".into(), ev.type_id, name, "history".into(), ev.qty, ev.isk, day));
                }
            }
        }
        e.fallback.push((base_day.clone(), 0.0, h.stock_isk, 0.0));
        for i in self.baseline_stock_items(c, h) {
            e.items.push(("loot".into(), i.type_id, i.name, "stock".into(), i.qty, i.isk, base_day.clone()));
        }
        if total > 0 {
            e.weights = time.into_iter().map(|(d, s)| (d, s as f64 / total as f64)).collect();
        }
        e
    }

    /// Отчёт о профите для персонажа (`None` — все).
    pub fn profit_report(&self, char_id: Option<u64>, q: ProfitQuery) -> ProfitReport {
        let opts = self.opts();
        let from = q.days.map(|d| (chrono::Local::now() - Duration::days(d as i64)).format("%Y-%m-%d").to_string());
        // «начало учёта» — позже периода
        let from = match (from, opts.stats_from.clone()) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let in_range = |day: &str| from.as_deref().is_none_or(|f| day >= f);
        let earned = q.mode == ProfitMode::Earned;
        // есть снимок ассетов (ESI) или лут по копиям трюма
        let has_data: bool = self
            .db
            .query_row("SELECT EXISTS(SELECT 1 FROM esi_snapshots) OR EXISTS(SELECT 1 FROM run_loot WHERE source='clipboard')", [], |r| r.get(0))
            .unwrap_or(false);
        let hist_ids: Vec<u64> = match char_id {
            Some(c) => vec![c],
            None => self.all_ids("esi_history"),
        };
        let hist_info: Vec<(u64, HistoryInfo)> = hist_ids.into_iter().filter_map(|c| self.history_info(c).map(|h| (c, h))).collect();
        let estimated: Vec<u64> = if earned && opts.include_estimate { hist_info.iter().map(|(c, _)| *c).collect() } else { vec![] };

        let events = self.events_since(char_id, "");
        let runs = self.all_runs(char_id);
        let mut days: BTreeMap<String, DayAcc> = BTreeMap::new();
        let mut items: Items = BTreeMap::new();
        let mut unpriced = 0;

        // события по датам: точный учёт; в «Деньгах» — и история продаж
        for ev in &events {
            let hist = ev.source == "history";
            // история продаж — только если включена оценка «до подключения»
            if hist && (!opts.include_estimate || estimated.contains(&ev.char_id)) {
                continue;
            }
            let day = local_day(&ev.at);
            let kind = match ev.kind.as_str() {
                "burn" => "burn",
                "mutated" => "mutated",
                _ => "loot",
            };
            let isk = ev.isk.unwrap_or(0.0);
            let src = if hist { "history" } else { "exact" };
            let name = ev.name.clone().unwrap_or_else(|| format!("#{}", ev.type_id));
            let d = days.entry(day.clone()).or_default();
            match kind {
                "burn" => {
                    if hist { d.est_out += isk } else { d.exact_out += isk }
                    d.bd.burned += isk;
                }
                "mutated" => d.mutated += ev.qty,
                _ => {
                    if hist { d.est_in += isk } else { d.exact_in += isk }
                    if hist || ev.kind == "sold" { d.bd.sold += isk } else { d.bd.dropped += isk }
                }
            }
            if !hist && kind != "mutated" {
                d.has_exact = true;
            }
            add_item(&mut d.items, kind, ev.type_id, &name, src, ev.qty as f64, ev.isk);
            if in_range(&day) {
                if kind != "mutated" && ev.isk.is_none() {
                    unpriced += ev.qty;
                }
                add_item(&mut items, kind, ev.type_id, &name, src, ev.qty as f64, ev.isk);
            }
        }

        // лут по копиям трюма, ещё не подтверждённый ESI, — сразу в день (подтвердится — уже в событиях выше)
        for cp in self.clipboard_pending(char_id) {
            let day = local_day(&cp.at);
            let (i, o, sup) = (cp.isk_in(), cp.isk_out(), cp.isk_supplies());
            let d = days.entry(day.clone()).or_default();
            d.exact_in += i;
            d.exact_out += o;
            d.bd.dropped += i;
            d.bd.burned += o - sup;
            d.bd.supplies += sup;
            d.has_exact = true;
            let burns: Vec<(i32, String, f64, f64)> = cp.burned.iter().map(|b| {
                let name = format!("{} Filament", b.name);
                (self.type_by_name(&name).map(|t| t.type_id).unwrap_or(0), name, b.qty, b.isk)
            }).collect();
            for it in &cp.items {
                let kind = if it.mutated { "mutated" } else { "loot" };
                if it.mutated {
                    d.mutated += it.qty.round() as i64;
                }
                add_item(&mut d.items, kind, it.type_id, &it.name, "clipboard", it.qty, it.isk);
            }
            for (t, name, q, isk) in &burns {
                add_item(&mut d.items, "burn", *t, name, "clipboard", *q, Some(*isk));
            }
            for x in &cp.supplies {
                add_item(&mut d.items, "supply", x.type_id, &x.name, "clipboard", x.qty as f64, x.isk);
            }
            if in_range(&day) {
                for x in &cp.supplies {
                    if x.isk.is_none() {
                        unpriced += x.qty;
                    }
                    add_item(&mut items, "supply", x.type_id, &x.name, "clipboard", x.qty as f64, x.isk);
                }
                for it in &cp.items {
                    if it.isk.is_none() && !it.mutated {
                        unpriced += it.qty.round() as i64;
                    }
                    let kind = if it.mutated { "mutated" } else { "loot" };
                    add_item(&mut items, kind, it.type_id, &it.name, "clipboard", it.qty, it.isk);
                }
                for (t, name, q, isk) in &burns {
                    add_item(&mut items, "burn", *t, name, "clipboard", *q, Some(*isk));
                }
            }
        }
        // доли: группа с другими игроками («ваша доля 1/3»), общий лут своих окон по персонажам
        for (day, _, delta) in self.share_adjustments(char_id) {
            let d = days.entry(day).or_default();
            if delta < 0.0 { d.exact_out -= delta } else { d.exact_in += delta }
            d.bd.shared += delta;
        }

        // «Заработано»: оценка периода истории, по времени в абиссе
        for (c, h) in hist_info.iter().filter(|(c, _)| estimated.contains(c)) {
            let e = self.estimate(*c, h, &events, &runs);
            if e.weights.is_empty() {
                for (day, sold, stock, burn) in &e.fallback {
                    let d = days.entry(day.clone()).or_default();
                    d.est_in += sold + stock;
                    d.est_out += burn;
                    d.bd.sold += sold;
                    d.bd.stock += stock;
                    d.bd.burned += burn;
                }
                for (kind, t, name, src, qty, isk, day) in &e.items {
                    if in_range(day) {
                        add_item(&mut items, kind, *t, name, src, *qty as f64, *isk);
                    }
                }
            } else {
                let mut frac = 0.0;
                for (day, w) in &e.weights {
                    let d = days.entry(day.clone()).or_default();
                    d.est_in += (e.sold + e.stock) * w;
                    d.est_out += e.burn * w;
                    d.bd.sold += e.sold * w;
                    d.bd.stock += e.stock * w;
                    d.bd.burned += e.burn * w;
                    if in_range(day) {
                        frac += w;
                    }
                }
                if frac > 0.0 {
                    for (kind, t, name, src, qty, isk, _) in &e.items {
                        add_item(&mut items, kind, *t, name, src, *qty as f64 * frac, isk.map(|v| v * frac));
                    }
                }
            }
        }

        // группа своих окон — один забег
        let acc = self.accounted();
        for r in &Store::collapse_groups(runs.clone()) {
            let d = days.entry(local_day(&r.started_at)).or_default();
            let known = acc.has(r);
            d.runs += 1;
            d.run_time_s += r.duration_s;
            if known {
                d.acc_time_s += r.duration_s;
            }
            if q.tier.is_some() && r.tier == q.tier {
                d.tier_runs += 1;
                d.tier_time_s += r.duration_s;
                if known {
                    d.tier_acc_time_s += r.duration_s;
                }
            }
        }

        // дни периода; тир — доля по времени забегов тира
        let mut total = DayAcc::default();
        // ISK/ч — по точному учёту: время дней, целиком оценённых «до подключения», не считается
        let mut exact_time = 0i64;
        let mut out_days = vec![];
        for (date, mut a) in days {
            if !in_range(&date) {
                continue;
            }
            if q.tier.is_some() {
                if a.tier_runs == 0 {
                    continue;
                }
                let f = if a.run_time_s > 0 { a.tier_time_s as f64 / a.run_time_s as f64 } else { 0.0 };
                a.scale(f);
                a.runs = a.tier_runs;
                a.run_time_s = a.tier_time_s;
                a.acc_time_s = a.tier_acc_time_s;
                a.items = BTreeMap::new();
            }
            total.exact_in += a.exact_in;
            total.exact_out += a.exact_out;
            total.est_in += a.est_in;
            total.est_out += a.est_out;
            total.runs += a.runs;
            total.run_time_s += a.run_time_s;
            total.mutated += a.mutated;
            add_bd(&mut total.bd, &a.bd);
            let isk_in = a.exact_in + a.est_in;
            let isk_out = a.exact_out + a.est_out;
            let net = isk_in - isk_out;
            let turnover = isk_in + isk_out;
            let est = a.est_in + a.est_out;
            let history_share = if turnover > 0.0 { (est / turnover).clamp(0.0, 1.0) } else { 0.0 };
            let source = if est <= 0.0 {
                "exact"
            } else if !a.has_exact && est >= turnover - 0.5 {
                if earned { "estimate" } else { "history" }
            } else {
                "mixed"
            };
            if source == "exact" || source == "mixed" {
                exact_time += a.acc_time_s;
            }
            out_days.push(ProfitDay {
                date,
                isk_in,
                isk_out,
                isk_net: net,
                runs: a.runs,
                run_time_s: a.run_time_s,
                isk_per_hour: per_hour(net, a.run_time_s),
                mutated: a.mutated,
                items: items_out(a.items),
                history_share,
                source: source.into(),
                breakdown: a.bd,
                exact_net: a.exact_in - a.exact_out,
            });
        }

        let stock = self.stock_of(char_id);
        let items = items_out(items);
        let filaments = self.filament_rows(char_id, &items, stock.as_ref(), &in_range);
        let isk_in = total.exact_in + total.est_in;
        let isk_out = total.exact_out + total.est_out;
        let net = isk_in - isk_out;
        ProfitReport {
            has_data,
            isk_in,
            isk_out,
            isk_net: net,
            run_time_s: total.run_time_s,
            isk_per_hour: per_hour(total.exact_in - total.exact_out, exact_time),
            mutated: total.mutated,
            unpriced,
            days: out_days,
            items,
            exact: IskTotals::new(total.exact_in, total.exact_out),
            history: IskTotals::new(total.est_in, total.est_out),
            stock,
            stock_baseline: (!hist_info.is_empty()).then(|| hist_info.iter().map(|(_, h)| h.stock_isk).sum()),
            baseline_at: hist_info.iter().map(|(_, h)| h.baseline_at.clone()).min(),
            mode: q.mode,
            breakdown: total.bd,
            filaments,
            tier: q.tier,
        }
    }

    /// Филаменты за период по видам: куплено (сделки), сожжено (строки `burn` отчёта), осталось (склад сейчас).
    fn filament_rows(&self, char_id: Option<u64>, items: &[ProfitItem], stock: Option<&Stock>, in_range: &dyn Fn(&str) -> bool) -> Vec<FilamentRow> {
        let mut rows: BTreeMap<i32, FilamentRow> = BTreeMap::new();
        let mut types: HashMap<i32, Option<crate::profit::TypeRow>> = HashMap::new();
        let row = |t: i32, name: Option<&str>| -> FilamentRow {
            let name = name.map(str::to_string).unwrap_or_else(|| format!("#{t}"));
            let b = crate::tier_store::BurnKind::from_name(&name, 0);
            FilamentRow {
                type_id: t,
                label: b.as_ref().map(|b| b.label.clone()).unwrap_or_else(|| name.trim_end_matches(" Filament").to_string()),
                tier: b.as_ref().and_then(|b| b.tier),
                weather: b.and_then(|b| b.weather),
                bought_qty: 0,
                bought_isk: 0.0,
                burned_qty: 0,
                burned_isk: 0.0,
                left_qty: 0,
                spare_qty: 0,
                spare_isk: 0.0,
            }
        };
        for (_, at, t, qty, unit) in self.wallet_buys(char_id) {
            if !in_range(&local_day(&at)) {
                continue;
            }
            let tr = types.entry(t).or_insert_with(|| self.type_row(t)).clone();
            let Some(tr) = tr.filter(|r| classify(r) == LootClass::Filament) else { continue };
            let r = rows.entry(t).or_insert_with(|| row(t, Some(&tr.name)));
            r.bought_qty += qty;
            r.bought_isk += qty as f64 * unit;
        }
        for i in items.iter().filter(|i| i.kind == "burn") {
            let r = rows.entry(i.type_id).or_insert_with(|| row(i.type_id, Some(&i.name)));
            r.burned_qty += i.qty;
            r.burned_isk += i.isk.unwrap_or(0.0);
        }
        if let Some(s) = stock {
            for f in &s.filaments {
                if let Some(r) = rows.get_mut(&f.type_id) {
                    r.left_qty = f.qty;
                }
            }
        }
        let mut v: Vec<FilamentRow> = rows
            .into_values()
            .map(|mut r| {
                if r.bought_qty > r.burned_qty {
                    r.spare_qty = r.bought_qty - r.burned_qty;
                    r.spare_isk = r.bought_isk / r.bought_qty as f64 * r.spare_qty as f64;
                }
                r
            })
            .collect();
        v.sort_by(|a, b| b.tier.cmp(&a.tier).then(a.label.cmp(&b.label)));
        v
    }

    /// Итог «Заработано» по локальным дням (для статистики, ISK/ч по тирам и фитам, сводки дня).
    /// `since_day` — локальная дата, с которой нужны дни (`""` — все).
    pub(crate) fn profit_by_day(&self, char_id: Option<u64>, since_day: &str) -> BTreeMap<String, DayIsk> {
        // оценка касается только дней до точки отсчёта: если все точки отсчёта раньше — хватит точного учёта
        let ids = match char_id {
            Some(c) => vec![c],
            None => self.all_ids("esi_history"),
        };
        let opts = self.opts();
        let since_day = match &opts.stats_from {
            Some(f) if f.as_str() > since_day => f.as_str(),
            _ => since_day,
        };
        let need_estimate = opts.include_estimate && ids.into_iter().filter_map(|c| self.history_info(c)).any(|h| local_day(&h.baseline_at).as_str() >= since_day);
        let mut m: BTreeMap<String, DayIsk> = BTreeMap::new();
        if need_estimate {
            for d in self.profit_report(char_id, ProfitQuery::earned(None)).days {
                if d.date.as_str() >= since_day && (d.isk_in != 0.0 || d.isk_out != 0.0) {
                    let estimate = d.isk_net - d.exact_net;
                    m.insert(d.date, DayIsk { isk_in: d.isk_in, isk_out: d.isk_out, estimate });
                }
            }
            return m;
        }
        let since_utc = chrono::NaiveDate::parse_from_str(since_day, "%Y-%m-%d")
            .map(|d| (d - Duration::days(1)).format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        for ev in self.events_since(char_id, &since_utc) {
            let day = local_day(&ev.at);
            if ev.source == "history" || day.as_str() < since_day {
                continue;
            }
            let d = m.entry(day).or_default();
            match ev.kind.as_str() {
                "burn" => d.isk_out += ev.isk.unwrap_or(0.0),
                "mutated" => {}
                _ => d.isk_in += ev.isk.unwrap_or(0.0),
            }
        }
        // как в `profit_report`: копии трюма, ещё не подтверждённые ESI, и доли
        for cp in self.clipboard_pending(char_id) {
            let day = local_day(&cp.at);
            if day.as_str() >= since_day {
                let d = m.entry(day).or_default();
                d.isk_in += cp.isk_in();
                d.isk_out += cp.isk_out();
            }
        }
        for (day, _, delta) in self.share_adjustments(char_id) {
            if day.as_str() >= since_day {
                let d = m.entry(day).or_default();
                if delta < 0.0 { d.isk_out -= delta } else { d.isk_in += delta }
            }
        }
        m
    }
}
