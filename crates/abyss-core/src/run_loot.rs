//! Лут и расходы по забегам.
//!
//! Точный учёт (`profit.rs`) даёт события «между двумя снимками ассетов» — окно. Здесь события окна
//! распределяются по забегам персонажа:
//! - лут (выпало / продано / мутированные) — забегам, **закончившимся** в окне `(from, to]`;
//! - сожжённые филаменты — забегам, **начавшимся** в окне (филамент жгут на входе; так же считает
//!   `tier_store`);
//! - один забег — всё ему (`exact`); несколько — лут пропорционально длительности, филаменты по
//!   одному на забег с учётом тира/типа (`split`); забегов нет — не привязывается (контракт и т.п.);
//! - запоздавший лут: в окне нет закончившихся забегов, а забеги предыдущего окна остались без лута —
//!   лут их (ассеты ESI кэшируются ~1 ч, забег мог кончиться перед самым снимком). Так же для филаментов;
//! - забеги с лутом по копиям трюма (`clipboard`) приоритетнее: их предметы вычитаются из окна,
//!   остальное делится между прочими забегами окна;
//! - **за забег сгорает ровно один филамент** ([`pick_burn`]): остальная убыль филаментов — переложены
//!   (копии трюма) или продано/отдано (ESI) и к забегу не относится.

use crate::model::{RunBurn, RunLoot, RunLootItem};
use crate::tier_store::BurnKind;
use std::collections::{BTreeMap, HashMap};

/// Событие окна.
#[derive(Debug, Clone, PartialEq)]
pub struct WinEvent {
    /// `drop` / `sold` / `burn` / `mutated`.
    pub kind: String,
    pub type_id: i32,
    pub name: String,
    pub qty: i64,
    pub isk: Option<f64>,
}

/// Окно между снимками ассетов `(from, to]` (UTC ISO) и его события.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub from: String,
    pub to: String,
    pub events: Vec<WinEvent>,
}

/// Забег для привязки.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRef {
    pub id: String,
    pub start: String,
    pub end: String,
    pub duration_s: i64,
    pub tier: Option<u8>,
    /// «Chaotic Electrical» — если филамент известен.
    pub filament: Option<String>,
    /// Тип погоды по логам (виден с вортонами).
    pub weather: Option<String>,
}

/// Что известно о забеге для выбора сожжённого филамента.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BurnHint {
    /// Ручной/текущий выбор или ESI: «Chaotic Electrical».
    pub filament: Option<String>,
    /// Тир (ручной / Овермайнд) и тип погоды из логов.
    pub tier: Option<u8>,
    pub weather: Option<String>,
}

impl BurnHint {
    pub fn of(r: &RunSummary) -> Self {
        Self { filament: r.filament.clone(), tier: r.tier, weather: r.log_weather.clone() }
    }
    fn of_ref(r: &RunRef) -> Self {
        Self { filament: r.filament.clone(), tier: r.tier, weather: r.weather.clone() }
    }
}

/// Какой из убывших видов филаментов (метки «Chaotic Electrical») сожжён в забеге — ровно один:
/// совпадающий с выбранным филаментом забега → единственный совместимый с тиром/погодой забега из логов →
/// единственный убывший вид → `None` (неизвестно).
pub fn pick_burn(labels: &[&str], h: &BurnHint) -> Option<usize> {
    if let Some(i) = h.filament.as_deref().and_then(|f| labels.iter().position(|l| *l == f)) {
        return Some(i);
    }
    if h.tier.is_some() || h.weather.is_some() {
        let fit: Vec<usize> = (0..labels.len())
            .filter(|&i| {
                let Some(k) = BurnKind::from_name(&format!("{} Filament", labels[i]), 1) else { return false };
                h.tier.is_none_or(|t| k.tier == Some(t)) && h.weather.as_ref().is_none_or(|w| k.weather.as_ref() == Some(w))
            })
            .collect();
        if fit.len() == 1 {
            return Some(fit[0]);
        }
    }
    (labels.len() == 1).then_some(0)
}

/// Итог привязки: лут по забегам и «хозяин» окна (единственный забег, получивший всё окно).
#[derive(Debug, Default)]
pub struct Attribution {
    pub loot: HashMap<String, RunLoot>,
    /// `to` окна → id забега, если всё окно ушло одному забегу.
    pub owners: BTreeMap<String, String>,
}

fn blank(attr: &str) -> RunLoot {
    RunLoot { attribution: attr.into(), runs_in_window: 1, ..Default::default() }
}

fn add_item(l: &mut RunLoot, type_id: i32, name: &str, qty: f64, isk: Option<f64>) {
    match l.items.iter_mut().find(|i| i.type_id == type_id) {
        Some(i) => {
            i.qty += qty;
            if let Some(v) = isk {
                i.isk = Some(i.isk.unwrap_or(0.0) + v);
            }
        }
        None => l.items.push(RunLootItem { type_id, name: name.to_string(), qty, isk, mutated: false }),
    }
}

fn add_burn(l: &mut RunLoot, name: &str, qty: f64, isk: f64) {
    match l.burned.iter_mut().find(|b| b.name == name) {
        Some(b) => {
            b.qty += qty;
            b.isk += isk;
        }
        None => l.burned.push(RunBurn { name: name.to_string(), qty, isk }),
    }
}

/// «Chaotic Electrical Filament» → «Chaotic Electrical».
pub fn burn_label(name: &str) -> String {
    BurnKind::from_name(name, 1).map(|b| b.label).unwrap_or_else(|| name.trim_end_matches(" Filament").to_string())
}

/// Целые доли `total` по весам (метод наибольшего остатка).
fn largest_remainder(total: u32, w: &[f64]) -> Vec<u32> {
    let sum: f64 = w.iter().sum();
    if w.is_empty() || total == 0 {
        return vec![0; w.len()];
    }
    let exact: Vec<f64> = w.iter().map(|x| if sum > 0.0 { total as f64 * x / sum } else { total as f64 / w.len() as f64 }).collect();
    let mut out: Vec<u32> = exact.iter().map(|x| x.floor() as u32).collect();
    let mut left = total - out.iter().sum::<u32>();
    let mut idx: Vec<usize> = (0..w.len()).collect();
    idx.sort_by(|&a, &b| (exact[b] - exact[b].floor()).total_cmp(&(exact[a] - exact[a].floor())).then(a.cmp(&b)));
    for i in idx {
        if left == 0 {
            break;
        }
        out[i] += 1;
        left -= 1;
    }
    out
}

/// Пул предметов окна: (type_id) → (имя, кол-во, ISK, вид).
struct Pool {
    items: Vec<(i32, String, f64, Option<f64>)>,
    mutated: u32,
}

impl Pool {
    /// Забрать из пула до `qty` штук; сколько забрано.
    fn take(&mut self, type_id: i32, qty: f64) -> f64 {
        let Some(x) = self.items.iter_mut().find(|x| x.0 == type_id) else { return 0.0 };
        let k = qty.min(x.2).max(0.0);
        if x.2 > 0.0 {
            let unit = x.3.map(|v| v / x.2);
            x.3 = unit.map(|u| u * (x.2 - k));
        }
        x.2 -= k;
        k
    }
}

/// Часть лута по копии трюма подтверждена ESI (`k` штук пришло в событиях учёта) — убрать из неподтверждённого.
fn confirm_item(l: &mut RunLoot, type_id: i32, k: f64) {
    if k <= 0.0 {
        return;
    }
    if let Some(u) = l.unconfirmed.iter_mut().find(|u| u.type_id == type_id) {
        let k = k.min(u.qty);
        if u.qty > 0.0 {
            u.isk = u.isk.map(|v| v * (u.qty - k) / u.qty);
        }
        u.qty -= k;
    }
    l.unconfirmed.retain(|u| u.qty > 1e-9);
}

/// Забеги по копиям трюма с ещё не подтверждённым ESI лутом забирают из пула окна свои предметы.
fn confirm_clip(pool: &mut Pool, res: &mut Attribution, ids: &[&str]) {
    for id in ids {
        let Some(l) = res.loot.get_mut(*id) else { continue };
        let want: Vec<(i32, f64, bool)> = l.unconfirmed.iter().map(|u| (u.type_id, u.qty, u.mutated)).collect();
        for (t, q, m) in want {
            // мутированные модули ESI считает штуками без типа-цены (`mutated`)
            let k = if m {
                let k = (q.floor() as u32).min(pool.mutated);
                pool.mutated -= k;
                k as f64
            } else {
                pool.take(t, q)
            };
            confirm_item(l, t, k);
        }
    }
}

/// Привязать события окон к забегам. `clipboard` — забеги с лутом по копиям трюма (приоритетнее).
pub fn attribute(windows: &[Window], runs: &[RunRef], clipboard: &HashMap<String, RunLoot>) -> Attribution {
    let mut res = Attribution::default();
    for (id, l) in clipboard {
        let mut l = l.clone();
        // всё по копии — неподтверждённое, пока ESI не покажет те же предметы
        l.unconfirmed = l.items.clone();
        l.unconfirmed_burned = l.burned.clone();
        res.loot.insert(id.clone(), l);
    }
    // забеги по копиям с неподтверждённым лутом из прошлого окна (лут мог прийти в ESI на снимок позже)
    let mut prev_clip: Vec<usize> = vec![];
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new(); // окно → кому что-то досталось
    let mut prev_loot: (Vec<usize>, bool) = (vec![], true);
    let mut prev_burn: (Vec<usize>, bool) = (vec![], true);
    for w in windows {
        let inw = |t: &str| t > w.from.as_str() && t <= w.to.as_str();
        let ended: Vec<usize> = (0..runs.len()).filter(|&i| inw(&runs[i].end)).collect();
        let started: Vec<usize> = (0..runs.len()).filter(|&i| inw(&runs[i].start)).collect();
        let loot_ev: Vec<&WinEvent> = w.events.iter().filter(|e| e.kind != "burn").collect();
        let burn_ev: Vec<&WinEvent> = w.events.iter().filter(|e| e.kind == "burn").collect();

        // ---- лут
        let (targets, late) = if !ended.is_empty() {
            (ended.clone(), false)
        } else if !loot_ev.is_empty() && !prev_loot.0.is_empty() && !prev_loot.1 {
            (prev_loot.0.clone(), true)
        } else if !loot_ev.is_empty() && !prev_clip.is_empty() {
            // забегов в окне нет, но у забегов по копиям прошлого окна лут ещё не подтверждён: забирают своё
            (prev_clip.clone(), true)
        } else {
            (vec![], false)
        };
        let clip_only = ended.is_empty() && !targets.is_empty() && targets.iter().all(|i| clipboard.contains_key(&runs[*i].id));
        if !loot_ev.is_empty() && !targets.is_empty() {
            let mut pool = Pool { items: vec![], mutated: 0 };
            for e in &loot_ev {
                if e.kind == "mutated" {
                    pool.mutated += e.qty.max(0) as u32;
                    continue;
                }
                match pool.items.iter_mut().find(|x| x.0 == e.type_id) {
                    Some(x) => {
                        x.2 += e.qty as f64;
                        x.3 = match (x.3, e.isk) {
                            (Some(a), Some(b)) => Some(a + b),
                            (a, b) => a.or(b),
                        };
                    }
                    None => pool.items.push((e.type_id, e.name.clone(), e.qty as f64, e.isk)),
                }
            }
            let (clip, esi): (Vec<usize>, Vec<usize>) = targets.iter().partition(|&&i| clipboard.contains_key(&runs[i].id));
            let ids: Vec<&str> = clip.iter().map(|&i| runs[i].id.as_str()).collect();
            confirm_clip(&mut pool, &mut res, &ids);
            // мутированные копии, не перечисленные предметами (копии прежних версий), — вычесть из пула
            for &i in &clip {
                let c = &clipboard[&runs[i].id];
                let listed = c.items.iter().filter(|x| x.mutated).count() as u32;
                pool.mutated = pool.mutated.saturating_sub(c.mutated.saturating_sub(listed));
            }
            if !esi.is_empty() && !clip_only {
                let wts: Vec<f64> = esi.iter().map(|&i| runs[i].duration_s.max(0) as f64).collect();
                let sum: f64 = wts.iter().sum();
                let share = |k: usize| if sum > 0.0 { wts[k] / sum } else { 1.0 / esi.len() as f64 };
                let muts = largest_remainder(pool.mutated, &wts);
                for (k, &i) in esi.iter().enumerate() {
                    let l = res.loot.entry(runs[i].id.clone()).or_insert_with(|| blank("exact"));
                    for (t, name, q, isk) in &pool.items {
                        if *q > 1e-9 {
                            add_item(l, *t, name, q * share(k), isk.map(|v| v * share(k)));
                        }
                    }
                    l.mutated += muts[k];
                    l.late |= late;
                    if esi.len() > 1 {
                        l.attribution = "split".into();
                        l.runs_in_window = l.runs_in_window.max(esi.len() as u32);
                    }
                    got.entry(w.to.clone()).or_default().push(runs[i].id.clone());
                }
            }
        }
        prev_clip = ended
            .iter()
            .chain(if clip_only { targets.iter() } else { [].iter() })
            .copied()
            .filter(|i| res.loot.get(&runs[*i].id).is_some_and(|l| l.attribution == "clipboard" && !l.unconfirmed.is_empty()))
            .collect();
        prev_clip.sort();
        prev_clip.dedup();
        prev_loot = (ended, !loot_ev.is_empty());

        // ---- филаменты
        let (targets, _) = if !started.is_empty() {
            (started.clone(), false)
        } else if !burn_ev.is_empty() && !prev_burn.0.is_empty() && !prev_burn.1 {
            (prev_burn.0.clone(), true)
        } else {
            (vec![], false)
        };
        if !burn_ev.is_empty() && !targets.is_empty() {
            // пул: (метка, кол-во, цена за штуку)
            let mut pool: Vec<(String, f64, f64)> = vec![];
            for e in &burn_ev {
                let label = burn_label(&e.name);
                let unit = e.isk.unwrap_or(0.0) / e.qty.max(1) as f64;
                match pool.iter_mut().find(|x| x.0 == label) {
                    Some(x) => {
                        x.2 = (x.2 * x.1 + unit * e.qty as f64) / (x.1 + e.qty as f64);
                        x.1 += e.qty as f64;
                    }
                    None => pool.push((label, e.qty as f64, unit)),
                }
            }
            let mut esi = vec![];
            for &i in &targets {
                match clipboard.get(&runs[i].id) {
                    Some(c) if !c.burned.is_empty() => {
                        for b in &c.burned {
                            if let Some(x) = pool.iter_mut().find(|x| x.0 == b.name) {
                                let k = b.qty.min(x.1).max(0.0);
                                x.1 -= k;
                                // филамент по копии подтверждён ESI
                                if let Some(l) = res.loot.get_mut(&runs[i].id) {
                                    if let Some(u) = l.unconfirmed_burned.iter_mut().find(|u| u.name == b.name) {
                                        if u.qty > 0.0 {
                                            u.isk *= (u.qty - k.min(u.qty)) / u.qty;
                                        }
                                        u.qty -= k.min(u.qty);
                                    }
                                    l.unconfirmed_burned.retain(|u| u.qty > 1e-9);
                                }
                            }
                        }
                    }
                    _ => esi.push(i),
                }
            }
            if !esi.is_empty() {
                let mut order = esi.clone();
                order.sort_by(|a, b| runs[*a].start.cmp(&runs[*b].start));
                for &i in &order {
                    let r = &runs[i];
                    // один забег — один филамент: выбранный/совместимый, иначе самый частый оставшийся вид
                    let avail: Vec<usize> = (0..pool.len()).filter(|&k| pool[k].1 >= 1.0 - 1e-9).collect();
                    let labels: Vec<&str> = avail.iter().map(|&k| pool[k].0.as_str()).collect();
                    let j = pick_burn(&labels, &BurnHint::of_ref(r)).map(|x| avail[x]).or_else(|| {
                        let mut best: Option<usize> = None;
                        for &k in &avail {
                            if best.is_none_or(|b| pool[k].1 > pool[b].1) {
                                best = Some(k);
                            }
                        }
                        best
                    });
                    let l = res.loot.entry(r.id.clone()).or_insert_with(|| blank("exact"));
                    if l.attribution == "clipboard" {
                        l.burn_esi = true;
                    } else if esi.len() > 1 {
                        l.attribution = "split".into();
                    }
                    if esi.len() > 1 {
                        l.runs_in_window = l.runs_in_window.max(esi.len() as u32);
                    }
                    if let Some(j) = j {
                        pool[j].1 -= 1.0;
                        let (label, unit) = (pool[j].0.clone(), pool[j].2);
                        add_burn(l, &label, 1.0, unit);
                    }
                    got.entry(w.to.clone()).or_default().push(r.id.clone());
                }
            }
        }
        prev_burn = (started, !burn_ev.is_empty());
    }
    for (to, mut ids) in got {
        ids.sort();
        ids.dedup();
        if ids.len() == 1 {
            res.owners.insert(to, ids.remove(0));
        }
    }
    for l in res.loot.values_mut() {
        l.totals();
    }
    res
}

// ---------------------------------------------------------------- хранилище

use crate::model::{EnemyLive, RunSummary};
use crate::store::Store;
use rusqlite::{params, Connection};

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "-- лут забега: source = esi (пересчитывается) | clipboard (по копиям трюма, приоритетнее)
         CREATE TABLE IF NOT EXISTS run_loot (
           run_id TEXT PRIMARY KEY, char_id INTEGER NOT NULL, source TEXT NOT NULL, json TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS run_loot_char ON run_loot(char_id);
         -- окна между снимками ассетов (для привязки лута к забегам)
         CREATE TABLE IF NOT EXISTS asset_windows (
           char_id INTEGER NOT NULL, from_at TEXT NOT NULL, to_at TEXT NOT NULL, PRIMARY KEY(char_id, to_at));",
    )
    .map_err(|e| e.to_string())
}

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

impl Store {
    pub fn save_asset_window(&self, char_id: u64, from: &str, to: &str) -> Result<(), String> {
        self.db
            .execute("INSERT OR REPLACE INTO asset_windows(char_id,from_at,to_at) VALUES(?1,?2,?3)", params![char_id as i64, from, to])
            .map(|_| ())
            .map_err(e)
    }

    pub fn save_clipboard_loot(&self, char_id: u64, run_id: &str, l: &RunLoot) -> Result<(), String> {
        let j = serde_json::to_string(l).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO run_loot(run_id,char_id,source,json) VALUES(?1,?2,'clipboard',?3)",
                params![run_id, char_id as i64, j],
            )
            .map(|_| ())
            .map_err(e)
    }

    pub(crate) fn snapshot_at(&self, char_id: u64) -> Option<String> {
        self.db.query_row("SELECT taken_at FROM esi_snapshots WHERE char_id=?1", [char_id as i64], |r| r.get(0)).ok()
    }

    /// Пересчитать лут забегов персонажа по окнам между снимками ассетов (после синхронизации ESI,
    /// новой копии трюма, при миграции). Ручной лут по копиям трюма не затирается.
    pub fn recompute_run_loot(&self, char_id: u64) -> Result<usize, String> {
        let c = char_id as i64;
        let first_window: Option<String> = self
            .db
            .query_row("SELECT MIN(from_at) FROM asset_windows WHERE char_id=?1", [c], |r| r.get(0))
            .ok()
            .flatten();
        let Some(baseline) = self.history_info(char_id).map(|h| h.baseline_at).or(first_window) else { return Ok(0) };
        // границы окон: точка отсчёта, сохранённые окна, моменты событий точного учёта, последний снимок
        let mut bounds: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        bounds.insert(baseline.clone());
        {
            let mut st = self.db.prepare("SELECT from_at, to_at FROM asset_windows WHERE char_id=?1").map_err(e)?;
            for (a, b) in st.query_map([c], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(e)?.flatten() {
                bounds.insert(a);
                bounds.insert(b);
            }
        }
        let mut evs: BTreeMap<String, Vec<WinEvent>> = BTreeMap::new();
        {
            let mut st = self
                .db
                .prepare(
                    "SELECT e.at, e.kind, e.type_id, t.name, e.qty, e.isk FROM loot_events e LEFT JOIN esi_types t ON t.type_id=e.type_id
                     WHERE e.char_id=?1 AND e.source='exact' ORDER BY e.at, e.id",
                )
                .map_err(e)?;
            let rows = st
                .query_map([c], |r| {
                    let t: i32 = r.get(2)?;
                    Ok((
                        r.get::<_, String>(0)?,
                        WinEvent {
                            kind: r.get(1)?,
                            type_id: t,
                            name: r.get::<_, Option<String>>(3)?.unwrap_or_else(|| format!("#{t}")),
                            qty: r.get(4)?,
                            isk: r.get(5)?,
                        },
                    ))
                })
                .map_err(e)?;
            for (at, ev) in rows.flatten() {
                bounds.insert(at.clone());
                evs.entry(at).or_default().push(ev);
            }
        }
        if let Some(s) = self.snapshot_at(char_id) {
            bounds.insert(s);
        }
        let bounds: Vec<String> = bounds.into_iter().filter(|b| *b >= baseline).collect();
        let windows: Vec<Window> = bounds
            .windows(2)
            .map(|w| Window { from: w[0].clone(), to: w[1].clone(), events: evs.remove(&w[1]).unwrap_or_default() })
            .collect();
        let runs: Vec<RunRef> = self
            .all_runs(Some(char_id))
            .iter()
            .map(|r| RunRef {
                id: r.id.clone(),
                start: r.started_at.clone(),
                end: crate::cargo::run_end(r),
                duration_s: r.duration_s,
                tier: r.tier,
                filament: r.filament.clone(),
                weather: r.log_weather.clone(),
            })
            .collect();
        let mut clip: HashMap<String, RunLoot> = HashMap::new();
        {
            let mut st = self.db.prepare("SELECT run_id, json FROM run_loot WHERE char_id=?1 AND source='clipboard'").map_err(e)?;
            for (id, j) in st.query_map([c], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(e)?.flatten() {
                if let Ok(mut l) = serde_json::from_str::<RunLoot>(&j) {
                    // филамент по ESI подставлен прошлым пересчётом — считаем заново
                    if l.burn_esi {
                        l.burned.clear();
                        l.burn_esi = false;
                        l.totals();
                    }
                    clip.insert(id, l);
                }
            }
        }
        let res = attribute(&windows, &runs, &clip);
        let tx = self.db.unchecked_transaction().map_err(e)?;
        tx.execute("DELETE FROM run_loot WHERE char_id=?1 AND source='esi'", [c]).map_err(e)?;
        for (id, l) in &res.loot {
            let src = if l.attribution == "clipboard" { "clipboard" } else { "esi" };
            let j = serde_json::to_string(l).map_err(|x| x.to_string())?;
            tx.execute("INSERT OR REPLACE INTO run_loot(run_id,char_id,source,json) VALUES(?1,?2,?3,?4)", params![id, c, src, j]).map_err(e)?;
        }
        tx.execute("UPDATE loot_events SET run_id=NULL WHERE char_id=?1 AND source='exact'", [c]).map_err(e)?;
        for (to, id) in &res.owners {
            tx.execute("UPDATE loot_events SET run_id=?3 WHERE char_id=?1 AND source='exact' AND at=?2", params![c, to, id]).map_err(e)?;
        }
        tx.commit().map_err(e)?;
        Ok(res.loot.len())
    }

    /// Пересчитать лут всех персонажей с учётом ESI (миграция).
    pub(crate) fn recompute_all_run_loot(&self) -> Result<(), String> {
        for c in self.snapshot_chars() {
            self.recompute_run_loot(c)?;
        }
        Ok(())
    }

    /// Лут забегов для выдачи в UI: сохранённый (ESI с филаментом по ESI для копий трюма), «ждём
    /// синхронизацию» для забегов после последнего снимка; копии трюма до/после; враги комнат у старых забегов.
    pub fn attach_loot(&self, runs: &mut [RunSummary]) {
        let mut snap: HashMap<u64, Option<String>> = HashMap::new();
        let mut base: HashMap<u64, Option<String>> = HashMap::new();
        let mut copies: HashMap<u64, Vec<crate::cargo::CargoCopy>> = HashMap::new();
        let Ok(mut st) = self.db.prepare("SELECT source, json FROM run_loot WHERE run_id=?1") else { return };
        for r in runs.iter_mut() {
            for room in r.rooms.iter_mut() {
                if room.enemy_stats.is_empty() && !room.enemies.is_empty() {
                    let mut m: BTreeMap<String, u32> = BTreeMap::new();
                    for n in &room.enemies {
                        *m.entry(n.clone()).or_default() += 1;
                    }
                    room.enemy_stats = m
                        .into_iter()
                        .map(|(n, _)| EnemyLive { family: crate::parse::family_of(&n), name: n, ..Default::default() })
                        .collect();
                }
                for x in room.enemy_stats.iter_mut() {
                    x.abilities = crate::npc_ref::abilities(&x.name).iter().map(|s| s.to_string()).collect();
                }
            }
            let row: Option<(String, String)> = st.query_row([&r.id], |x| Ok((x.get(0)?, x.get(1)?))).ok();
            let mut loot: Option<RunLoot> = row.and_then(|(src, j)| {
                let mut l: RunLoot = serde_json::from_str(&j).ok()?;
                if src == "clipboard" {
                    l.attribution = "clipboard".into();
                }
                Some(l)
            });
            let end = crate::cargo::run_end(r);
            if loot.is_none() {
                let s = snap.entry(r.char_id).or_insert_with(|| self.snapshot_at(r.char_id)).clone();
                let b = base.entry(r.char_id).or_insert_with(|| self.history_info(r.char_id).map(|h| h.baseline_at)).clone();
                if let Some(s) = s {
                    if end > s && b.is_none_or(|b| r.started_at >= b) {
                        loot = Some(RunLoot { attribution: "pending".into(), runs_in_window: 1, ..Default::default() });
                    }
                }
            }
            if let Some(l) = loot.as_mut() {
                if l.copy_before.is_none() || l.copy_after.is_none() {
                    let cs = copies.entry(r.char_id).or_insert_with(|| self.cargo_copies(r.char_id, ""));
                    let after = cs.iter().filter(|c| c.at > end && crate::cargo::secs_pub(&end, &c.at) <= crate::cargo::AFTER_MAX_S).last();
                    let before = cs
                        .iter()
                        .filter(|c| c.at <= r.started_at && crate::cargo::secs_pub(&c.at, &r.started_at) <= crate::cargo::BEFORE_MAX_S)
                        .last();
                    l.copy_before = l.copy_before.take().or(before.map(|c| c.at.clone()));
                    l.copy_after = l.copy_after.take().or(after.map(|c| c.at.clone()));
                }
            }
            r.loot = loot;
            r.consumables = self.run_consumables_of(&r.id);
            // группа своих окон и доля («ваша доля 1/3», общий лут группы)
            self.attach_share(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, start: &str, end: &str, d: i64) -> RunRef {
        RunRef { id: id.into(), start: start.into(), end: end.into(), duration_s: d, tier: Some(5), filament: Some("Chaotic Electrical".into()), weather: None }
    }
    fn ev(kind: &str, t: i32, name: &str, qty: i64, isk: f64) -> WinEvent {
        WinEvent { kind: kind.into(), type_id: t, name: name.into(), qty, isk: Some(isk) }
    }
    fn win(from: &str, to: &str, events: Vec<WinEvent>) -> Window {
        Window { from: from.into(), to: to.into(), events }
    }
    const TSD: &str = "Triglavian Survey Database";
    const CE: &str = "Chaotic Electrical Filament";

    #[test]
    fn one_run_in_window_gets_everything() {
        let w = [win("2026-12-05T10:00:00", "2026-12-05T11:00:00", vec![ev("drop", 1, TSD, 290, 29_000_000.0), ev("burn", 2, CE, 1, 25_000_000.0), ev("mutated", 3, "Abyssal Webifier", 1, 0.0)])];
        let r = [run("a", "2026-12-05T10:10:00", "2026-12-05T10:28:00", 1080)];
        let a = attribute(&w, &r, &HashMap::new());
        let l = &a.loot["a"];
        assert_eq!(l.attribution, "exact");
        assert_eq!((l.isk_loot, l.isk_burned, l.isk_net), (29_000_000.0, 25_000_000.0, 4_000_000.0));
        assert_eq!(l.burned[0].name, "Chaotic Electrical");
        assert_eq!(l.mutated, 1);
        assert_eq!(a.owners.get("2026-12-05T11:00:00").map(String::as_str), Some("a"));
    }

    #[test]
    fn two_runs_split_loot_by_time_and_one_filament_each() {
        let w = [win("2026-12-05T10:00:00", "2026-12-05T11:00:00", vec![ev("drop", 1, TSD, 300, 30_000_000.0), ev("burn", 2, CE, 2, 50_000_000.0)])];
        let r = [run("a", "2026-12-05T10:05:00", "2026-12-05T10:25:00", 1200), run("b", "2026-12-05T10:30:00", "2026-12-05T10:40:00", 600)];
        let a = attribute(&w, &r, &HashMap::new());
        let (x, y) = (&a.loot["a"], &a.loot["b"]);
        assert_eq!((x.attribution.as_str(), x.runs_in_window), ("split", 2));
        assert!((x.items[0].qty - 200.0).abs() < 1e-6 && (y.items[0].qty - 100.0).abs() < 1e-6);
        assert!((x.isk_loot - 20_000_000.0).abs() < 1.0);
        assert_eq!((x.isk_burned, y.isk_burned), (25_000_000.0, 25_000_000.0));
        assert!(a.owners.is_empty());
    }

    #[test]
    fn split_filaments_follow_tier() {
        let w = [win("t0", "t9", vec![ev("burn", 2, CE, 1, 25.0), ev("burn", 4, "Raging Electrical Filament", 1, 6.0)])];
        let mut r1 = run("a", "t1", "t2", 60);
        r1.filament = None;
        r1.tier = Some(4);
        let mut r2 = run("b", "t3", "t4", 60);
        r2.filament = None;
        r2.tier = None;
        let a = attribute(&w, &[r1, r2], &HashMap::new());
        assert_eq!(a.loot["a"].burned[0].name, "Raging Electrical");
        assert_eq!(a.loot["b"].burned[0].name, "Chaotic Electrical");
    }

    #[test]
    fn late_loot_goes_to_previous_run_without_loot() {
        // забег кончился в 10:58, снимок в 11:00 ещё без лута; лут пришёл в снимке 12:00
        let w = [
            win("2026-12-05T10:00:00", "2026-12-05T11:00:00", vec![ev("burn", 2, CE, 1, 25.0)]),
            win("2026-12-05T11:00:00", "2026-12-05T12:00:00", vec![ev("drop", 1, TSD, 290, 29.0)]),
        ];
        let r = [run("a", "2026-12-05T10:40:00", "2026-12-05T10:58:00", 1080)];
        let a = attribute(&w, &r, &HashMap::new());
        let l = &a.loot["a"];
        assert_eq!((l.isk_loot, l.isk_burned, l.late), (29.0, 25.0, true));
        // лут в окне без забегов, а прошлый забег уже с лутом — не привязывается (контракт и т.п.)
        let w2 = [
            win("2026-12-05T10:00:00", "2026-12-05T11:00:00", vec![ev("drop", 1, TSD, 10, 1.0)]),
            win("2026-12-05T11:00:00", "2026-12-05T12:00:00", vec![ev("drop", 1, TSD, 290, 29.0)]),
        ];
        let a = attribute(&w2, &r, &HashMap::new());
        assert_eq!(a.loot["a"].isk_loot, 1.0);
    }

    #[test]
    fn clipboard_run_is_kept_and_subtracted_from_window() {
        let w = [win("t0", "t9", vec![ev("drop", 1, TSD, 300, 30.0), ev("burn", 2, CE, 2, 50.0)])];
        let r = [run("a", "t1", "t2", 600), run("b", "t3", "t4", 600)];
        let mut c = blank("clipboard");
        c.items.push(RunLootItem { type_id: 1, name: TSD.into(), qty: 120.0, isk: Some(12.0), mutated: false });
        c.totals();
        let a = attribute(&w, &r, &HashMap::from([("a".to_string(), c)]));
        assert_eq!(a.loot["a"].attribution, "clipboard");
        assert_eq!(a.loot["a"].isk_loot, 12.0);
        assert_eq!(a.loot["a"].isk_burned, 25.0, "филамент по ESI, раз в копии его нет");
        assert_eq!(a.loot["b"].items[0].qty, 180.0);
        assert_eq!(a.loot["b"].attribution, "split");
    }

    #[test]
    fn clipboard_unconfirmed_is_confirmed_by_esi_even_a_window_later() {
        let mut c = blank("clipboard");
        c.items.push(RunLootItem { type_id: 1, name: TSD.into(), qty: 300.0, isk: Some(30.0), mutated: false });
        c.totals();
        let clip = HashMap::from([("a".to_string(), c)]);
        let r = [run("a", "t1", "t2", 600)];
        // в окне забега пришло что-то другое (не наш лут), лут по копии — окном позже
        let w = [win("t0", "t5", vec![ev("drop", 7, "Zero-Point Condensate", 10, 1.0)]), win("t5", "t9", vec![ev("drop", 1, TSD, 300, 33.0)])];
        let a = attribute(&w, &r, &clip);
        assert!(a.loot["a"].unconfirmed.is_empty(), "подтверждён следующим окном");
        assert_eq!(a.loot["a"].isk_loot, 30.0, "лут забега — по копии");
        // ESI показал только часть — остаток остаётся неподтверждённым
        let w = [win("t0", "t9", vec![ev("drop", 1, TSD, 120, 12.0)])];
        let a = attribute(&w, &r, &clip);
        assert_eq!(a.loot["a"].unconfirmed[0].qty, 180.0);
        assert!((a.loot["a"].unconfirmed[0].isk.unwrap() - 18.0).abs() < 1e-9);
        // ESI ещё не синхронизирован — всё неподтверждено
        assert_eq!(attribute(&[], &r, &clip).loot["a"].unconfirmed[0].qty, 300.0);
    }

    #[test]
    fn esi_window_one_run_burns_one_filament() {
        // за окно ушли 3 вида (два — проданы/отданы), забег один, выбран Chaotic Electrical
        let w = [win("t0", "t9", vec![ev("burn", 2, CE, 1, 25.0), ev("burn", 5, "Chaotic Dark Filament", 1, 20.0), ev("burn", 6, "Chaotic Firestorm Filament", 2, 44.0)])];
        let a = attribute(&w, &[run("a", "t1", "t2", 600)], &HashMap::new());
        let l = &a.loot["a"];
        assert_eq!((l.burned.len(), l.burned[0].name.as_str(), l.burned[0].qty, l.isk_burned), (1, "Chaotic Electrical", 1.0, 25.0));
        assert_eq!(l.attribution, "exact");
        // без выбора — по погоде из логов
        let mut r = run("b", "t1", "t2", 600);
        r.filament = None;
        r.weather = Some("Dark".into());
        let a = attribute(&w, &[r], &HashMap::new());
        assert_eq!(a.loot["b"].burned[0].name, "Chaotic Dark");
    }

    #[test]
    fn pick_burn_rules() {
        let l = ["Chaotic Dark", "Chaotic Firestorm", "Chaotic Electrical"];
        let h = |f: Option<&str>, t: Option<u8>, w: Option<&str>| BurnHint { filament: f.map(Into::into), tier: t, weather: w.map(Into::into) };
        assert_eq!(pick_burn(&l, &h(Some("Chaotic Electrical"), Some(5), None)), Some(2));
        assert_eq!(pick_burn(&l, &h(Some("Raging Gamma"), Some(5), Some("Firestorm"))), Some(1), "выбор не совпал — по погоде из логов");
        assert_eq!(pick_burn(&l, &h(None, Some(5), None)), None, "три T5 — неизвестно");
        assert_eq!(pick_burn(&l, &h(None, Some(4), None)), None);
        assert_eq!(pick_burn(&["Raging Exotic"], &h(None, None, None)), Some(0), "убыл один вид");
        assert_eq!(pick_burn(&[], &h(Some("Chaotic Electrical"), None, None)), None);
    }
}
