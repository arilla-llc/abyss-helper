//! Расход зарядов и расходников за забег и «хватит ли на следующий».
//!
//! **Что считается расходником** ([`consumable_kind`]): категория ESI 8 «Charge» (вортон-заряды /
//! Condenser Pack, патроны, ракеты, кап-бустеры, скрипты), Nanite Repair Paste (группа 916 — тоже
//! категория 8, но правило явное, по группе/названию) и бустеры (группа «Booster»). Категория/группа
//! неизвестны (тип известен только по имени) — по названию ([`consumable_kind_by_name`]). Расход по цене
//! Jita вычитается из итога забега («расходники −X», см. [`crate::cargo::run_loot_of`]).
//!
//! **Расход за забег** ([`consumption`]) — по паре копий трюма «до входа / после выхода» (та же пара,
//! что и для лута, см. [`crate::cargo::pick_pair`]): убыль каждого расходника. Рост расходника —
//! не расход: при свежей паре ([`crate::cargo::fresh_pair`], копия «до» ≤ 15 мин до входа) это лут, иначе
//! докуплено/переложено. Убыль всего остального (лут, филаменты, модули) — не расход.
//! Копия трюма не содержит заряженного в оружие; если во время забега сменили заряд, снятые
//! заряды вернулись в трюм (рост одного вида), а столько же другого ушло в оружие и осталось там —
//! это не расход: рост заряда, который по фиту забега был в оружии (не больше заряженного), вычитается
//! из убыли других зарядов. Фит неизвестен — не вычитается.
//!
//! **Статистика** ([`use_stats`]) — по (корабль или фит, тир, тип): среднее, максимум и p90 за забег
//! по забегам с парой копий (забег без убыли типа — 0). Для «Готов к заходу?» группа выбирается с
//! откатом: фит → корабль (ESI или из фита) → любой корабль этого тира → все забеги с копиями.
//!
//! **Проверка** ([`check_supply`]): нужно на забег = максимум (при ≥ [`P90_RUNS`] забегах —
//! p90 × 1.1, но не больше максимума); из него вычитается заряженное в оружие (из фита; неизвестно — не вычитается).
//! Меньше [`MIN_RUNS`] забегов с парой копий — «мало данных».

use crate::cargo::{run_end, CargoCopy};
use crate::model::{Consumable, Readiness, RunSummary, SupplyCheck, UseStat};
use crate::profit::TypeRow;
use crate::store::Store;
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Меньше забегов с парой копий — предупреждения не даём («мало данных N/3»).
pub const MIN_RUNS: u32 = 3;
/// С этого числа забегов порог — p90 × [`P90_MARGIN`], а не максимум.
pub const P90_RUNS: u32 = 5;
pub const P90_MARGIN: f64 = 1.1;

/// Группа бустеров ESI (категория 20 «Implant»).
pub const BOOSTER_GROUP: &str = "Booster";
pub const PASTE_GROUP: &str = "Nanite Repair Paste";

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "-- расход зарядов/расходников за забег по паре копий трюма (только статистика, не профит)
         CREATE TABLE IF NOT EXISTS run_consumables (
           run_id TEXT PRIMARY KEY, char_id INTEGER NOT NULL, json TEXT NOT NULL);
         -- корабль персонажа между забегами (ESI, в момент копии трюма): фит мог смениться после последнего забега
         CREATE TABLE IF NOT EXISTS ship_now (
           char_id INTEGER PRIMARY KEY, at TEXT NOT NULL, ship_type_id INTEGER NOT NULL, ship_name TEXT NOT NULL,
           ship_item_id INTEGER, fit_hash TEXT);",
    )
    .map_err(|e| e.to_string())
}

/// Вид расходника: `charge` (категория 8: заряды, ракеты, кап-бустеры, скрипты), `paste` (Nanite
/// Repair Paste), `booster`; `None` — не расходник. Тип известен только по имени (группа 0) — по названию.
pub fn consumable_kind(t: &TypeRow) -> Option<&'static str> {
    if t.group_name == PASTE_GROUP || t.name.contains("Nanite Repair Paste") {
        Some("paste")
    } else if t.category_id == crate::fit::CHARGE_CATEGORY {
        Some("charge")
    } else if t.group_name == BOOSTER_GROUP {
        Some("booster")
    } else if t.group_id == 0 {
        consumable_kind_by_name(&t.name)
    } else {
        None
    }
}

/// Расходник по одному названию (английский клиент), когда категория типа неизвестна:
/// «Nanite Repair Paste» — паста; «… Cap Booster …», «… Condenser Pack M», «… Ultra M», «… Charge M»,
/// ракеты/торпеды, «… Script» — заряды; «… Booster», «… Dose II», «… Pill …» — бустеры.
pub fn consumable_kind_by_name(name: &str) -> Option<&'static str> {
    let n = name.trim().trim_end_matches('*').trim();
    if n.contains("Blueprint") {
        return None;
    }
    if n.contains("Nanite Repair Paste") {
        return Some("paste");
    }
    if n.contains("Cap Booster") {
        return Some("charge");
    }
    let last = n.rsplit(' ').next().unwrap_or("");
    let sized = matches!(last, "S" | "M" | "L" | "XL");
    if sized && (n.contains(" Ultra ") || n.contains("Condenser Pack") || n.contains(" Charge ")) {
        return Some("charge");
    }
    const NOT_AMMO: &[&str] = &["Launcher", "Computer", "Enhancer", "Guidance", "Disruptor", "Rig", "Bay", "Battery", "Shield", "Armor", "Capacitor"];
    if ["Missile", "Rocket", "Torpedo"].iter().any(|w| n.contains(w)) && !NOT_AMMO.iter().any(|w| n.contains(w)) {
        return Some("charge");
    }
    if n.ends_with(" Script") {
        return Some("charge");
    }
    if NOT_AMMO.iter().any(|w| n.contains(w)) {
        return None;
    }
    if n.ends_with(" Booster") || n.contains(" Dose") || n.contains(" Pill") {
        return Some("booster");
    }
    None
}

/// Класс предмета копии трюма — расходник.
pub fn is_consumable_class(c: &str) -> bool {
    matches!(c, "charge" | "paste" | "booster")
}

/// Заряжено в оружие/модули по фиту: тип заряда → штук (сумма по модулям).
pub fn loaded_of(fit: &crate::model::Fit) -> HashMap<i32, i64> {
    let mut m = HashMap::new();
    for x in fit.high.iter().chain(&fit.med).chain(&fit.low) {
        if let Some(c) = &x.charge {
            *m.entry(c.type_id).or_default() += c.qty;
        }
    }
    m
}

/// Расход за забег по паре копий. `loaded` — заряжено в оружие по фиту забега (`None` — фит неизвестен).
pub fn consumption(before: &CargoCopy, after: &CargoCopy, loaded: Option<&HashMap<i32, i64>>) -> Vec<Consumable> {
    let q = |c: &CargoCopy, t: i32| c.items.iter().filter(|x| x.type_id == t).map(|x| x.qty).sum::<i64>();
    let mut all: BTreeMap<i32, (String, String)> = BTreeMap::new();
    for x in before.items.iter().chain(after.items.iter()).filter(|x| is_consumable_class(&x.class)) {
        all.entry(x.type_id).or_insert((x.name.clone(), x.class.clone()));
    }
    let mut used: Vec<Consumable> = vec![];
    // вернулось в трюм из оружия: рост заряда, который по фиту был заряжен (не больше, чем было в оружии)
    let mut pool = 0i64;
    for (t, (name, kind)) in all {
        let d = q(before, t) - q(after, t);
        if d > 0 {
            used.push(Consumable { type_id: t, name, kind, qty: d });
        } else if d < 0 && kind == "charge" {
            pool += (-d).min(loaded.and_then(|m| m.get(&t)).copied().unwrap_or(0));
        }
    }
    // смена заряда: столько же другого заряда ушло в оружие и там осталось — не расход
    used.sort_by(|a, b| b.qty.cmp(&a.qty).then(a.name.cmp(&b.name)));
    for u in used.iter_mut().filter(|u| u.kind == "charge") {
        let k = pool.min(u.qty);
        u.qty -= k;
        pool -= k;
    }
    used.retain(|u| u.qty > 0);
    used
}

fn p90(v: &[i64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    let i = ((0.9 * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1;
    s[i] as f64
}

/// Статистика расхода по группам забегов. `fit_level` — по фитам (иначе по кораблям).
/// Учитываются только забеги с записью расхода (была пара копий).
pub fn use_stats(runs: &[RunSummary], uses: &HashMap<String, Vec<Consumable>>, fit_level: bool) -> Vec<UseStat> {
    type Key = (Option<i32>, Option<String>, Option<u8>);
    let mut groups: BTreeMap<Key, (String, Vec<&Vec<Consumable>>)> = BTreeMap::new();
    for r in runs {
        let Some(u) = uses.get(&r.id) else { continue };
        if fit_level && r.fit_hash.is_none() {
            continue;
        }
        let k = (r.ship_type_id, if fit_level { r.fit_hash.clone() } else { None }, r.tier);
        let e = groups.entry(k).or_insert_with(|| (r.ship_name.clone().unwrap_or_else(|| "Неизвестно".into()), vec![]));
        e.1.push(u);
    }
    let mut out = vec![];
    for ((ship_type_id, fit_hash, tier), (ship, list)) in groups {
        let n = list.len();
        let mut types: BTreeMap<i32, (String, String)> = BTreeMap::new();
        for u in &list {
            for c in u.iter() {
                types.entry(c.type_id).or_insert((c.name.clone(), c.kind.clone()));
            }
        }
        for (t, (name, kind)) in types {
            let v: Vec<i64> = list.iter().map(|u| u.iter().filter(|c| c.type_id == t).map(|c| c.qty).sum()).collect();
            out.push(UseStat {
                ship_type_id,
                ship: ship.clone(),
                fit_hash: fit_hash.clone(),
                tier,
                type_id: t,
                name,
                kind,
                runs: n as u32,
                avg: v.iter().sum::<i64>() as f64 / n as f64,
                max: *v.iter().max().unwrap_or(&0),
                p90: p90(&v),
            });
        }
    }
    out.sort_by(|a, b| a.ship.cmp(&b.ship).then(b.tier.cmp(&a.tier)).then(b.avg.total_cmp(&a.avg)));
    out
}

/// Хватит ли расходника на забег. `have` — в трюме сейчас (`None` — неизвестно), `loaded` — заряжено в
/// оружие по фиту (`None` — неизвестно, не вычитается).
pub fn check_supply(s: &UseStat, have: Option<i64>, loaded: Option<i64>) -> SupplyCheck {
    // запас 10 % к p90, но не больше, чем когда-либо тратил (иначе 1 бустер за забег → «нужно 2»)
    let need = if s.runs >= P90_RUNS { (s.p90 * P90_MARGIN).min(s.max as f64) } else { s.max as f64 };
    // в оружие заряжаются только заряды и паста; бустеры — нет
    let loaded = if s.kind == "booster" { Some(0) } else { loaded };
    let need_cargo = (need - loaded.unwrap_or(0) as f64).max(0.0);
    let status = if s.runs < MIN_RUNS {
        "few"
    } else {
        match have {
            None => "unknown",
            Some(m) if (m as f64) < need_cargo => "short",
            Some(_) => "ok",
        }
    };
    SupplyCheck {
        type_id: s.type_id,
        name: s.name.clone(),
        kind: s.kind.clone(),
        status: status.into(),
        runs: s.runs,
        avg: s.avg,
        max: s.max,
        p90: s.p90,
        need: need_cargo.ceil() as i64,
        have,
        loaded: if s.kind == "booster" { None } else { loaded },
    }
}

/// Самое критичное предупреждение: наибольшая доля нехватки.
pub fn worst(v: &[SupplyCheck]) -> Option<SupplyCheck> {
    v.iter()
        .filter(|c| c.status == "short")
        .max_by(|a, b| {
            let f = |c: &SupplyCheck| (c.need - c.have.unwrap_or(0)) as f64 / c.need.max(1) as f64;
            f(a).total_cmp(&f(b))
        })
        .cloned()
}

struct ShipNow {
    type_id: i32,
    name: String,
    item_id: Option<u64>,
    fit_hash: Option<String>,
}

impl Store {
    pub fn save_run_consumables(&self, char_id: u64, run_id: &str, v: &[Consumable]) -> Result<(), String> {
        let j = serde_json::to_string(v).map_err(|x| x.to_string())?;
        self.db
            .execute("INSERT OR REPLACE INTO run_consumables(run_id,char_id,json) VALUES(?1,?2,?3)", params![run_id, char_id as i64, j])
            .map(|_| ())
            .map_err(|x| x.to_string())
    }

    /// Расход по забегам (только забеги с парой копий трюма).
    pub fn run_consumables(&self) -> HashMap<String, Vec<Consumable>> {
        let Ok(mut st) = self.db.prepare("SELECT run_id, json FROM run_consumables") else { return HashMap::new() };
        st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map(|it| it.flatten().filter_map(|(id, j)| Some((id, serde_json::from_str(&j).ok()?))).collect())
            .unwrap_or_default()
    }

    pub fn run_consumables_of(&self, run_id: &str) -> Option<Vec<Consumable>> {
        let j: String = self.db.query_row("SELECT json FROM run_consumables WHERE run_id=?1", [run_id], |r| r.get(0)).ok()?;
        serde_json::from_str(&j).ok()
    }

    /// Расход по паре копий забега: заряженное по фиту забега учитывается при смене заряда.
    /// `None` — копии прежних версий без расходников (расход неизвестен).
    /// Заряжено в оружие по фиту забега (фит неизвестен — пусто).
    pub(crate) fn loaded_of_run(&self, run: &RunSummary) -> HashMap<i32, i64> {
        run.fit_hash.as_deref().and_then(|h| self.fit(h)).map(|f| loaded_of(&f)).unwrap_or_default()
    }

    pub(crate) fn record_consumption(&self, char_id: u64, run: &RunSummary, before: &CargoCopy, after: &CargoCopy) -> Result<Option<Vec<Consumable>>, String> {
        if !before.consumables || !after.consumables {
            return Ok(None);
        }
        let loaded = run.fit_hash.as_deref().and_then(|h| self.fit(h)).map(|f| loaded_of(&f));
        let used = consumption(before, after, loaded.as_ref());
        self.save_run_consumables(char_id, &run.id, &used)?;
        Ok(Some(used))
    }

    /// Запомнить, на чём персонаж сидит сейчас (`at` — UTC ISO).
    pub fn set_ship_now(&self, char_id: u64, at: &str, ship_type_id: i32, ship_name: &str, fit: &crate::model::RunFit) -> Result<(), String> {
        // фит по устаревшему снимку ассетов — не тот, что на корабле: только корпус
        let hash = fit.fit_hash.as_ref().filter(|_| !fit.fit_stale);
        self.db
            .execute(
                "INSERT OR REPLACE INTO ship_now(char_id,at,ship_type_id,ship_name,ship_item_id,fit_hash) VALUES(?1,?2,?3,?4,?5,?6)",
                params![char_id as i64, at, ship_type_id, ship_name, fit.ship_item_id.map(|x| x as i64), hash],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Корабль, на который персонаж пересел после `since` (конец последнего забега).
    fn ship_now(&self, char_id: u64, since: Option<&str>) -> Option<ShipNow> {
        self.db
            .query_row(
                "SELECT ship_type_id, ship_name, ship_item_id, fit_hash FROM ship_now WHERE char_id=?1 AND at>=?2",
                params![char_id as i64, since.unwrap_or("")],
                |r| Ok(ShipNow { type_id: r.get(0)?, name: r.get(1)?, item_id: r.get::<_, Option<i64>>(2)?.map(|x| x as u64), fit_hash: r.get(3)? }),
            )
            .ok()
    }

    /// Чек-лист «Готов к заходу?» персонажа между забегами.
    /// `filament` — «сейчас жгу» (тир, погода); тир для статистики — он, иначе тир последнего забега.
    pub fn readiness(&self, char_id: u64, last: Option<&RunSummary>, filament: Option<(u8, String)>) -> Readiness {
        let end = last.map(run_end);
        let copy = self.cargo_copies(char_id, "").pop();
        let cargo_ok = copy.as_ref().is_some_and(|c| end.as_deref().is_none_or(|e| c.at.as_str() > e));
        // после последнего забега пересели на другой корабль/фит — смотрим на него, а не на прошлый забег
        let now_ship = self.ship_now(char_id, end.as_deref());
        // фит известен точно, только если снят с корабля уже после забега
        let fit_sure = now_ship.as_ref().is_some_and(|s| s.fit_hash.is_some());
        let hash_now = match &now_ship {
            // тот же корабль, свежего фита ещё нет — фит прошлого забега (не точно)
            Some(s) if s.fit_hash.is_none() && s.item_id.is_some() && s.item_id == last.and_then(|l| l.ship_item_id) => last.and_then(|l| l.fit_hash.clone()),
            Some(s) => s.fit_hash.clone(),
            None => last.and_then(|l| l.fit_hash.clone()),
        };
        let fit_now = hash_now.as_deref().and_then(|h| self.fit(h));
        let mut r = Readiness {
            cargo_copy_at: copy.as_ref().map(|c| c.at.clone()),
            cargo_ok,
            // корабль: из ESI (`/ship/`), иначе из фита забега
            ship_type_id: now_ship.as_ref().map(|s| s.type_id).or(last.and_then(|l| l.ship_type_id)).or(fit_now.as_ref().map(|f| f.ship_type_id)),
            ship_name: now_ship.as_ref().map(|s| s.name.clone()).or(last.and_then(|l| l.ship_name.clone())).or(fit_now.as_ref().map(|f| f.ship_name.clone())),
            fit_hash: hash_now,
            tier: filament.as_ref().map(|f| f.0).or(last.and_then(|l| l.tier)),
            ..Default::default()
        };
        let snap = self.load_snapshot(char_id);
        // филамент: выбранный + сколько таких в трюме (копия) или в ассетах (ESI)
        if let Some((tier, weather)) = &filament {
            let label = crate::tiers::filament_label(*tier, Some(weather));
            r.filament = Some(label.clone());
            let is_it = |name: &str| crate::run_loot::burn_label(name) == label;
            if let Some(c) = copy.as_ref().filter(|_| cargo_ok) {
                r.filament_qty = Some(c.items.iter().filter(|i| i.class == "filament" && is_it(&i.name)).map(|i| i.qty).sum());
                r.filament_src = Some("copy".into());
            } else if let Some(s) = &snap {
                r.filament_qty =
                    Some(s.counts.iter().filter(|(t, _)| self.type_row(**t).is_some_and(|row| is_it(&row.name))).map(|(_, n)| *n).sum());
                r.filament_src = Some("esi".into());
                r.filament_at = Some(s.taken_at.clone());
            }
        }
        // сколько расходников есть: свежая копия трюма (с расходниками) → ESI-ассеты корабля
        let ship_item = match &now_ship {
            Some(s) => s.item_id,
            None => last.and_then(|l| l.ship_item_id),
        };
        let have: Option<HashMap<i32, i64>> = if let Some(c) = copy.as_ref().filter(|c| cargo_ok && c.consumables) {
            r.supply_src = Some("copy".into());
            r.supply_at = Some(c.at.clone());
            let mut m = HashMap::new();
            for i in c.items.iter().filter(|i| is_consumable_class(&i.class)) {
                *m.entry(i.type_id).or_default() += i.qty;
            }
            Some(m)
        } else if let (Some(s), Some(ship)) = (&snap, ship_item) {
            r.supply_src = Some("esi".into());
            r.supply_at = Some(s.taken_at.clone());
            let mut m = HashMap::new();
            for i in s.ship_items.iter().filter(|i| i.location_id == ship && i.flag == "Cargo") {
                *m.entry(i.type_id).or_default() += i.qty;
            }
            Some(m)
        } else {
            None
        };
        let loaded = fit_now.as_ref().map(loaded_of);

        let runs = self.all_runs(None);
        let uses = self.run_consumables();
        // диагностика: забеги персонажа за 7 дней и сколько из них с парой копий (записан расход)
        let week = (chrono::Utc::now().naive_utc() - chrono::Duration::days(7)).format("%Y-%m-%dT%H:%M:%S").to_string();
        let mine7: Vec<&RunSummary> = runs.iter().filter(|x| x.char_id == char_id && x.started_at >= week).collect();
        r.runs_7d = mine7.len() as u32;
        r.copy_runs_7d = mine7.iter().filter(|x| uses.contains_key(&x.id)).count() as u32;

        // статистика с откатом: фит → корабль этого тира → корабль любого тира. Расход других кораблей — только когда
        // корабль неизвестен: патроны от чужого фита не советуем
        let tier = r.tier;
        let ship = r.ship_type_id;
        let fit_of = |x: &RunSummary| x.fit_hash.clone();
        let ship_of = |x: &RunSummary| x.ship_type_id.or_else(|| x.fit_hash.as_deref().and_then(|h| self.fit(h)).map(|f| f.ship_type_id));
        let with_uses: Vec<&RunSummary> = runs.iter().filter(|x| uses.contains_key(&x.id)).collect();
        type Level<'a> = (&'static str, String, Box<dyn Fn(&RunSummary) -> bool + 'a>);
        let mut levels: Vec<Level> = vec![];
        if let Some(h) = r.fit_hash.clone() {
            let tl = tier;
            levels.push(("fit", format!("фит {}", crate::fit::short(&h)), Box::new(move |x: &RunSummary| fit_of(x).as_deref() == Some(h.as_str()) && (tl.is_none() || x.tier == tl))));
        }
        if let Some(s) = ship {
            let name = r.ship_name.clone().unwrap_or_else(|| "корабль".into());
            let tl = tier;
            levels.push(("ship", name, Box::new(move |x: &RunSummary| ship_of(x) == Some(s) && (tl.is_none() || x.tier == tl))));
        }
        if let (Some(s), Some(_)) = (ship, tier) {
            let name = r.ship_name.clone().unwrap_or_else(|| "корабль".into());
            levels.push(("ship", name, Box::new(move |x: &RunSummary| ship_of(x) == Some(s))));
        }
        if let Some(t) = tier.filter(|_| ship.is_none()) {
            levels.push(("any_ship", format!("любой корабль · T{t}"), Box::new(move |x: &RunSummary| x.tier == Some(t))));
        }
        if ship.is_none() {
            levels.push(("any", "все забеги".into(), Box::new(|_: &RunSummary| true)));
        }
        let mut best: Option<(usize, Vec<RunSummary>)> = None;
        for (i, (_, _, f)) in levels.iter().enumerate() {
            let rs: Vec<RunSummary> = with_uses.iter().filter(|x| f(x)).map(|x| (*x).clone()).collect();
            let enough = rs.len() as u32 >= MIN_RUNS;
            if best.as_ref().is_none_or(|b| rs.len() > b.1.len()) || enough {
                best = Some((i, rs));
            }
            if enough {
                break;
            }
        }
        let Some((li, rs)) = best.filter(|b| !b.1.is_empty()) else { return r };
        r.supply_group = Some(levels[li].0.into());
        r.supply_group_label = Some(levels[li].1.clone());
        // одна группа: ключи статистики приводим к общему (корабль/фит/тир группы)
        let rs: Vec<RunSummary> = rs
            .into_iter()
            .map(|x| RunSummary { tier, ship_type_id: ship, ship_name: r.ship_name.clone(), fit_hash: None, ..x })
            .collect();
        let stats = use_stats(&rs, &uses, false);
        r.supply_runs = rs.len() as u32;
        // заряженное в оружие — по фиту последнего забега; при группе «любой корабль» тоже он (сейчас летим на нём)
        // фит точно не известен (или статистика не по нему), а в трюме лежат другие заряды — значит, и оружие другое: зарядов, которых
        // в трюме нет вовсе, не просим (паста и бустеры от оружия не зависят)
        let known: HashSet<i32> = stats.iter().map(|s| s.type_id).collect();
        let other_ammo = !(fit_sure && levels[li].0 == "fit")
            && have.as_ref().is_some_and(|m| {
                m.keys().any(|t| !known.contains(t) && self.type_row(*t).is_some_and(|row| consumable_kind(&row) == Some("charge")))
            });
        let foreign = |s: &UseStat| {
            other_ammo
                && s.kind == "charge"
                && have.as_ref().is_some_and(|m| m.get(&s.type_id).copied().unwrap_or(0) == 0)
                && loaded.as_ref().is_none_or(|m| !m.contains_key(&s.type_id))
        };
        r.supplies = stats
            .iter()
            .filter(|s| s.max > 0 && !foreign(s))
            .map(|s| {
                let l = loaded.as_ref().map(|m| m.get(&s.type_id).copied().unwrap_or(0));
                check_supply(s, have.as_ref().map(|m| m.get(&s.type_id).copied().unwrap_or(0)), l)
            })
            .collect();
        r.supplies.sort_by(|a, b| (b.status == "short").cmp(&(a.status == "short")).then(b.avg.total_cmp(&a.avg)));
        r.warning = worst(&r.supplies);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cargo::{parse_inventory, CargoCopy};

    fn types() -> HashMap<String, TypeRow> {
        let t = |id, name: &str, group: &str, cat| TypeRow { type_id: id, name: name.into(), group_id: 1, group_name: group.into(), category_id: cat };
        HashMap::from([
            ("Triglavian Survey Database".into(), t(48121, "Triglavian Survey Database", "Triglavian Data", 17)),
            ("Chaotic Electrical Filament".into(), t(56133, "Chaotic Electrical Filament", "Abyssal Filaments", 17)),
            ("Nanite Repair Paste".into(), t(28668, "Nanite Repair Paste", "Nanite Repair Paste", 8)),
            ("BlastShot Condenser Pack M".into(), t(62290, "BlastShot Condenser Pack M", "Advanced Vorton Projector Charge", 8)),
            ("ElectroPunch Ultra M".into(), t(62291, "ElectroPunch Ultra M", "Vorton Projector Charge", 8)),
            ("Navy Cap Booster 400".into(), t(32014, "Navy Cap Booster 400", "Capacitor Booster Charge", 8)),
            ("Agency 'Hardshell' TB5 Dose II".into(), t(46002, "Agency 'Hardshell' TB5 Dose II", "Booster", 20)),
            ("Stasis Webifier II".into(), t(527, "Stasis Webifier II", "Stasis Web", 7)),
        ])
    }
    fn copy(at: &str, txt: &str) -> CargoCopy {
        CargoCopy::build(at, &parse_inventory(txt).unwrap(), &types())
    }

    #[test]
    fn kinds() {
        let ty = types();
        assert_eq!(consumable_kind(&ty["Nanite Repair Paste"]), Some("paste"));
        // паста — по группе/названию, даже если категория в справочнике другая
        let p17 = TypeRow { category_id: 17, ..ty["Nanite Repair Paste"].clone() };
        assert_eq!(consumable_kind(&p17), Some("paste"));
        assert_eq!(consumable_kind(&ty["BlastShot Condenser Pack M"]), Some("charge"));
        assert_eq!(consumable_kind(&ty["Navy Cap Booster 400"]), Some("charge"));
        assert_eq!(consumable_kind(&ty["Agency 'Hardshell' TB5 Dose II"]), Some("booster"));
        assert_eq!(consumable_kind(&ty["Stasis Webifier II"]), None);
        assert_eq!(consumable_kind(&ty["Triglavian Survey Database"]), None);
    }

    #[test]
    fn consumption_by_pair_of_copies() {
        let b = copy("2026-12-05T10:00:00", "BlastShot Condenser Pack M\t900\nNanite Repair Paste\t300\nAgency 'Hardshell' TB5 Dose II\t3\nTriglavian Survey Database\t500\nChaotic Electrical Filament\t3\nStasis Webifier II\t1\nNavy Cap Booster 400\t10");
        let a = copy("2026-12-05T10:22:00", "BlastShot Condenser Pack M\t640\nNanite Repair Paste\t260\nAgency 'Hardshell' TB5 Dose II\t2\nTriglavian Survey Database\t120\nChaotic Electrical Filament\t2\nNavy Cap Booster 400\t30");
        assert!(b.consumables && a.consumables);
        let u = consumption(&b, &a, None);
        let q = |n: &str| u.iter().find(|c| c.name == n).map(|c| c.qty);
        assert_eq!(q("BlastShot Condenser Pack M"), Some(260));
        assert_eq!(q("Nanite Repair Paste"), Some(40));
        assert_eq!(q("Agency 'Hardshell' TB5 Dose II"), Some(1), "бустеры считаются");
        // переложенное: убыль лута, филаментов и модулей — не расход; рост кап-бустеров (докупил) — тоже
        assert_eq!(q("Triglavian Survey Database"), None);
        assert_eq!(q("Chaotic Electrical Filament"), None);
        assert_eq!(q("Stasis Webifier II"), None);
        assert_eq!(q("Navy Cap Booster 400"), None);
        assert_eq!(u.len(), 3);
        // лут по той же паре копий расходники не задевают
        let l = crate::cargo::run_loot_of(&b, &a, &HashMap::new(), &Default::default(), Some(&u), None);
        assert!(l.items.is_empty() && l.burned.len() == 1, "{l:?}");
        assert_eq!(l.supplies.len(), 3, "расходники — отдельной строкой");
    }

    /// Заряженное в оружие в копии трюма не видно: сменили заряд — снятые вернулись в трюм (рост),
    /// новые ушли в оружие и там остались. Это не расход.
    #[test]
    fn loaded_in_slots_is_not_false_consumption() {
        let b = copy("2026-12-05T10:00:00", "BlastShot Condenser Pack M\t1000\nElectroPunch Ultra M\t1000");
        let loaded = HashMap::from([(62291, 80i64)]); // по фиту: 4 орудия × 20 ElectroPunch
        // в оружии был ElectroPunch, в конце зарядили BlastShot: 80 ElectroPunch вернулись в трюм,
        // 80 BlastShot ушли в оружие — ни то, ни другое не выстрелено
        let a2 = copy("2026-12-05T10:22:00", "BlastShot Condenser Pack M\t920\nElectroPunch Ultra M\t1080");
        assert_eq!(consumption(&b, &a2, None)[0].qty, 80, "фит неизвестен — не вычитаем");
        let u2 = consumption(&b, &a2, Some(&loaded));
        assert!(u2.is_empty(), "смена заряда без стрельбы — расхода нет: {u2:?}");
        // смена заряда + стрельба: BlastShot −480, ElectroPunch +80 вернулись → расход BlastShot 400
        let a3 = copy("2026-12-05T10:22:00", "BlastShot Condenser Pack M\t520\nElectroPunch Ultra M\t1080");
        let u3 = consumption(&b, &a3, Some(&loaded));
        assert_eq!(u3.iter().map(|c| (c.name.as_str(), c.qty)).collect::<Vec<_>>(), vec![("BlastShot Condenser Pack M", 400)]);
        // в оружии было не больше, чем по фиту: вернулось 200 (докупил/переложил), вычитаем только 80
        let a4 = copy("2026-12-05T10:22:00", "BlastShot Condenser Pack M\t520\nElectroPunch Ultra M\t1200");
        let u4 = consumption(&b, &a4, Some(&loaded));
        assert_eq!(u4[0].qty, 400);
        // паста и бустеры смену заряда не компенсируют
        let b5 = copy("2026-12-05T10:00:00", "Nanite Repair Paste\t100\nElectroPunch Ultra M\t1000");
        let a5 = copy("2026-12-05T10:22:00", "Nanite Repair Paste\t60\nElectroPunch Ultra M\t1080");
        assert_eq!(consumption(&b5, &a5, Some(&loaded))[0].qty, 40);
        // старые копии (без расходников) расход не дают
        let mut old = b.clone();
        old.consumables = false;
        let s = Store::memory().unwrap();
        let r = run("r1", 1, None);
        s.record_consumption(1, &r, &old, &a2).unwrap();
        assert!(s.run_consumables().is_empty());
    }

    fn run(id: &str, ship: i32, tier: Option<u8>) -> RunSummary {
        let mut r: RunSummary = serde_json::from_value(serde_json::json!({
            "id": id, "char_id": 1, "char_name": "x", "started_at": "2026-12-05T10:00:00", "ended_at": "2026-12-05T10:18:00", "duration_s": 1080,
            "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap();
        r.ship_type_id = Some(ship);
        r.ship_name = Some("Gila".into());
        r.tier = tier;
        r
    }
    fn uses(v: &[i64]) -> (Vec<RunSummary>, HashMap<String, Vec<Consumable>>) {
        let runs: Vec<RunSummary> = (0..v.len()).map(|i| run(&format!("r{i}"), 17715, Some(5))).collect();
        let m = v
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let list = if *q > 0 { vec![Consumable { type_id: 62290, name: "BlastShot Condenser Pack M".into(), kind: "charge".into(), qty: *q }] } else { vec![] };
                (format!("r{i}"), list)
            })
            .collect();
        (runs, m)
    }

    #[test]
    fn stats_avg_max_p90() {
        let (runs, m) = uses(&[100, 200, 300, 400, 500, 600, 700, 800, 900, 0]);
        let s = use_stats(&runs, &m, false);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].runs, s[0].max), (10, 900));
        assert_eq!(s[0].avg, 450.0, "забег без расхода — 0, тоже в среднем");
        assert_eq!(s[0].p90, 800.0);
        // другой тир — отдельная группа; забеги без пары копий не считаются
        let mut runs2 = runs.clone();
        runs2.push(run("x", 17715, Some(4)));
        runs2.push(run("nopair", 17715, Some(5)));
        let mut m2 = m.clone();
        m2.insert("x".into(), vec![Consumable { type_id: 62290, name: "BlastShot Condenser Pack M".into(), kind: "charge".into(), qty: 50 }]);
        let s2 = use_stats(&runs2, &m2, false);
        assert_eq!(s2.len(), 2);
        assert_eq!(s2.iter().find(|x| x.tier == Some(5)).unwrap().runs, 10);
        assert_eq!(s2.iter().find(|x| x.tier == Some(4)).unwrap().max, 50);
        assert_eq!(p90(&[5]), 5.0);
        assert_eq!(p90(&[1, 2, 3, 4, 5]), 5.0);
    }

    #[test]
    fn warning_rule() {
        // мало данных: 2 забега
        let (runs, m) = uses(&[300, 500]);
        let s = &use_stats(&runs, &m, false)[0];
        let c = check_supply(s, Some(10), None);
        assert_eq!((c.status.as_str(), c.runs), ("few", 2));
        // 3 забега: порог — максимум 500
        let (runs, m) = uses(&[300, 500, 400]);
        let s = &use_stats(&runs, &m, false)[0];
        assert_eq!(check_supply(s, Some(500), None).status, "ok", "хватает");
        let c = check_supply(s, Some(320), None);
        assert_eq!((c.status.as_str(), c.need, c.have), ("short", 500, Some(320)), "не хватает");
        assert_eq!(check_supply(s, None, None).status, "unknown");
        // вычет заряженного в оружие: 500 − 200 в слотах = 300 нужно в трюме
        let c = check_supply(s, Some(320), Some(200));
        assert_eq!((c.status.as_str(), c.need, c.loaded), ("ok", 300, Some(200)));
        // ≥ 5 забегов: p90 × 1.1, а не редкий выброс-максимум
        let (runs, m) = uses(&[300, 310, 290, 305, 295, 300, 1500, 300, 310, 300]);
        let s = &use_stats(&runs, &m, false)[0];
        assert_eq!(s.max, 1500);
        let c = check_supply(s, Some(400), None);
        assert_eq!((c.status.as_str(), c.need), ("ok", 341), "p90 310 × 1.1");
        assert_eq!(check_supply(s, Some(300), None).status, "short");
        // ровно 1 за забег (бустер): p90 × 1.1 не превращается в «нужно 2»
        let (runs1, m1) = uses(&[1, 1, 1, 1, 1, 1]);
        let one = &use_stats(&runs1, &m1, false)[0];
        assert_eq!(check_supply(one, Some(1), None).status, "ok");
        assert_eq!(check_supply(one, Some(0), None).status, "short");
        // бустер: в оружие не заряжается — заряженное не вычитается
        let b = UseStat { kind: "booster".into(), ..s.clone() };
        assert_eq!(check_supply(&b, Some(300), Some(200)).loaded, None);
        // самое критичное — с наибольшей долей нехватки
        let w = worst(&[check_supply(s, Some(300), None), check_supply(&UseStat { name: "Paste".into(), ..s.clone() }, Some(10), None)]).unwrap();
        assert_eq!(w.name, "Paste");
    }

    /// Копия «после выхода» → лут забега и расход по той же паре; расход по Jita вычитается из итога забега.
    #[test]
    fn cargo_copy_records_consumption_and_subtracts_it() {
        let s = Store::memory().unwrap();
        s.upsert_run(&run("a", 17715, Some(5)), false).unwrap();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0), (62290, 1_000.0)]);
        s.process_cargo_copy(1, "x", copy("2026-12-05T09:58:00", "BlastShot Condenser Pack M\t900\nTriglavian Survey Database\t100\nChaotic Electrical Filament\t2"), false, &price).unwrap();
        let o = s
            .process_cargo_copy(1, "x", copy("2026-12-05T10:20:00", "BlastShot Condenser Pack M\t600\nTriglavian Survey Database\t200\nChaotic Electrical Filament\t1"), false, &price)
            .unwrap();
        assert_eq!((o.kind.as_str(), o.isk_net), ("run", 10_000_000.0 - 25_000_000.0 - 300_000.0), "расходники −300 × 1000");
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        assert_eq!(v[0].consumables.as_ref().unwrap().iter().map(|c| (c.name.as_str(), c.qty)).collect::<Vec<_>>(), vec![("BlastShot Condenser Pack M", 300)]);
        let st = s.stats(None, None);
        assert_eq!(st.by_consumable.len(), 1);
        assert_eq!((st.by_consumable[0].runs, st.by_consumable[0].max), (1, 300));
    }

    #[test]
    fn readiness_from_copy_and_esi() {
        let s = Store::memory().unwrap();
        // 3 забега Gila T5 с парой копий: тратили 300/500/400 BlastShot
        for (i, q) in [300, 500, 400].iter().enumerate() {
            let mut r = run(&format!("r{i}"), 17715, Some(5));
            r.ship_item_id = Some(777);
            s.upsert_run(&RunSummary { started_at: format!("2026-12-05T1{i}:00:00"), ended_at: Some(format!("2026-12-05T1{i}:18:00")), ..r }, false).unwrap();
            s.save_run_consumables(1, &format!("r{i}"), &[Consumable { type_id: 62290, name: "BlastShot Condenser Pack M".into(), kind: "charge".into(), qty: *q }]).unwrap();
        }
        let last = s.all_runs(Some(1)).pop().unwrap();
        assert_eq!(last.id, "r2");
        // копии после последнего забега нет — трюм ✗, данных о трюме нет
        let r = s.readiness(1, Some(&last), Some((5, "Electrical".into())));
        assert!(!r.cargo_ok);
        assert_eq!(r.filament.as_deref(), Some("Chaotic Electrical"));
        assert_eq!(r.supply_runs, 3);
        assert_eq!(r.supplies[0].status, "unknown");
        // ESI: в трюме корабля по снимку ассетов 600 — хватает; 1 филамент на складе
        let snap = crate::profit::AssetSnapshot {
            taken_at: "2026-12-05T12:10:00".into(),
            ship_items: vec![
                crate::profit::ShipItem { item_id: 1, type_id: 62290, location_id: 777, flag: "Cargo".into(), qty: 600, singleton: false },
                crate::profit::ShipItem { item_id: 2, type_id: 62290, location_id: 777, flag: "HiSlot0".into(), qty: 40, singleton: false },
            ],
            ..Default::default()
        };
        s.save_snapshot(1, &snap).unwrap();
        let r = s.readiness(1, Some(&last), Some((5, "Electrical".into())));
        assert_eq!((r.supply_src.as_deref(), r.supply_at.as_deref()), (Some("esi"), Some("2026-12-05T12:10:00")));
        assert_eq!((r.supplies[0].status.as_str(), r.supplies[0].have), ("ok", Some(600)), "в слоте — не трюм");
        assert!(r.warning.is_none());
        // свежая копия: 320 BlastShot и 2 филамента → ⚠ не хватит (максимум 500)
        s.save_cargo_copy(1, &copy("2026-12-05T12:25:00", "BlastShot Condenser Pack M\t320\nChaotic Electrical Filament\t2")).unwrap();
        let r = s.readiness(1, Some(&last), Some((5, "Electrical".into())));
        assert!(r.cargo_ok);
        assert_eq!((r.filament_qty, r.filament_src.as_deref()), (Some(2), Some("copy")));
        assert_eq!(r.supply_src.as_deref(), Some("copy"));
        let w = r.warning.expect("предупреждение");
        assert_eq!((w.name.as_str(), w.need, w.have), ("BlastShot Condenser Pack M", 500, Some(320)));
        assert_eq!((r.supply_group.as_deref(), r.supply_runs), (Some("ship"), 3));
        // другой тир — по нему данных нет: тот же корабль в любом тире (но не другие корабли)
        let r = s.readiness(1, Some(&last), Some((4, "Electrical".into())));
        assert_eq!((r.supply_group.as_deref(), r.supply_group_label.as_deref(), r.supply_runs), (Some("ship"), Some("Gila"), 3));
        // пересели на другой корабль: патронов прошлого не просим
        let nergal = crate::model::RunFit { ship_item_id: Some(888), fit_hash: None, fit_stale: true };
        s.set_ship_now(1, "2026-12-05T12:26:00", 52250, "Nergal", &nergal).unwrap();
        let r = s.readiness(1, Some(&last), Some((5, "Electrical".into())));
        assert_eq!((r.ship_name.as_deref(), r.supplies.len(), r.supply_runs), (Some("Nergal"), 0, 0));
        assert!(r.warning.is_none());
        // запись о корабле старше последнего забега не действует
        s.set_ship_now(1, "2026-12-05T11:00:00", 52250, "Nergal", &nergal).unwrap();
        assert!(s.readiness(1, Some(&last), Some((5, "Electrical".into()))).warning.is_some());
    }

    /// Тот же корабль, но другое оружие: в трюме чужие для статистики заряды, прежних нет — о прежних молчим.
    /// Прежние просто кончились (других зарядов нет) — предупреждаем.
    #[test]
    fn other_ammo_in_cargo_means_other_fit() {
        let s = Store::memory().unwrap();
        for i in 0..3 {
            let r = run(&format!("r{i}"), 17715, Some(5));
            s.upsert_run(&RunSummary { started_at: format!("2026-12-05T1{i}:00:00"), ended_at: Some(format!("2026-12-05T1{i}:18:00")), ..r }, false).unwrap();
            let used = |t: i32, n: &str, k: &str, q| Consumable { type_id: t, name: n.into(), kind: k.into(), qty: q };
            s.save_run_consumables(1, &format!("r{i}"), &[used(62290, "BlastShot Condenser Pack M", "charge", 400), used(28668, "Nanite Repair Paste", "paste", 50)]).unwrap();
        }
        types().values().for_each(|t| s.save_type(t).unwrap());
        let last = s.all_runs(Some(1)).pop().unwrap();
        let names = |r: &Readiness| r.supplies.iter().filter(|c| c.status == "short").map(|c| c.name.clone()).collect::<Vec<_>>();
        s.save_cargo_copy(1, &copy("2026-12-05T12:25:00", "ElectroPunch Ultra M\t2000")).unwrap();
        assert_eq!(names(&s.readiness(1, Some(&last), None)), vec!["Nanite Repair Paste"], "паста нужна на любом фите");
        s.save_cargo_copy(1, &copy("2026-12-05T12:26:00", "Triglavian Survey Database\t1")).unwrap();
        assert_eq!(names(&s.readiness(1, Some(&last), None)).len(), 2, "заряды кончились — предупредить");
    }

    fn mk_run(id: &str, start: &str, end: &str) -> RunSummary {
        serde_json::from_value(serde_json::json!({
            "id": id, "char_id": 1, "char_name": "x", "started_at": start, "ended_at": end, "duration_s": crate::cargo::secs_pub(start, end),
            "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap()
    }

    /// 0.5.1: копия «до» снята ≤ 15 мин до входа, «после» — ≤ 5 мин после выхода, между ними только этот
    /// забег — перезарядиться было негде: рост зарядов/пасты/бустеров — лут (по Jita). Убыль — по-прежнему расход.
    #[test]
    fn fresh_copy_before_consumables_growth_is_loot() {
        let s = Store::memory().unwrap();
        let ty = types();
        let r = mk_run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        s.upsert_run(&r, false).unwrap();
        let price = |_: &[i32]| HashMap::from([(62290, 1_000.0), (28668, 30_000.0), (32014, 50_000.0), (48121, 100_000.0)]);
        let b = CargoCopy::build("2026-12-05T09:50:00", &parse_inventory("BlastShot Condenser Pack M\t900\nNanite Repair Paste\t300\nNavy Cap Booster 400\t10").unwrap(), &ty);
        s.process_cargo_copy(1, "x", b, false, &price).unwrap();
        // выпало: 200 BlastShot, 20 Navy Cap Booster; паста потрачена (−40)
        let a = CargoCopy::build("2026-12-05T10:21:00", &parse_inventory("BlastShot Condenser Pack M\t1100\nNanite Repair Paste\t260\nNavy Cap Booster 400\t30\nTriglavian Survey Database\t10").unwrap(), &ty);
        let o = s.process_cargo_copy(1, "x", a, false, &price).unwrap();
        assert_eq!((o.kind.as_str(), o.paired), ("run", true));
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert!(l.fresh, "копия «до» за 10 мин до входа — свежая пара");
        let q = |n: &str| l.items.iter().find(|i| i.name == n).map(|i| (i.qty, i.isk));
        assert_eq!(q("BlastShot Condenser Pack M"), Some((200.0, Some(200_000.0))), "рост зарядов — лут по Jita");
        assert_eq!(q("Navy Cap Booster 400"), Some((20.0, Some(1_000_000.0))));
        assert_eq!(q("Triglavian Survey Database"), Some((10.0, Some(1_000_000.0))));
        assert_eq!(q("Nanite Repair Paste"), None, "убыль — не лут");
        assert_eq!(l.isk_loot, 2_200_000.0);
        assert_eq!(l.supplies.iter().map(|x| (x.name.as_str(), x.qty)).collect::<Vec<_>>(), vec![("Nanite Repair Paste", 40)], "убыль — расходники −X");
        assert_eq!(l.isk_supplies, 1_200_000.0);
    }

    /// Копия «до» старше 15 мин (но в пределах часа) — могли перезарядиться: рост расходников — не лут.
    #[test]
    fn stale_copy_before_consumables_growth_is_refill() {
        let s = Store::memory().unwrap();
        let ty = types();
        let r = mk_run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        s.upsert_run(&r, false).unwrap();
        let price = |_: &[i32]| HashMap::from([(62290, 1_000.0), (28668, 30_000.0), (48121, 100_000.0)]);
        let b = CargoCopy::build("2026-12-05T09:40:00", &parse_inventory("BlastShot Condenser Pack M\t900\nNanite Repair Paste\t300").unwrap(), &ty);
        s.process_cargo_copy(1, "x", b, false, &price).unwrap();
        let a = CargoCopy::build("2026-12-05T10:21:00", &parse_inventory("BlastShot Condenser Pack M\t1100\nNanite Repair Paste\t260\nTriglavian Survey Database\t10").unwrap(), &ty);
        let o = s.process_cargo_copy(1, "x", a, false, &price).unwrap();
        assert_eq!((o.kind.as_str(), o.paired), ("run", true), "копия «до» ≤ 60 мин — пара есть");
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert!(!l.fresh);
        assert_eq!(l.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["Triglavian Survey Database"], "рост зарядов — перезарядка");
        assert_eq!(l.isk_supplies, 1_200_000.0, "убыль пасты — расход, как раньше");
    }

    /// Граница 15 мин, сравнение с предыдущей копией, другой забег между копиями, смена заряда.
    #[test]
    fn fresh_pair_rules() {
        let r1 = mk_run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        let r2 = mk_run("b", "2026-12-05T10:19:00", "2026-12-05T10:35:00");
        let c = |at: &str| CargoCopy { at: at.into(), ..Default::default() };
        let runs = vec![r1.clone()];
        assert!(crate::cargo::fresh_pair(&c("2026-12-05T09:45:00"), &c("2026-12-05T10:23:00"), &runs, &r1, true), "ровно 15 мин — свежая");
        assert!(!crate::cargo::fresh_pair(&c("2026-12-05T09:44:59"), &c("2026-12-05T10:23:00"), &runs, &r1, true), "старше 15 мин");
        assert!(!crate::cargo::fresh_pair(&c("2026-12-05T09:50:00"), &c("2026-12-05T10:23:01"), &runs, &r1, true), "«после» позже 5 мин");
        assert!(!crate::cargo::fresh_pair(&c("2026-12-05T09:50:00"), &c("2026-12-05T10:20:00"), &runs, &r1, false), "сравнение с предыдущей копией без «до»");
        // между копиями начался другой забег
        assert!(!crate::cargo::fresh_pair(&c("2026-12-05T09:50:00"), &c("2026-12-05T10:20:00"), &[r1.clone(), r2], &r1, true));
        // смена заряда: 80 ElectroPunch вернулись из оружия — не лут, остальные 20 — лут
        let ty = types();
        let b = CargoCopy::build("2026-12-05T09:58:00", &parse_inventory("ElectroPunch Ultra M\t1000").unwrap(), &ty);
        let a = CargoCopy::build("2026-12-05T10:20:00", &parse_inventory("ElectroPunch Ultra M\t1100").unwrap(), &ty);
        let loaded = HashMap::from([(62291, 80i64)]);
        let l = crate::cargo::run_loot_of(&b, &a, &HashMap::new(), &Default::default(), None, Some(&loaded));
        assert_eq!(l.items.iter().map(|i| (i.name.as_str(), i.qty)).collect::<Vec<_>>(), vec![("ElectroPunch Ultra M", 20.0)]);
        // без свежей пары — как раньше
        assert!(crate::cargo::run_loot_of(&b, &a, &HashMap::new(), &Default::default(), None, None).items.is_empty());
    }
}
