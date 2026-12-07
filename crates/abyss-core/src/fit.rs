//! Текущий фит корабля, на котором персонаж вошёл в абисс.
//!
//! Источник — последний снимок ассетов (ESI кэширует ассеты на час, лишних запросов не делаем):
//! предметы с `location_id == ship_item_id` и флагами слотов. Модуль от заряда в том же слоте
//! отличается категорией типа (8 — Charge). Мутированные модули — `/dogma/dynamic/items/` (без
//! авторизации; ответ неизменен, кэш по item_id в таблице `dynamic_items`). Фиты — в таблице
//! `fits(fit_hash, json)`, забег хранит только `fit_hash`.

use crate::esi::{DynamicItem, Esi, EsiError};
use crate::model::{Fit, FitModule, FitMutated, FitQty, RunFit};
use crate::profit::{resolve_types, resolve_types_detailed, AssetSnapshot, ShipItem, TypeRow};
use crate::store::Store;
use chrono::{Duration, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Снимок ассетов старше — фит забега помечается `fit_stale` и уточняется при следующей синхронизации.
pub const STALE_HOURS: i64 = 6;
/// Забегам за столько последних часов фит досохраняется после синхронизации ассетов.
pub const BACKFILL_HOURS: i64 = 2;
/// Категория ESI «Charge» (боеприпасы, скрипты, кап-бустеры).
pub const CHARGE_CATEGORY: i32 = 8;
/// Ключевые атрибуты мутированных модулей: (attribute_id, подпись). Порядок — приоритет показа.
pub const KEY_ATTRS: &[(i32, &str)] = &[
    (20, "Скорость"),           // speedFactor: вебка, AB/MWD
    (54, "Оптимал"),            // maxRange
    (158, "Фоллоф"),            // falloff
    (64, "Урон ×"),             // damageMultiplier
    (204, "Скорострельность ×"), // speedMultiplier
    (213, "Урон ракет ×"),      // missileDamageMultiplierBonus
    (1255, "Урон дронов"),      // droneDamageBonus
    (68, "Щит за цикл"),        // shieldBonus
    (72, "HP щита"),            // capacityBonus
    (84, "Броня за цикл"),      // armorDamageAmount
    (1159, "HP брони"),         // armorHPBonusAdd
    (97, "Нейтрализация"),      // energyNeutralizerAmount
    (90, "Перекачка капы"),     // powerTransferAmount
    (554, "Сигнатура"),         // signatureRadiusBonus
    (73, "Цикл, мс"),           // duration
    (796, "Масса"),             // massAddition
    (50, "CPU"),
    (6, "Капа за цикл"),        // capacitorNeed
    (30, "PG"),                 // power
];
const MAX_ATTRS: usize = 4;

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS fits (
           fit_hash TEXT PRIMARY KEY, ship_type_id INTEGER NOT NULL, taken_at TEXT NOT NULL, json TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS dynamic_items (
           item_id INTEGER PRIMARY KEY, type_id INTEGER NOT NULL, json TEXT NOT NULL);",
    )
    .map_err(e)
}

// ---------------------------------------------------------------- слоты

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Slot {
    High,
    Med,
    Low,
    Rig,
    Sub,
    Service,
    Drone,
    Cargo,
    Other,
}

fn slot_of(flag: &str) -> (Slot, u32) {
    for (p, s) in [
        ("HiSlot", Slot::High),
        ("MedSlot", Slot::Med),
        ("LoSlot", Slot::Low),
        ("RigSlot", Slot::Rig),
        ("SubSystemSlot", Slot::Sub),
        ("ServiceSlot", Slot::Service),
        ("FighterTube", Slot::Drone),
    ] {
        if let Some(n) = flag.strip_prefix(p) {
            return (s, n.parse().unwrap_or(0));
        }
    }
    match flag {
        "DroneBay" | "FighterBay" => (Slot::Drone, 0),
        "Cargo" => (Slot::Cargo, 0),
        _ => (Slot::Other, 0),
    }
}

/// Флаг, по которому предмет установлен в корабль (слоты, дронбей): по нему видно, что `location_id` — корабль.
pub fn is_fit_flag(flag: &str) -> bool {
    !matches!(slot_of(flag).0, Slot::Cargo | Slot::Other)
}

fn is_mutated_name(name: &str) -> bool {
    crate::profit::MUTATED_PREFIXES.iter().any(|p| name.starts_with(p))
}

fn is_cargo_consumable(t: Option<&TypeRow>) -> bool {
    t.is_some_and(|t| crate::supplies::consumable_kind(t).is_some())
}

/// Короткий идентификатор фита для подписи: «A3F2».
pub fn short(hash: &str) -> String {
    hash.chars().take(4).collect::<String>().to_uppercase()
}

/// FNV-1a 64 — стабилен между версиями и платформами (в отличие от `DefaultHasher`).
fn fnv64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// ---------------------------------------------------------------- сборка (без сети)

/// Собрать фит корабля `ship_item_id` по снимку. `None` — корабля в снимке нет.
/// `types` — справочник (с категориями), `dynamic` — мутированные модули по item_id.
pub fn build_fit(
    snap: &AssetSnapshot,
    ship_item_id: u64,
    ship_type_id: i32,
    types: &HashMap<i32, TypeRow>,
    dynamic: &HashMap<u64, DynamicItem>,
) -> Option<Fit> {
    let items: Vec<&ShipItem> = snap.ship_items.iter().filter(|i| i.location_id == ship_item_id).collect();
    if items.is_empty() && !snap.ships.contains_key(&ship_item_id) {
        return None;
    }
    let name = |t: i32| types.get(&t).map(|r| r.name.clone()).unwrap_or_else(|| format!("#{t}"));
    let cat = |t: i32| types.get(&t).map(|r| r.category_id).unwrap_or(0);

    // слот → предметы в нём
    let mut slots: BTreeMap<(Slot, u32), Vec<&ShipItem>> = BTreeMap::new();
    let mut drones: BTreeMap<i32, i64> = BTreeMap::new();
    let mut cargo: BTreeMap<i32, i64> = BTreeMap::new();
    for it in &items {
        match slot_of(&it.flag) {
            (Slot::Drone, _) => *drones.entry(it.type_id).or_default() += it.qty,
            (Slot::Cargo, _) => {
                if is_cargo_consumable(types.get(&it.type_id)) {
                    *cargo.entry(it.type_id).or_default() += it.qty;
                }
            }
            (Slot::Other, _) => {}
            k => slots.entry(k).or_default().push(it),
        }
    }

    let mut groups: BTreeMap<Slot, Vec<(String, FitModule)>> = BTreeMap::new();
    for ((slot, _), list) in slots {
        // заряд — категория Charge; если категория неизвестна — не штучный рядом со штучным
        let has_single = list.iter().any(|i| i.singleton);
        let is_charge = |i: &ShipItem| match cat(i.type_id) {
            0 => !i.singleton && has_single && list.len() > 1,
            c => c == CHARGE_CATEGORY,
        };
        let charge = list.iter().find(|i| is_charge(i)).map(|i| FitQty { type_id: i.type_id, name: name(i.type_id), qty: i.qty });
        for m in list.iter().filter(|i| !is_charge(i)) {
            let nm = name(m.type_id);
            let mutated_type = is_mutated_name(&nm);
            let mutated = dynamic.get(&m.item_id).map(|d| FitMutated {
                source_type_id: d.source_type_id,
                source_name: name(d.source_type_id),
                mutator_type_id: d.mutator_type_id,
                mutator_name: name(d.mutator_type_id),
                attrs: key_attrs(d),
            });
            // мутированный модуль уникален: в хэш идёт и item_id (другой ролл — другой фит)
            let key = if mutated_type || mutated.is_some() { format!("{}#{}", m.type_id, m.item_id) } else { m.type_id.to_string() };
            groups.entry(slot).or_default().push((key, FitModule { type_id: m.type_id, name: nm, charge: charge.clone(), mutated }));
        }
    }
    let take = |g: &mut BTreeMap<Slot, Vec<(String, FitModule)>>, s: Slot| g.remove(&s).unwrap_or_default();
    let high = take(&mut groups, Slot::High);
    let med = take(&mut groups, Slot::Med);
    let low = take(&mut groups, Slot::Low);
    let rig = take(&mut groups, Slot::Rig);
    let sub = take(&mut groups, Slot::Sub);
    let service = take(&mut groups, Slot::Service);

    // хэш: корабль, модули по группам слотов (порядок слотов не важен), типы дронов
    let keys = |v: &[(String, FitModule)]| {
        let mut k: Vec<&str> = v.iter().map(|x| x.0.as_str()).collect();
        k.sort_unstable();
        k.join(",")
    };
    let drone_types: Vec<String> = drones.keys().map(|t| t.to_string()).collect();
    let canon = format!(
        "v1|ship:{ship_type_id}|H:{}|M:{}|L:{}|R:{}|S:{}|V:{}|D:{}",
        keys(&high),
        keys(&med),
        keys(&low),
        keys(&rig),
        keys(&sub),
        keys(&service),
        drone_types.join(",")
    );
    let fit_hash = format!("{:016x}", fnv64(&canon));

    let strip = |v: Vec<(String, FitModule)>| v.into_iter().map(|x| x.1).collect::<Vec<_>>();
    let by_name = |m: BTreeMap<i32, i64>| {
        let mut v: Vec<FitQty> = m.into_iter().map(|(t, q)| FitQty { type_id: t, name: name(t), qty: q }).collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    };
    let mut fit = Fit {
        ship_type_id,
        ship_name: name(ship_type_id),
        ship_item_id,
        high: strip(high),
        med: strip(med),
        low: strip(low),
        rig: strip(rig),
        subsystem: strip(sub),
        drones: by_name(drones),
        cargo_summary: by_name(cargo),
        fit_hash,
        taken_at: snap.taken_at.clone(),
        eft: String::new(),
    };
    fit.eft = eft(&fit);
    Some(fit)
}

fn key_attrs(d: &DynamicItem) -> Vec<(String, f64)> {
    let vals: HashMap<i32, f64> = d.dogma_attributes.iter().map(|a| (a.attribute_id, a.value)).collect();
    KEY_ATTRS
        .iter()
        .filter_map(|(id, label)| vals.get(id).map(|v| (label.to_string(), (v * 1000.0).round() / 1000.0)))
        .take(MAX_ATTRS)
        .collect()
}

/// EFT, как его принимает «Импорт из буфера» в игре: `[Корабль, Название]`, низ/середина/верх/риги/
/// подсистемы (пустая строка между группами), затем дроны и трюм «Название xN». Мутированный модуль
/// экспортируется базовым типом — абиссальные типы в сохранённый фит игра не принимает.
pub fn eft(f: &Fit) -> String {
    let line = |m: &FitModule| {
        let n = m.mutated.as_ref().map(|x| x.source_name.as_str()).unwrap_or(&m.name);
        match &m.charge {
            Some(c) => format!("{n}, {}", c.name),
            None => n.to_string(),
        }
    };
    let parts: Vec<String> = [&f.low, &f.med, &f.high, &f.rig, &f.subsystem]
        .iter()
        .filter(|v| !v.is_empty())
        .map(|v| v.iter().map(line).collect::<Vec<_>>().join("\n"))
        .collect();
    let qty = |v: &[FitQty]| v.iter().map(|x| format!("{} x{}", x.name, x.qty)).collect::<Vec<_>>().join("\n");
    let mut out = format!("[{}, Abyss {}]\n", f.ship_name, short(&f.fit_hash));
    out.push_str(&parts.join("\n\n"));
    for v in [&f.drones, &f.cargo_summary] {
        if !v.is_empty() {
            out.push_str("\n\n\n");
            out.push_str(&qty(v));
        }
    }
    out.push('\n');
    out
}

/// Отличия фита `b` от `a` по модулям: «+Stasis Webifier II −Warp Disruptor II». Пусто — `None`;
/// больше `max` отличий — «N отличий».
pub fn diff(a: &Fit, b: &Fit, max: usize) -> Option<String> {
    let names = |f: &Fit| {
        let mut m: BTreeMap<String, i64> = BTreeMap::new();
        for x in f.high.iter().chain(&f.med).chain(&f.low).chain(&f.rig).chain(&f.subsystem) {
            let n = match &x.mutated {
                Some(mu) => format!("{} (мут.)", mu.source_name),
                None => x.name.clone(),
            };
            *m.entry(n).or_default() += 1;
        }
        for d in &f.drones {
            *m.entry(d.name.clone()).or_default() += 0; // тип дронов — без количества
        }
        m
    };
    let (na, nb) = (names(a), names(b));
    let mut out: Vec<String> = Vec::new();
    let all: BTreeSet<&String> = na.keys().chain(nb.keys()).collect();
    for n in all {
        let (x, y) = (na.get(n), nb.get(n));
        let d = y.copied().unwrap_or(0) - x.copied().unwrap_or(0);
        let k = d.abs();
        // тип дронов: был/нет (количество 0)
        let k = if k == 0 && x.is_some() != y.is_some() { 1 } else { k };
        if k == 0 {
            continue;
        }
        let sign = if d > 0 || (d == 0 && y.is_some()) { '+' } else { '−' };
        out.push(if k > 1 { format!("{sign}{n} ×{k}") } else { format!("{sign}{n}") });
    }
    match out.len() {
        0 => None,
        n if n > max => Some(format!("{n} отличий")),
        _ => Some(out.join(" ")),
    }
}

// ---------------------------------------------------------------- хранение

impl Store {
    pub fn save_fit(&self, f: &Fit) -> Result<(), String> {
        let j = serde_json::to_string(f).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO fits(fit_hash,ship_type_id,taken_at,json) VALUES(?1,?2,?3,?4)",
                params![f.fit_hash, f.ship_type_id, f.taken_at, j],
            )
            .map(|_| ())
            .map_err(e)
    }

    pub fn fit(&self, hash: &str) -> Option<Fit> {
        let j: String = self.db.query_row("SELECT json FROM fits WHERE fit_hash=?1", [hash], |r| r.get(0)).ok()?;
        serde_json::from_str(&j).ok()
    }

    pub fn dynamic_item(&self, item_id: u64) -> Option<DynamicItem> {
        let j: String = self
            .db
            .query_row("SELECT json FROM dynamic_items WHERE item_id=?1", [item_id as i64], |r| r.get(0))
            .optional()
            .ok()??;
        serde_json::from_str(&j).ok()
    }

    pub fn save_dynamic_item(&self, item_id: u64, type_id: i32, json: &str) -> Result<(), String> {
        self.db
            .execute("INSERT OR REPLACE INTO dynamic_items(item_id,type_id,json) VALUES(?1,?2,?3)", params![item_id as i64, type_id, json])
            .map(|_| ())
            .map_err(e)
    }

    /// Фит уже сохранённого забега. `false` — забега нет.
    pub fn set_run_fit(&self, run_id: &str, fit: &RunFit) -> Result<bool, String> {
        let j: Option<String> = self.db.query_row("SELECT json FROM runs WHERE id=?1", [run_id], |r| r.get(0)).optional().map_err(e)?;
        let Some(mut r) = j.and_then(|j| serde_json::from_str::<crate::RunSummary>(&j).ok()) else { return Ok(false) };
        r.ship_item_id = fit.ship_item_id.or(r.ship_item_id);
        r.fit_hash = fit.fit_hash.clone();
        r.fit_stale = fit.fit_stale;
        self.update_run(&r)?;
        Ok(true)
    }
}

// ---------------------------------------------------------------- с сетью (имена, мутированные)

/// Фит корабля по последнему снимку ассетов персонажа (имена/категории — из справочника,
/// недостающие — из ESI; мутированные — `/dogma/dynamic/items/`, кэш по item_id). Сохраняется в `fits`.
/// `Ok(None)` — снимка нет или корабля в нём нет.
pub fn fit_from_snapshot(esi: &Esi, store: &Store, char_id: u64, ship_item_id: u64, ship_type_id: i32) -> Result<Option<Fit>, EsiError> {
    let Some(snap) = store.load_snapshot(char_id) else { return Ok(None) };
    let items: Vec<&ShipItem> = snap.ship_items.iter().filter(|i| i.location_id == ship_item_id).collect();
    if items.is_empty() {
        return Ok(None);
    }
    let ids: BTreeSet<i32> = items.iter().map(|i| i.type_id).chain([ship_type_id]).collect();
    let mut types = resolve_types_detailed(esi, store, &ids)?;

    // мутированные модули в слотах
    let muts: Vec<(i32, u64)> = items
        .iter()
        .filter(|i| matches!(slot_of(&i.flag).0, Slot::High | Slot::Med | Slot::Low | Slot::Rig | Slot::Sub | Slot::Service))
        .filter(|i| types.get(&i.type_id).is_some_and(|t| is_mutated_name(&t.name) && t.category_id != CHARGE_CATEGORY))
        .map(|i| (i.type_id, i.item_id))
        .collect();
    let mut dynamic: HashMap<u64, DynamicItem> = HashMap::new();
    let mut fetch = Vec::new();
    for (t, id) in muts {
        match store.dynamic_item(id) {
            Some(d) => {
                dynamic.insert(id, d);
            }
            None => fetch.push((t, id)),
        }
    }
    for ((t, id), d) in crate::profit::par_fetch(esi, &fetch, |(t, id)| esi.dynamic_item(t, id))? {
        if let Some((d, json)) = d {
            store.save_dynamic_item(id, t, &json).map_err(EsiError::Parse)?;
            dynamic.insert(id, d);
        }
    }
    let extra: BTreeSet<i32> = dynamic.values().flat_map(|d| [d.source_type_id, d.mutator_type_id]).filter(|t| !types.contains_key(t)).collect();
    if !extra.is_empty() {
        types.extend(resolve_types(esi, store, &extra)?);
    }
    let fit = build_fit(&snap, ship_item_id, ship_type_id, &types, &dynamic);
    if let Some(f) = &fit {
        store.save_fit(f).map_err(EsiError::Parse)?;
    }
    Ok(fit)
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

/// Снимок старше [`STALE_HOURS`] на момент `now` (или его нет).
pub fn snapshot_stale(store: &Store, char_id: u64, now: NaiveDateTime) -> bool {
    match store.load_snapshot(char_id).and_then(|s| parse_iso(&s.taken_at)) {
        Some(t) => now - t > Duration::hours(STALE_HOURS),
        None => true,
    }
}

/// Фит для забега при входе: по снимку ассетов. Корабля в снимке нет или снимок старше 6 ч — `fit_stale`
/// (фит, если есть, всё равно сохраняется; уточнится при следующей синхронизации).
pub fn run_fit(esi: &Esi, store: &Store, char_id: u64, ship_item_id: u64, ship_type_id: i32, now: NaiveDateTime) -> Result<RunFit, EsiError> {
    let fit = fit_from_snapshot(esi, store, char_id, ship_item_id, ship_type_id)?;
    Ok(RunFit {
        ship_item_id: Some(ship_item_id),
        fit_stale: fit.is_none() || snapshot_stale(store, char_id, now),
        fit_hash: fit.map(|f| f.fit_hash),
    })
}

/// После синхронизации ассетов: забегам персонажа за последние [`BACKFILL_HOURS`] с `fit_stale`
/// досохранить фит по новому снимку. Возвращает, скольким забегам он записан.
pub fn backfill_fits(esi: &Esi, store: &Store, char_id: u64, now: NaiveDateTime) -> Result<usize, EsiError> {
    if snapshot_stale(store, char_id, now) {
        return Ok(0);
    }
    let since = (now - Duration::hours(BACKFILL_HOURS)).format("%Y-%m-%dT%H:%M:%S").to_string();
    let runs: Vec<crate::RunSummary> =
        store.all_runs(Some(char_id)).into_iter().filter(|r| r.fit_stale && r.ship_item_id.is_some() && r.started_at >= since).collect();
    let mut by_ship: BTreeMap<u64, (i32, Vec<String>)> = BTreeMap::new();
    for r in runs {
        let e = by_ship.entry(r.ship_item_id.unwrap()).or_insert((r.ship_type_id.unwrap_or(0), vec![]));
        e.1.push(r.id);
    }
    let mut n = 0;
    for (item, (ty, ids)) in by_ship {
        let Some(snap_ty) = store.load_snapshot(char_id).and_then(|s| s.ships.get(&item).copied()) else { continue };
        let ty = if ty != 0 { ty } else { snap_ty };
        let Some(fit) = fit_from_snapshot(esi, store, char_id, item, ty)? else { continue };
        let rf = RunFit { ship_item_id: Some(item), fit_hash: Some(fit.fit_hash), fit_stale: false };
        for id in ids {
            if store.set_run_fit(&id, &rf).map_err(EsiError::Parse)? {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Порядок предпочтения фита забега при слиянии: снятый свежий > снятый по старому снимку > только корабль > ничего.
pub(crate) fn rank(r: &crate::RunSummary) -> u8 {
    match (&r.fit_hash, r.fit_stale, r.ship_item_id) {
        (Some(_), false, _) => 3,
        (Some(_), true, _) => 2,
        (None, _, Some(_)) => 1,
        _ => 0,
    }
}
