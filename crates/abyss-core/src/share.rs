//! Обмен результатами: пакет забега для сервера общей базы (`POST /v1/runs`, схема — README сервера,
//! «API v1») и очередь отправки (`share_queue`).
//!
//! В пакет **никогда** не попадают: система/станция/регион (`entry_system`), имена своих персонажей, имена
//! других игроков (`party.others`, «Корабль [ТИКЕР] [Пилот]» среди врагов), корпорации, `ship_item_id`,
//! название фита пользователя; время — округлённый вниз час. Имена мобов/спавна проходят ту же чистку, что
//! и на сервере (строгий набор символов, не похоже на игрока или место). Сервер чистит ещё раз.

use crate::model::{Fit, FitModule, FitQty, RunSummary, ShareAsk, ShareBlocks, Snapshot};
use crate::store::Store;
use chrono::{NaiveDateTime, Timelike};
use once_cell::sync::Lazy;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

// пределы схемы сервера (src/runs.rs)
const MAX_DURATION_S: i64 = 1500;
const MAX_ROOMS_SUM_S: i64 = MAX_DURATION_S + 60;
const MAX_ENEMIES: usize = 64;
const MAX_THREATS: usize = 16;
const MAX_MOBS: usize = 32;
const MAX_ITEMS: usize = 500;
const MAX_SLOT: usize = 16;
const MAX_DRONES: usize = 32;
const MAX_CARGO: usize = 64;
const MAX_ATTRS: usize = 8;
const MAX_EFT: usize = 8 * 1024;
const MAX_ISK: f64 = 1e11;
const MAX_QTY: f64 = 1e7;
const MAX_ROOM_DMG: f64 = 1e9;

pub const WEATHERS: [&str; 5] = ["Electrical", "Dark", "Exotic", "Firestorm", "Gamma"];
pub const THREAT_KINDS: [&str; 9] = ["neut", "scram", "web", "paint", "ecm", "damp", "td", "rep", "dps"];
const SHARE_STATUSES: [&str; 4] = ["completed", "single_room", "unclear", "lost"];
const LOOT_SOURCES: [&str; 3] = ["exact", "split", "clipboard"];

/// Статусы строки очереди.
pub const Q_QUEUED: &str = "queued";
pub const Q_SENT: &str = "sent";
pub const Q_ERROR: &str = "error";
pub const Q_DECLINED: &str = "declined";

static RE_NULLSEC: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b[A-Z0-9]{1,5}-[A-Z0-9]{1,6}\b").unwrap());
static RE_WH: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b[Jj]\d{6}\b").unwrap());
static RE_STATION: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\bmoon\s*\d|\b[IVX]+\s+-\s|\s-\s|\bstation\b|\bstructure\b|\bcitadel\b|\bastrahus\b|\bfortizar\b|\bkeepstar\b|\bsotiyo\b|\bazbel\b|\btatara\b|\bathanor\b|\braitaru\b|\bregion\b|\bconstellation\b").unwrap()
});
static RE_SAFE_NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[\p{L}\p{N} '’.\-+]+$").unwrap());
static RE_HASH: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[0-9a-fA-F]{8,16}$").unwrap());

/// Похоже на имя игрока из журнала: тикер/корабль в скобках, разметка, «*» своих дронов.
pub fn looks_like_player(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '[' | ']' | '<' | '>' | '(' | ')' | '{' | '}' | '|' | '@' | '*'))
}

/// Похоже на систему (нули `X-ABC`, вормхол `J123456`), станцию/структуру или регион.
pub fn looks_like_location(s: &str) -> bool {
    RE_NULLSEC.is_match(s) || RE_WH.is_match(s) || RE_STATION.is_match(s)
}

/// Свободный текст (названия предметов): без управляющих символов и `<>`, 1..=max символов.
fn clean_text(s: &str, max: usize) -> Option<String> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > max || t.chars().any(|c| c.is_control() || c == '<' || c == '>') {
        return None;
    }
    Some(t.to_string())
}

/// Чистка имён NPC/спавна/корабля: как на сервере + имена своих персонажей и других игроков.
struct Names {
    exclude: HashSet<String>,
}

impl Names {
    fn of(run: &RunSummary) -> Self {
        let mut exclude: HashSet<String> = HashSet::new();
        let mut add = |s: &str| {
            let s = s.trim().to_lowercase();
            if !s.is_empty() {
                exclude.insert(s);
            }
        };
        add(&run.char_name);
        if let Some(p) = &run.party {
            p.others.iter().for_each(|o| add(o));
        }
        if let Some(g) = &run.group {
            g.chars.iter().for_each(|c| add(c));
        }
        if let Some(s) = &run.entry_system {
            add(s);
        }
        Self { exclude }
    }

    fn npc(&self, s: &str, max: usize) -> Option<String> {
        let t = clean_text(s, max)?;
        if !RE_SAFE_NAME.is_match(&t) || looks_like_player(&t) || looks_like_location(&t) {
            return None;
        }
        let lc = t.to_lowercase();
        // имя игрока/системы целиком или (имя из нескольких слов) внутри строки
        if self.exclude.iter().any(|x| lc == *x || (x.contains(' ') && lc.contains(x.as_str()))) {
            return None;
        }
        Some(t)
    }
}

/// Час начала: `YYYY-MM-DDTHH:MM:SS` (UTC, как в логах EVE) → `YYYY-MM-DDTHH:00:00Z` (вниз до часа).
pub fn started_hour(started_at: &str) -> Option<String> {
    let s = started_at.get(..19)?;
    let t = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()?;
    let h = t.with_minute(0)?.with_second(0)?;
    Some(h.format("%Y-%m-%dT%H:00:00Z").to_string())
}

fn num(v: f64, max: f64) -> Option<f64> {
    (v.is_finite() && v >= 0.0).then_some(v.min(max))
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Можно ли делиться забегом (завершён: не идёт сейчас).
pub fn shareable(run: &RunSummary) -> bool {
    SHARE_STATUSES.contains(&run.status.as_str()) && run.ended_at.is_some()
}

/// Пакет забега по схеме сервера (`RunPacket`). `None` — забег не завершён (`active`) или без времени.
/// `fit` — фит забега по `run.fit_hash` (если есть). Выключенные блоки не попадают в пакет вовсе.
/// `group_uuid` — случайный идентификатор группового забега ([`Store::group_uuid`]); уходит только у
/// группового забега (2–3 корабля), у соло полей `group_uuid`/`group_known` в пакете нет.
pub fn build_packet(run: &RunSummary, fit: Option<&Fit>, blocks: &ShareBlocks, group_uuid: Option<&str>) -> Option<Value> {
    if !shareable(run) {
        return None;
    }
    let names = Names::of(run);
    let started = started_hour(&run.started_at)?;
    let weather = run.weather.as_deref().and_then(|w| WEATHERS.iter().find(|x| x.eq_ignore_ascii_case(w.trim()))).map(|w| w.to_string());
    let weather_level = weather.as_ref().and(run.weather_level).filter(|l| *l <= 10);
    let ship_type_id = run.ship_type_id.filter(|t| *t > 0);
    let ship_name = run.ship_name.as_deref().and_then(|n| names.npc(n, 64));

    let mut p = Map::new();
    p.insert("run_uuid".into(), json!(run.id));
    p.insert("started_hour".into(), json!(started));
    p.insert("duration_s".into(), json!(run.duration_s.clamp(0, MAX_DURATION_S)));
    p.insert("status".into(), json!(run.status));
    p.insert("tier".into(), json!(run.tier.filter(|t| *t <= 6)));
    p.insert("weather".into(), json!(weather));
    p.insert("weather_level".into(), json!(weather_level));
    // достоверность тира: откуда он известен (трюм / ESI / журнал — определила программа; manual — выбрал
    // пользователь) и type_id филамента, если филамент забега известен
    let tier_ok = run.tier.is_some_and(|t| t <= 6);
    let tier_source = tier_ok.then(|| crate::tiers::share_source(run.tier_source.as_deref())).flatten();
    p.insert("tier_source".into(), json!(tier_source));
    let filament = run.tier.zip(weather.as_deref()).filter(|_| tier_ok && run.filament.is_some()).and_then(|(t, w)| crate::tiers::filament_type_id(t, w));
    p.insert("filament_type_id".into(), json!(filament));
    p.insert("ship_type_id".into(), json!(ship_type_id));
    p.insert("ship_name".into(), json!(ship_name));
    p.insert("rooms".into(), Value::Array(rooms(run, &names, blocks.combat)));

    // фит: только свой фит забега и того же корабля
    let fit = fit.filter(|f| blocks.fit && run.fit_hash.as_deref() == Some(f.fit_hash.as_str()));
    let fit = fit.filter(|f| ship_type_id.is_none_or(|s| s == f.ship_type_id)).and_then(|f| fit_json(f, &names));
    p.insert("fit".into(), fit.unwrap_or(Value::Null));

    // лут: только известный (не «ждём синхронизацию»)
    let loot = run.loot.as_ref().filter(|l| blocks.loot && LOOT_SOURCES.contains(&l.attribution.as_str()));
    p.insert("loot".into(), loot.map(loot_json).unwrap_or(Value::Null));

    // группа: свои окна и/или другие игроки (ответ «сколько делили»)
    let own = run.group.as_ref().map(|g| g.run_ids.len().max(1)).unwrap_or(if run.group_id.is_some() { 2 } else { 1 }) as u32;
    let size = run.party.as_ref().and_then(|x| x.size).map(crate::model::clamp_party).unwrap_or(own).max(own).clamp(1, 50);
    p.insert("group_size".into(), json!(size));
    let share = loot.and_then(|l| l.share).filter(|s| s.is_finite() && *s > 0.0 && *s <= 1.0).map(round3);
    p.insert("share".into(), json!(share));
    // групповой забег (в абисс входит не больше 3 кораблей): общий случайный идентификатор — один у всех своих
    // окон этого забега — и сколько участников группы — свои окна в этой программе. Больше 3 своих окон разом —
    // это не одна группа (несколько флотов вошли одновременно): идентификатор не уходит, сервер такие забеги
    // в групповую статистику не берёт.
    if let Some(g) = group_uuid.filter(|_| (2..=crate::model::MAX_PARTY).contains(&size) && own <= size) {
        p.insert("group_uuid".into(), json!(g));
        p.insert("group_known".into(), json!(own));
    }
    Some(Value::Object(p))
}

fn rooms(run: &RunSummary, names: &Names, combat: bool) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut sum = 0;
    for r in run.rooms.iter().filter(|r| (1..=3).contains(&r.idx)) {
        if !seen.insert(r.idx) {
            continue;
        }
        let dur = r.duration_s.clamp(0, MAX_DURATION_S);
        sum += dur;
        let mut m = Map::new();
        m.insert("idx".into(), json!(r.idx));
        m.insert("spawn".into(), json!(names.npc(&r.spawn, 96)));
        m.insert("duration_s".into(), json!(dur));
        // бой: у забегов без данных журнала (до учёта урона) — нули, это не бой «без урона»
        if combat && (r.dmg_out > 0 || r.dmg_in > 0) {
            m.insert("dmg_out".into(), json!(num(r.dmg_out as f64, MAX_ROOM_DMG)));
            m.insert("dmg_in".into(), json!(num(r.dmg_in as f64, MAX_ROOM_DMG)));
            let enemies: Vec<Value> = r
                .enemy_stats
                .iter()
                .filter_map(|e| {
                    let name = names.npc(&e.name, 64)?;
                    Some(json!({
                        "name": name,
                        "family": names.npc(&e.family, 48),
                        "dmg_in": num(e.dmg_in as f64, MAX_ROOM_DMG),
                        "dmg_out": num(e.dmg_out as f64, MAX_ROOM_DMG),
                        "neut_gj": num(e.neut_gj as f64, 1e8),
                        "scrams": num(e.scrams as f64, 1e5),
                    }))
                })
                .take(MAX_ENEMIES)
                .collect();
            let npc: Vec<_> = r.enemy_stats.iter().filter(|e| names.npc(&e.name, 64).is_some()).collect();
            let neut: u64 = npc.iter().map(|e| e.neut_gj).sum();
            let scrams: u64 = npc.iter().map(|e| e.scrams as u64).sum();
            m.insert("neut_gj".into(), json!(num(neut as f64, 1e8)));
            m.insert("scrams".into(), json!(num(scrams as f64, 1e5)));
            m.insert("threats".into(), Value::Array(threats(r, names)));
            m.insert("enemies".into(), Value::Array(enemies));
        }
        out.push(Value::Object(m));
        if out.len() == 3 {
            break;
        }
    }
    // сумма комнат больше возможного — сломанная разметка комнат: комнаты не отправляем
    if sum > MAX_ROOMS_SUM_S {
        return vec![];
    }
    out
}

/// Угрозы комнаты для пакета: факты журнала (`source = log`: нейт, скрам, урон — как записал трекер) и то,
/// чего журнал EVE не пишет, — по справочнику способностей NPC ([`crate::npc_ref`], `source = ref`: сетки,
/// дампы, дизрапторы, пейнтеры, ремонт своих, а также скрам/нейт мобов, не успевших сработать). В истории
/// забега справочных строк нет (там только факты) — они добавляются здесь по именам врагов комнаты.
fn threats(r: &crate::model::RoomSummary, names: &Names) -> Vec<Value> {
    use crate::npc_ref as nr;
    // (вид, источник, мобы)
    let mut out: Vec<(String, &'static str, Vec<Value>)> = Vec::new();
    let mut logged: HashMap<String, HashSet<String>> = HashMap::new();
    for t in r.threats.iter().filter(|t| THREAT_KINDS.contains(&t.kind.as_str())) {
        // «возможно» — догадка, наружу не уходит
        if t.source == "maybe" {
            continue;
        }
        let log = t.source != "ref";
        let mobs: Vec<Value> = t
            .mobs
            .iter()
            .filter_map(|x| {
                let name = names.npc(&x.name, 64)?;
                logged.entry(t.kind.clone()).or_default().insert(name.clone());
                Some(json!({ "name": name, "count": x.count.filter(|c| *c <= 1000), "amount": x.amount.and_then(|a| num(a, MAX_ROOM_DMG)) }))
            })
            .take(MAX_MOBS)
            .collect();
        if !mobs.is_empty() {
            out.push((t.kind.clone(), if log { "log" } else { "ref" }, mobs));
        }
    }
    // враги комнаты (по именам, без повторов, в порядке журнала)
    let mut seen = HashSet::new();
    let enemies: Vec<String> = r
        .enemy_stats
        .iter()
        .map(|e| e.name.as_str())
        .chain(r.enemies.iter().map(String::as_str))
        .filter_map(|n| names.npc(n, 64))
        .filter(|n| seen.insert(n.clone()))
        .collect();
    for kind in nr::PRIORITY.iter().filter(|k| **k != nr::DPS) {
        let known = logged.get(*kind);
        let mobs: Vec<Value> = enemies
            .iter()
            .filter(|n| nr::abilities(n).contains(kind) && !known.is_some_and(|k| k.contains(*n)))
            .map(|n| json!({ "name": n, "count": null, "amount": null }))
            .take(MAX_MOBS)
            .collect();
        if !mobs.is_empty() {
            out.push((kind.to_string(), "ref", mobs));
        }
    }
    out.sort_by_key(|t| (nr::priority(&t.0), t.1 != "log"));
    out.into_iter().take(MAX_THREATS).map(|(kind, source, mobs)| json!({ "kind": kind, "source": source, "mobs": mobs })).collect()
}

fn qty_json(q: &FitQty) -> Option<Value> {
    if q.type_id <= 0 || q.qty < 0 || (q.qty as f64) > MAX_QTY {
        return None;
    }
    Some(json!({ "type_id": q.type_id, "name": clean_text(&q.name, 100)?, "qty": q.qty }))
}

fn module_json(m: &FitModule) -> Option<Value> {
    if m.type_id <= 0 {
        return None;
    }
    let mutated = m.mutated.as_ref().and_then(|x| {
        Some(json!({
            "source_type_id": x.source_type_id,
            "source_name": clean_text(&x.source_name, 100)?,
            "mutator_type_id": (x.mutator_type_id > 0).then_some(x.mutator_type_id),
            "mutator_name": clean_text(&x.mutator_name, 100),
            "attrs": x.attrs.iter().filter(|(_, v)| v.is_finite()).filter_map(|(n, v)| Some(json!([clean_text(n, 48)?, round3(*v)]))).take(MAX_ATTRS).collect::<Vec<_>>(),
        }))
    });
    Some(json!({
        "type_id": m.type_id,
        "name": clean_text(&m.name, 100)?,
        "charge": m.charge.as_ref().and_then(qty_json),
        "mutated": mutated,
    }))
}

/// Фит без `ship_item_id`/`taken_at`; EFT — заголовок «[Корабль, Abyss XXXX]» (название фита пользователя не уходит).
fn fit_json(f: &Fit, names: &Names) -> Option<Value> {
    if !RE_HASH.is_match(&f.fit_hash) || f.ship_type_id <= 0 {
        return None;
    }
    let slot = |v: &[FitModule]| -> Option<Vec<Value>> {
        let out: Vec<Value> = v.iter().filter_map(module_json).collect();
        (out.len() <= MAX_SLOT).then_some(out)
    };
    let eft = crate::fit::eft(f);
    Some(json!({
        "fit_hash": f.fit_hash.to_ascii_lowercase(),
        "ship_type_id": f.ship_type_id,
        "ship_name": names.npc(&f.ship_name, 64),
        "high": slot(&f.high)?, "med": slot(&f.med)?, "low": slot(&f.low)?, "rig": slot(&f.rig)?, "subsystem": slot(&f.subsystem)?,
        "drones": f.drones.iter().filter_map(qty_json).take(MAX_DRONES).collect::<Vec<_>>(),
        "cargo_summary": f.cargo_summary.iter().filter_map(qty_json).take(MAX_CARGO).collect::<Vec<_>>(),
        "eft": (eft.len() <= MAX_EFT).then_some(eft),
    }))
}

fn loot_json(l: &crate::model::RunLoot) -> Value {
    // строки копии трюма без типа (псевдо-id < 0) не уходят: сервер принимает только настоящие type_id
    let items: Vec<Value> = l
        .items
        .iter()
        .filter(|i| i.type_id > 0 && i.qty.is_finite() && i.qty >= 0.0 && i.qty <= MAX_QTY)
        .filter_map(|i| {
            Some(json!({
                "type_id": i.type_id,
                "name": clean_text(&i.name, 100)?,
                "qty": round3(i.qty),
                "isk": i.isk.filter(|x| x.is_finite() && *x >= 0.0 && *x <= MAX_ISK).map(|x| x.round()),
                "mutated": i.mutated,
            }))
        })
        .take(MAX_ITEMS)
        .collect();
    let isk = |v: f64| num(v, MAX_ISK).unwrap_or(0.0).round();
    json!({
        "items": items,
        "isk_loot": isk(l.isk_loot),
        "isk_burned": isk(l.isk_burned),
        "isk_supplies": isk(l.isk_supplies),
        "source": l.attribution,
    })
}

// ---------------------------------------------------------------- очередь

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "-- обмен результатами: что и как отправлено (пакет — последний собранный, без client_version)
         CREATE TABLE IF NOT EXISTS share_queue (
           run_uuid TEXT PRIMARY KEY,
           payload TEXT,
           attempts INTEGER NOT NULL DEFAULT 0,
           last_error TEXT,
           status TEXT NOT NULL,
           blocks TEXT NOT NULL DEFAULT '{}',
           next_at INTEGER NOT NULL DEFAULT 0,
           updated_at INTEGER NOT NULL DEFAULT 0,
           sent_at INTEGER
         );
         -- случайная метка персонажа для сервера (не id и не имя): сколько пилотов летает под одним аккаунтом
         CREATE TABLE IF NOT EXISTS share_pilots (char_id INTEGER PRIMARY KEY, pilot TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// Строка очереди для интерфейса.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShareRow {
    pub run_uuid: String,
    /// `queued` | `sent` | `error` | `declined`
    pub status: String,
    pub attempts: u32,
    pub last_error: Option<String>,
    /// unix-секунды
    pub sent_at: Option<i64>,
    #[serde(skip)]
    pub payload: Option<String>,
    #[serde(skip)]
    pub blocks: ShareBlocks,
    #[serde(skip)]
    pub next_at: i64,
}

/// Сводка очереди.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct QueueCounts {
    pub queued: u32,
    pub sent: u32,
    pub error: u32,
}

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

const ROW_SQL: &str = "SELECT run_uuid, status, attempts, last_error, sent_at, payload, blocks, next_at FROM share_queue";

fn row_of(r: &rusqlite::Row) -> rusqlite::Result<ShareRow> {
    let blocks: String = r.get(6)?;
    Ok(ShareRow {
        run_uuid: r.get(0)?,
        status: r.get(1)?,
        attempts: r.get::<_, i64>(2)? as u32,
        last_error: r.get(3)?,
        sent_at: r.get(4)?,
        payload: r.get(5)?,
        blocks: serde_json::from_str(&blocks).unwrap_or_default(),
        next_at: r.get(7)?,
    })
}

impl Store {
    /// Пакет забега из базы: лут и фит — как в «Забегах».
    pub fn share_packet(&self, run_id: &str, blocks: &ShareBlocks) -> Option<Value> {
        let mut r = self.run_by_id(run_id)?;
        self.attach_loot(std::slice::from_mut(&mut r));
        let fit = r.fit_hash.as_deref().and_then(|h| self.fit(h));
        let g = self.share_group_uuid(&r);
        build_packet(&r, fit.as_ref(), blocks, g.as_deref()).map(|p| self.with_pilot(p, r.char_id))
    }

    /// Дописать в пакет метку персонажа. Метка случайная, заводится один раз и к персонажу EVE не приводит.
    fn with_pilot(&self, mut p: Value, char_id: u64) -> Value {
        let get = || self.db.query_row("SELECT pilot FROM share_pilots WHERE char_id=?1", [char_id as i64], |r| r.get::<_, String>(0)).ok();
        let mark = get().or_else(|| {
            let new = uuid::Uuid::new_v4().simple().to_string();
            self.db.execute("INSERT OR IGNORE INTO share_pilots(char_id, pilot) VALUES(?1, ?2)", params![char_id as i64, new]).ok()?;
            get()
        });
        if let (Some(o), Some(m)) = (p.as_object_mut(), mark) {
            o.insert("pilot".into(), json!(m));
        }
        p
    }

    /// Идентификатор группового забега для пакета: свои окна (`group_id`) или ответ «делили лут: 2/3»;
    /// у соло — `None` (и в базе ничего не заводится).
    fn share_group_uuid(&self, r: &RunSummary) -> Option<String> {
        let grouped = r.group_id.is_some() || r.party.as_ref().and_then(|p| p.size).is_some_and(|n| n > 1);
        grouped.then(|| self.group_uuid(r.group_id.as_deref().unwrap_or(&r.id))).flatten()
    }

    pub fn share_row(&self, run_id: &str) -> Option<ShareRow> {
        self.db.query_row(&format!("{ROW_SQL} WHERE run_uuid=?1"), [run_id], row_of).optional().ok().flatten()
    }

    /// Все строки очереди (для значков в «Забегах»).
    pub fn share_rows(&self) -> Vec<ShareRow> {
        let Ok(mut st) = self.db.prepare(ROW_SQL) else { return vec![] };
        st.query_map([], row_of).map(|it| it.flatten().collect()).unwrap_or_default()
    }

    pub fn share_counts(&self) -> QueueCounts {
        let mut c = QueueCounts::default();
        for r in self.share_rows() {
            match r.status.as_str() {
                Q_QUEUED => c.queued += 1,
                Q_SENT => c.sent += 1,
                Q_ERROR => c.error += 1,
                _ => {}
            }
        }
        c
    }

    /// Поставить забег в очередь с выбранными блоками (повторно — заменить пакет и блоки).
    /// `Err("not_shareable")` — забег идёт или его нет.
    pub fn share_enqueue(&self, run_id: &str, blocks: &ShareBlocks, now: i64) -> Result<(), String> {
        let payload = self.share_packet(run_id, blocks).ok_or("not_shareable")?;
        let b = serde_json::to_string(blocks).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT INTO share_queue(run_uuid, payload, attempts, last_error, status, blocks, next_at, updated_at)
                 VALUES(?1, ?2, 0, NULL, 'queued', ?3, 0, ?4)
                 ON CONFLICT(run_uuid) DO UPDATE SET payload=excluded.payload, attempts=0, last_error=NULL, status='queued',
                   blocks=excluded.blocks, next_at=0, updated_at=excluded.updated_at",
                params![run_id, payload.to_string(), b, now],
            )
            .map(|_| ())
            .map_err(e)
    }

    /// «Нет»: не отправлять (если забег ещё не в очереди/не отправлен).
    pub fn share_decline(&self, run_id: &str, now: i64) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO share_queue(run_uuid, payload, status, updated_at) VALUES(?1, NULL, 'declined', ?2)
                 ON CONFLICT(run_uuid) DO NOTHING",
                params![run_id, now],
            )
            .map(|_| ())
            .map_err(e)
    }

    /// К отправке: в очереди и подошёл срок (бэкофф), по порядку постановки.
    pub fn share_due(&self, now: i64, limit: u32) -> Vec<ShareRow> {
        let Ok(mut st) = self.db.prepare(&format!("{ROW_SQL} WHERE status='queued' AND next_at<=?1 ORDER BY updated_at, run_uuid LIMIT ?2")) else {
            return vec![];
        };
        st.query_map(params![now, limit], row_of).map(|it| it.flatten().collect()).unwrap_or_default()
    }

    /// Отправлено. Если за время отправки пакет пересобрали (пришёл лут) — остаётся в очереди.
    pub fn share_mark_sent(&self, run_id: &str, payload: &str, now: i64) -> Result<bool, String> {
        let n = self
            .db
            .execute(
                "UPDATE share_queue SET status='sent', attempts=0, last_error=NULL, sent_at=?3, next_at=0
                 WHERE run_uuid=?1 AND payload=?2 AND status='queued'",
                params![run_id, payload, now],
            )
            .map_err(e)?;
        Ok(n > 0)
    }

    /// Повторить позже (429/5xx/сеть).
    pub fn share_mark_retry(&self, run_id: &str, attempts: u32, next_at: i64, err: &str) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE share_queue SET attempts=?2, next_at=?3, last_error=?4 WHERE run_uuid=?1 AND status='queued'",
                params![run_id, attempts, next_at, err],
            )
            .map(|_| ())
            .map_err(e)
    }

    /// Ошибка без повтора (422 и т.п.): пакет не принят; пересоберётся и уйдёт снова, только если изменится.
    pub fn share_mark_error(&self, run_id: &str, err: &str, now: i64) -> Result<(), String> {
        self.db
            .execute("UPDATE share_queue SET status='error', last_error=?2, updated_at=?3 WHERE run_uuid=?1", params![run_id, err, now])
            .map(|_| ())
            .map_err(e)
    }

    /// Пересобрать пакеты забегов, отправленных/поставленных не раньше `since` (unix): изменился (лут пришёл
    /// позже — pending → exact/clipboard, досохранён фит, поправлен тир, ответ «сколько делили») — снова в
    /// очередь целиком (сервер заменяет забег). Возвращает, сколько поставлено заново.
    pub fn share_refresh(&self, since: i64, now: i64) -> Result<usize, String> {
        let rows: Vec<ShareRow> = {
            let mut st = self
                .db
                .prepare(&format!("{ROW_SQL} WHERE status IN ('queued','sent','error') AND (updated_at>=?1 OR sent_at>=?1)"))
                .map_err(e)?;
            let v = st.query_map([since], row_of).map_err(e)?.flatten().collect();
            v
        };
        if rows.is_empty() {
            return Ok(0);
        }
        let mut runs: Vec<RunSummary> = rows.iter().filter_map(|r| self.run_by_id(&r.run_uuid)).collect();
        self.attach_loot(&mut runs);
        let by_id: HashMap<&str, &RunSummary> = runs.iter().map(|r| (r.id.as_str(), r)).collect();
        let mut fits: HashMap<String, Option<Fit>> = HashMap::new();
        let mut n = 0;
        for row in &rows {
            let Some(run) = by_id.get(row.run_uuid.as_str()) else { continue };
            let fit = run.fit_hash.as_ref().and_then(|h| fits.entry(h.clone()).or_insert_with(|| self.fit(h)).clone());
            let g = self.share_group_uuid(run);
            let Some(p) = build_packet(run, fit.as_ref(), &row.blocks, g.as_deref()) else { continue };
            let p = self.with_pilot(p, run.char_id).to_string();
            if row.payload.as_deref() == Some(p.as_str()) {
                continue;
            }
            self.db
                .execute(
                    "UPDATE share_queue SET payload=?2, status='queued', attempts=0, last_error=NULL, next_at=0, updated_at=?3 WHERE run_uuid=?1",
                    params![row.run_uuid, p, now],
                )
                .map_err(e)?;
            n += 1;
        }
        Ok(n)
    }

    /// Завершённые забеги, закончившиеся не раньше `ended_since` (UTC ISO), которых нет в очереди (ни отправки, ни отказа).
    pub fn share_unasked(&self, ended_since: &str) -> Vec<RunSummary> {
        // начало не раньше чем за 30 мин до границы конца (забег ≤ 20 мин) — по индексу started_at
        let from = NaiveDateTime::parse_from_str(ended_since.get(..19).unwrap_or(""), "%Y-%m-%dT%H:%M:%S")
            .map(|t| (t - chrono::Duration::minutes(30)).format("%Y-%m-%dT%H:%M:%S").to_string())
            .unwrap_or_default();
        let Ok(mut st) = self.db.prepare(
            "SELECT json FROM runs WHERE started_at>=?1 AND id NOT IN (SELECT run_uuid FROM share_queue) ORDER BY started_at",
        ) else {
            return vec![];
        };
        let v: Vec<RunSummary> = st
            .query_map([from], |r| r.get::<_, String>(0))
            .map(|it| it.flatten().filter_map(|j| serde_json::from_str(&j).ok()).collect())
            .unwrap_or_default();
        v.into_iter().filter(|r| shareable(r) && r.ended_at.as_deref().is_some_and(|x| x >= ended_since)).collect()
    }

    /// Забыть всё об отправках (данные на сервере удалены / новый аккаунт).
    pub fn share_clear(&self) -> Result<(), String> {
        self.db.execute_batch("DELETE FROM share_queue; DELETE FROM share_pilots;").map_err(e)
    }
}

/// Вопрос «Поделиться забегом?»: забеги, закончившиеся не раньше чем `max_age_s` назад (по `snap.now`), без
/// записи в очереди. Свои окна, вышедшие одновременно, — одним вопросом.
pub fn ask_of(store: &Store, snap: &Snapshot, max_age_s: i64) -> Option<ShareAsk> {
    let now = NaiveDateTime::parse_from_str(snap.now.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()?;
    let since = (now - chrono::Duration::seconds(max_age_s)).format("%Y-%m-%dT%H:%M:%S").to_string();
    // только персонажи не в абиссе (их последний забег) — дешёвый путь без запроса к базе
    let mut runs: Vec<&RunSummary> = snap
        .chars
        .iter()
        .filter(|c| c.run.is_none())
        .filter_map(|c| c.last_run.as_ref())
        .filter(|r| shareable(r) && r.ended_at.as_deref().is_some_and(|e| e >= since.as_str()))
        .collect();
    runs.retain(|r| store.share_row(&r.id).is_none());
    if runs.is_empty() {
        return None;
    }
    runs.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let last = runs.iter().max_by(|a, b| a.ended_at.cmp(&b.ended_at))?;
    Some(ShareAsk {
        run_ids: runs.iter().map(|r| r.id.clone()).collect(),
        chars: runs.iter().map(|r| r.char_name.clone()).collect(),
        ended_at: last.ended_at.clone().unwrap_or_default(),
        duration_s: runs.iter().map(|r| r.duration_s).max().unwrap_or(0),
        ship_name: runs[0].ship_name.clone(),
        tier: runs[0].tier,
        weather: runs[0].weather.clone(),
    })
}
