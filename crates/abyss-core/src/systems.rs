//! Вкладка «Системы»: где спокойно бегать абисс (мало народу, нет ганкеров).
//!
//! - **Карта** (системы, security, регион, созвездие, соседи по вратам, есть ли NPC-станция) вшита в сборку:
//!   `data/map.json`, сгенерирован `tools/gen_map.py` из SDE CCP (источник и дата — в самом файле). Сеть для
//!   карты не нужна — ни одного запроса.
//! - **Активность** — публичные маршруты ESI без авторизации: `/universe/system_jumps/` и
//!   `/universe/system_kills/` (по всем системам одним ответом, за последний час). Опрос — раз в час по
//!   `Expires`, всего 2 запроса в час; тот же `Last-Modified` второй раз не сохраняется. Почасовые снимки —
//!   в SQLite (`sys_hours`, хранятся 30 дней), только хай- и лоусек (отображаемый sec ≥ 0.1).
//! - **Чего ESI не отдаёт**: «сколько пилотов в космосе / на станциях» (как на игровой карте) через API
//!   недоступно — ориентир по людям только прыжки.
//! - Всё здесь (база, системы, своя история) — только локально; в обмен результатами не уходит.

use crate::esi::{Esi, EsiError, SystemJumps, SystemKills};
use crate::store::Store;
use chrono::{Duration, NaiveDateTime, Timelike};
use once_cell::sync::Lazy;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

/// Версия схемы для таблиц «Систем» (PRAGMA user_version).
pub const SCHEMA_SYSTEMS: i64 = 5;
/// Сколько хранить почасовые снимки.
pub const KEEP_DAYS: i64 = 30;
/// Предел радиуса поиска от базы (прыжков).
pub const MAX_RADIUS: u32 = 15;
/// Не чаще одного запроса каждого вида за столько минут (даже если ESI отдал короткий `Expires`):
/// в любом окне 60 мин — не больше 2 запросов (прыжки + убийства).
pub const MIN_INTERVAL_MIN: i64 = 60;
/// Запас после `Expires`, чтобы точно получить новый кэш.
const SLACK_S: i64 = 30;
/// Снимок «за последний час» считается свежим, если ему не больше стольких часов.
const FRESH_H: i64 = 2;

pub const KIND_JUMPS: &str = "jumps";
pub const KIND_KILLS: &str = "kills";
pub const KINDS: [&str; 2] = [KIND_JUMPS, KIND_KILLS];

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

// ---------------------------------------------------------------- security

/// Отображаемый в игре security: округление до 0.1, но системы с 0.0 < sec < 0.05 показываются как 0.1
/// (в игре ни одна лоусек-система не выглядит как 0.0).
pub fn display_sec(sec: f64) -> f64 {
    if sec > 0.0 && sec < 0.05 {
        return 0.1;
    }
    // 0.45 в f64 чуть меньше 0.45 — округляем с допуском, как игра (0.45 → 0.5)
    let v = (sec * 10.0 + if sec >= 0.0 { 1e-9 } else { -1e-9 }).round() / 10.0;
    if v == 0.0 { 0.0 } else { v }
}

/// Хайсек — отображаемый sec ≥ 0.5 (то есть настоящий ≥ 0.45).
pub fn is_highsec(sec: f64) -> bool {
    display_sec(sec) >= 0.5 - 1e-9
}

// ---------------------------------------------------------------- карта

/// Система k-space из вшитой карты.
#[derive(Debug, Clone)]
pub struct SysInfo {
    pub id: u32,
    pub name: String,
    /// Настоящий security (SDE), не округлённый.
    pub sec: f64,
    pub region_id: u32,
    pub constellation_id: u32,
    /// Есть NPC-станция (можно пристыковаться).
    pub station: bool,
    /// Pochven: обычных врат в остальную k-space нет.
    pub pochven: bool,
    /// Соседи по звёздным вратам.
    pub neighbors: Vec<u32>,
}

pub struct Map {
    pub systems: Vec<SysInfo>,
    by_id: HashMap<u32, usize>,
    by_name: HashMap<String, usize>,
    pub regions: HashMap<u32, String>,
    pub constellations: HashMap<u32, String>,
    pub source: String,
    pub generated: String,
}

#[derive(Deserialize)]
struct MapFile {
    source: String,
    generated: String,
    regions: HashMap<String, String>,
    constellations: HashMap<String, String>,
    systems: Vec<(u32, String, f64, u32, u32, u8, Vec<u32>)>,
}

/// Вшитая карта (SDE CCP, см. `tools/gen_map.py`).
pub static MAP_JSON: &str = include_str!("../data/map.json");

static MAP: Lazy<Map> = Lazy::new(|| Map::from_json(MAP_JSON).expect("data/map.json"));

/// Карта k-space (разбирается один раз).
pub fn map() -> &'static Map {
    &MAP
}

impl Map {
    pub fn from_json(s: &str) -> Result<Map, String> {
        let f: MapFile = serde_json::from_str(s).map_err(|x| x.to_string())?;
        let ids = |m: HashMap<String, String>| m.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect();
        let systems: Vec<SysInfo> = f
            .systems
            .into_iter()
            .map(|(id, name, sec, region_id, constellation_id, flags, neighbors)| SysInfo {
                id,
                name,
                sec,
                region_id,
                constellation_id,
                station: flags & 1 != 0,
                pochven: flags & 2 != 0,
                neighbors,
            })
            .collect();
        let by_id = systems.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let by_name = systems.iter().enumerate().map(|(i, s)| (s.name.to_lowercase(), i)).collect();
        Ok(Map { systems, by_id, by_name, regions: ids(f.regions), constellations: ids(f.constellations), source: f.source, generated: f.generated })
    }

    pub fn get(&self, id: u32) -> Option<&SysInfo> {
        self.by_id.get(&id).map(|&i| &self.systems[i])
    }

    /// Система по имени (без учёта регистра) — система входа из логов.
    pub fn by_name(&self, name: &str) -> Option<&SysInfo> {
        self.by_name.get(&name.trim().to_lowercase()).map(|&i| &self.systems[i])
    }

    pub fn region(&self, id: u32) -> &str {
        self.regions.get(&id).map(String::as_str).unwrap_or("")
    }

    pub fn hit(&self, s: &SysInfo) -> SystemHit {
        SystemHit { id: s.id, name: s.name.clone(), sec: display_sec(s.sec), region: self.region(s.region_id).to_string() }
    }

    /// Автодополнение базы: сначала имена с начала строки, потом вхождения; Pochven не предлагается.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SystemHit> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let mut v: Vec<(u8, &SysInfo)> = self
            .systems
            .iter()
            .filter(|s| !s.pochven)
            .filter_map(|s| {
                let n = s.name.to_lowercase();
                if n == q {
                    Some((0, s))
                } else if n.starts_with(&q) {
                    Some((1, s))
                } else if n.contains(&q) {
                    Some((2, s))
                } else {
                    None
                }
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.len().cmp(&b.1.name.len())).then(a.1.name.cmp(&b.1.name)));
        v.into_iter().take(limit).map(|(_, s)| self.hit(s)).collect()
    }

    /// Прыжков от базы до каждой системы в радиусе `max` (BFS по вратам, база — 0).
    /// `highsec_route` — маршрут только через хайсек (в лоусек/нули не заходим; сама база может быть любой).
    pub fn bfs(&self, base: u32, max: u32, highsec_route: bool) -> HashMap<u32, u32> {
        let mut dist = HashMap::new();
        if self.get(base).is_none() {
            return dist;
        }
        dist.insert(base, 0);
        let mut q = VecDeque::from([base]);
        while let Some(cur) = q.pop_front() {
            let d = dist[&cur];
            if d >= max {
                continue;
            }
            let Some(s) = self.get(cur) else { continue };
            for &n in &s.neighbors {
                if dist.contains_key(&n) {
                    continue;
                }
                let Some(ns) = self.get(n) else { continue };
                if highsec_route && !is_highsec(ns.sec) {
                    continue;
                }
                dist.insert(n, d + 1);
                q.push_back(n);
            }
        }
        dist
    }
}

/// Вариант автодополнения базы.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SystemHit {
    pub id: u32,
    pub name: String,
    /// Отображаемый security (как в игре).
    pub sec: f64,
    pub region: String,
}

// ---------------------------------------------------------------- хранение

pub(crate) fn migrate(db: &Connection) -> Result<(), String> {
    let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
    if v >= SCHEMA_SYSTEMS {
        return Ok(());
    }
    db.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS sys_hours (
           kind TEXT NOT NULL,          -- jumps | kills
           hour TEXT NOT NULL,          -- Last-Modified ответа ESI (UTC)
           fetched_at TEXT NOT NULL,
           data BLOB NOT NULL,          -- jumps: (id u32, jumps u32)…; kills: (id u32, ship u32, pod u32, npc u32)… LE
           PRIMARY KEY (kind, hour)
         );
         CREATE TABLE IF NOT EXISTS sys_poll (
           kind TEXT PRIMARY KEY,
           last_modified TEXT,
           expires TEXT,
           next_at TEXT,
           last_at TEXT,
           error TEXT
         );
         PRAGMA user_version={SCHEMA_SYSTEMS};"
    ))
    .map_err(e)
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Хранить ли систему: хай- и лоусек (отображаемый sec ≥ 0.1), не Pochven.
fn keep(map: &Map, id: u32) -> bool {
    map.get(id).is_some_and(|s| !s.pochven && display_sec(s.sec) >= 0.1 - 1e-9)
}

pub fn encode_jumps(map: &Map, v: &[SystemJumps]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 8);
    for j in v.iter().filter(|j| j.ship_jumps > 0 && keep(map, j.system_id)) {
        out.extend_from_slice(&j.system_id.to_le_bytes());
        out.extend_from_slice(&j.ship_jumps.to_le_bytes());
    }
    out
}

pub fn encode_kills(map: &Map, v: &[SystemKills]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 16);
    for k in v.iter().filter(|k| k.ship_kills + k.pod_kills + k.npc_kills > 0 && keep(map, k.system_id)) {
        for x in [k.system_id, k.ship_kills, k.pod_kills, k.npc_kills] {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    out
}

/// Значения одного часа по системе: прыжки или [корабли, капсулы, NPC].
fn decode(kind: &str, b: &[u8], want: &dyn Fn(u32) -> bool) -> HashMap<u32, [u32; 3]> {
    let step = if kind == KIND_JUMPS { 8 } else { 16 };
    let mut m = HashMap::new();
    let mut i = 0;
    while i + step <= b.len() {
        let id = u32_at(b, i);
        if want(id) {
            let v = if step == 8 { [u32_at(b, i + 4), 0, 0] } else { [u32_at(b, i + 4), u32_at(b, i + 8), u32_at(b, i + 12)] };
            m.insert(id, v);
        }
        i += step;
    }
    m
}

/// Состояние опроса одного вида данных.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct PollState {
    pub kind: String,
    /// `Last-Modified` последнего сохранённого снимка (UTC).
    pub last_modified: Option<String>,
    pub expires: Option<String>,
    /// Когда спросить снова (UTC).
    pub next_at: Option<String>,
    /// Когда спрашивали последний раз (UTC).
    pub last_at: Option<String>,
    pub error: Option<String>,
}

impl Store {
    pub fn sys_poll(&self, kind: &str) -> PollState {
        self.db
            .query_row("SELECT last_modified, expires, next_at, last_at, error FROM sys_poll WHERE kind=?1", [kind], |r| {
                Ok(PollState { kind: kind.into(), last_modified: r.get(0)?, expires: r.get(1)?, next_at: r.get(2)?, last_at: r.get(3)?, error: r.get(4)? })
            })
            .optional()
            .ok()
            .flatten()
            .unwrap_or(PollState { kind: kind.into(), ..Default::default() })
    }

    fn set_sys_poll(&self, p: &PollState) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO sys_poll(kind, last_modified, expires, next_at, last_at, error) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(kind) DO UPDATE SET last_modified=excluded.last_modified, expires=excluded.expires,
                   next_at=excluded.next_at, last_at=excluded.last_at, error=excluded.error",
                params![p.kind, p.last_modified, p.expires, p.next_at, p.last_at, p.error],
            )
            .map(|_| ())
            .map_err(e)
    }

    /// Сохранить снимок часа (повтор того же `hour` — игнор) и удалить старше 30 дней. `true` — сохранён новый.
    pub fn save_sys_hour(&self, kind: &str, hour: NaiveDateTime, fetched: NaiveDateTime, data: &[u8]) -> Result<bool, String> {
        let n = self
            .db
            .execute("INSERT OR IGNORE INTO sys_hours(kind, hour, fetched_at, data) VALUES(?1,?2,?3,?4)", params![kind, iso(hour), iso(fetched), data])
            .map_err(e)?;
        self.db.execute("DELETE FROM sys_hours WHERE hour < ?1", [iso(fetched - Duration::days(KEEP_DAYS))]).map_err(e)?;
        Ok(n > 0)
    }

    /// Снимки вида `kind` новее `since`: (час, данные).
    fn sys_hours(&self, kind: &str, since: NaiveDateTime) -> Vec<(NaiveDateTime, Vec<u8>)> {
        let Ok(mut st) = self.db.prepare("SELECT hour, data FROM sys_hours WHERE kind=?1 AND hour > ?2 ORDER BY hour") else { return vec![] };
        let it = st.query_map(params![kind, iso(since)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)));
        it.map(|x| x.flatten().filter_map(|(h, d)| Some((parse_iso(&h)?, d))).collect()).unwrap_or_default()
    }

    /// Сколько своих забегов начиналось из каждой системы (система входа из логов; ключ — имя в нижнем регистре).
    pub fn runs_by_entry_system(&self) -> HashMap<String, u32> {
        let Ok(mut st) = self.db.prepare(
            "SELECT lower(json_extract(json, '$.entry_system')) AS s, COUNT(*) FROM runs WHERE s IS NOT NULL AND s <> '' GROUP BY s",
        ) else {
            return HashMap::new();
        };
        let it = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)));
        it.map(|x| x.flatten().collect()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------- опрос ESI

/// Итог одного прохода опроса.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SysSync {
    /// HTTP-запросов за проход.
    pub requests: u32,
    /// Виды, по которым сохранён новый снимок.
    pub saved: Vec<String>,
    /// Ответ не изменился (тот же `Last-Modified`) — не сохраняли.
    pub unchanged: Vec<String>,
    pub errors: Vec<(String, String)>,
}

/// Пора ли спрашивать вид `kind`.
pub fn due(store: &Store, kind: &str, now: NaiveDateTime) -> bool {
    store.sys_poll(kind).next_at.as_deref().and_then(parse_iso).is_none_or(|t| now >= t)
}

/// Опросить ESI по видам, у которых подошёл срок (не больше одного запроса каждого вида за проход).
/// Следующий запрос — после `Expires` + 30 с, но не раньше чем через [`MIN_INTERVAL_MIN`] минут: всего 2 запроса в час.
pub fn sync(esi: &Esi, store: &Store, now: NaiveDateTime) -> SysSync {
    let map = map();
    let mut out = SysSync::default();
    for kind in KINDS {
        if !due(store, kind, now) {
            continue;
        }
        let before = esi.requests();
        let mut p = store.sys_poll(kind);
        p.last_at = Some(iso(now));
        let r: Result<(Option<NaiveDateTime>, Option<NaiveDateTime>, Vec<u8>), EsiError> = if kind == KIND_JUMPS {
            esi.system_jumps().map(|f| (f.last_modified, f.expires, encode_jumps(map, &f.data)))
        } else {
            esi.system_kills().map(|f| (f.last_modified, f.expires, encode_kills(map, &f.data)))
        };
        out.requests += (esi.requests() - before) as u32;
        match r {
            Ok((lm, exp, data)) => {
                // без Last-Modified — час запроса
                let hour = lm.unwrap_or_else(|| now.with_minute(0).and_then(|t| t.with_second(0)).unwrap_or(now));
                let same = p.last_modified.as_deref().and_then(parse_iso) == Some(hour);
                if same {
                    out.unchanged.push(kind.into());
                } else {
                    match store.save_sys_hour(kind, hour, now, &data) {
                        Ok(true) => out.saved.push(kind.into()),
                        Ok(false) => out.unchanged.push(kind.into()),
                        Err(x) => out.errors.push((kind.into(), x)),
                    }
                    p.last_modified = Some(iso(hour));
                }
                let floor = now + Duration::minutes(MIN_INTERVAL_MIN);
                let next = exp.map(|x| x + Duration::seconds(SLACK_S)).unwrap_or(floor).max(floor);
                p.expires = exp.map(iso);
                p.next_at = Some(iso(next));
                p.error = None;
            }
            Err(x) => {
                // сбор фоновый и не срочный: после ошибки — не раньше чем через 15 мин (лимит ошибок ESI не тратим)
                p.next_at = Some(iso(now + Duration::seconds(x.retry_after_s().max(15 * 60) as i64)));
                p.error = Some(x.to_string());
                out.errors.push((kind.into(), x.to_string()));
            }
        }
        if let Err(x) = store.set_sys_poll(&p) {
            out.errors.push((kind.into(), x));
        }
    }
    out
}

// ---------------------------------------------------------------- агрегаты

/// Активность системы по накопленной истории. `None` — данных за окно нет.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct SysStats {
    /// Прыжков за последний час (самый свежий снимок, если ему ≤ 2 ч).
    pub jumps_1h: Option<u32>,
    /// Среднее прыжков в час по снимкам за 24 ч / 7 дней.
    pub jumps_avg_24h: Option<f64>,
    pub jumps_avg_7d: Option<f64>,
    /// Уничтожено кораблей игроков: за последний час / сумма за 24 ч / 7 дней.
    pub ships_1h: Option<u32>,
    pub ships_24h: Option<u32>,
    pub ships_7d: Option<u32>,
    /// Капсул: за последний час / за 24 ч.
    pub pods_1h: Option<u32>,
    pub pods_24h: Option<u32>,
    /// NPC (пираты и полиция): за последний час / за 24 ч.
    pub npc_1h: Option<u32>,
    pub npc_24h: Option<u32>,
}

/// Сколько часов истории накоплено — UI пишет честно: «данные за 3 ч из 24».
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Coverage {
    pub jumps_24h: u32,
    pub jumps_7d: u32,
    pub kills_24h: u32,
    pub kills_7d: u32,
    /// Всего часов (прыжки) за 30 дней.
    pub jumps_30d: u32,
    /// Самый старый снимок (UTC).
    pub first_at: Option<String>,
    /// Свежий снимок «за последний час» есть.
    pub fresh_jumps: bool,
    pub fresh_kills: bool,
}

/// Снимки обоих видов за 7 дней, только нужные системы.
pub struct History {
    jumps: Vec<(NaiveDateTime, HashMap<u32, [u32; 3]>)>,
    kills: Vec<(NaiveDateTime, HashMap<u32, [u32; 3]>)>,
    now: NaiveDateTime,
}

impl History {
    pub fn load(store: &Store, ids: &HashSet<u32>, now: NaiveDateTime, days: i64) -> History {
        let since = now - Duration::days(days);
        let want = |id: u32| ids.contains(&id);
        let rd = |k: &str| store.sys_hours(k, since).into_iter().map(|(h, d)| (h, decode(k, &d, &want))).collect::<Vec<_>>();
        History { jumps: rd(KIND_JUMPS), kills: rd(KIND_KILLS), now }
    }

    /// Из готовых снимков (тесты).
    pub fn from_parts(jumps: Vec<(NaiveDateTime, HashMap<u32, [u32; 3]>)>, kills: Vec<(NaiveDateTime, HashMap<u32, [u32; 3]>)>, now: NaiveDateTime) -> History {
        History { jumps, kills, now }
    }

    fn within(&self, t: NaiveDateTime, hours: i64) -> bool {
        t > self.now - Duration::hours(hours) && t <= self.now + Duration::minutes(5)
    }

    pub fn coverage(&self) -> Coverage {
        let cnt = |v: &[(NaiveDateTime, HashMap<u32, [u32; 3]>)], h: i64| v.iter().filter(|(t, _)| self.within(*t, h)).count() as u32;
        let fresh = |v: &[(NaiveDateTime, HashMap<u32, [u32; 3]>)]| v.last().is_some_and(|(t, _)| self.within(*t, FRESH_H));
        Coverage {
            jumps_24h: cnt(&self.jumps, 24),
            jumps_7d: cnt(&self.jumps, 24 * 7),
            kills_24h: cnt(&self.kills, 24),
            kills_7d: cnt(&self.kills, 24 * 7),
            jumps_30d: cnt(&self.jumps, 24 * KEEP_DAYS),
            first_at: self.jumps.iter().chain(self.kills.iter()).map(|(t, _)| *t).min().map(iso),
            fresh_jumps: fresh(&self.jumps),
            fresh_kills: fresh(&self.kills),
        }
    }

    pub fn stats(&self, id: u32) -> SysStats {
        let last = |v: &[(NaiveDateTime, HashMap<u32, [u32; 3]>)], i: usize| -> Option<u32> {
            let (t, m) = v.last()?;
            self.within(*t, FRESH_H).then(|| m.get(&id).map(|x| x[i]).unwrap_or(0))
        };
        let sum = |v: &[(NaiveDateTime, HashMap<u32, [u32; 3]>)], h: i64, i: usize| -> Option<(u32, u32)> {
            let w: Vec<u32> = v.iter().filter(|(t, _)| self.within(*t, h)).map(|(_, m)| m.get(&id).map(|x| x[i]).unwrap_or(0)).collect();
            (!w.is_empty()).then(|| (w.iter().sum(), w.len() as u32))
        };
        let avg = |x: Option<(u32, u32)>| x.map(|(s, n)| s as f64 / n as f64);
        SysStats {
            jumps_1h: last(&self.jumps, 0),
            jumps_avg_24h: avg(sum(&self.jumps, 24, 0)),
            jumps_avg_7d: avg(sum(&self.jumps, 24 * 7, 0)),
            ships_1h: last(&self.kills, 0),
            ships_24h: sum(&self.kills, 24, 0).map(|x| x.0),
            ships_7d: sum(&self.kills, 24 * 7, 0).map(|x| x.0),
            pods_1h: last(&self.kills, 1),
            pods_24h: sum(&self.kills, 24, 1).map(|x| x.0),
            npc_1h: last(&self.kills, 2),
            npc_24h: sum(&self.kills, 24, 2).map(|x| x.0),
        }
    }
}

/// «Оценка спокойствия» 0–100 (больше — спокойнее):
/// `100 − прыжки/ч ÷ 2 − 5 × уничтожено судов за 24 ч − 2 × капсул за 24 ч`, обрезается до 0..100.
/// Прыжки/ч — среднее за 24 ч (нет — за последний час). Убийства — сумма по накопленным часам за 24 ч.
/// NPC не штрафуются (это пираты/полиция, не игроки). Нет данных о прыжках — `None`.
pub fn calm_score(s: &SysStats) -> Option<f64> {
    let j = s.jumps_avg_24h.or(s.jumps_1h.map(f64::from))?;
    let k = s.ships_24h.unwrap_or(0) as f64;
    let p = s.pods_24h.unwrap_or(0) as f64;
    Some((100.0 - j / 2.0 - 5.0 * k - 2.0 * p).clamp(0.0, 100.0).round())
}

// ---------------------------------------------------------------- запрос UI

/// Фильтры вкладки (они же — в `Settings.systems`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SystemsQuery {
    /// База (система отсчёта); `None` — не выбрана.
    pub base: Option<u32>,
    /// Радиус, прыжков (1..=15), по умолчанию 5.
    pub radius: u32,
    /// Только хайсек (отображаемый sec ≥ 0.5), по умолчанию да.
    pub only_highsec: bool,
    /// Минимальный отображаемый sec (`None` — без ограничения).
    pub min_sec: Option<f64>,
    /// Только системы с NPC-станцией.
    pub only_station: bool,
    /// Расстояние — по маршруту только через хайсек.
    pub highsec_route: bool,
}

impl Default for SystemsQuery {
    fn default() -> Self {
        Self { base: None, radius: 5, only_highsec: true, min_sec: None, only_station: false, highsec_route: false }
    }
}

/// Строка таблицы.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SystemRow {
    pub id: u32,
    pub name: String,
    /// Отображаемый security (как в игре) и настоящий.
    pub sec: f64,
    pub sec_raw: f64,
    pub region: String,
    pub constellation: String,
    /// Прыжков от базы.
    pub jumps_from_base: u32,
    pub station: bool,
    #[serde(flatten)]
    pub stats: SysStats,
    /// «Оценка спокойствия» (см. [`calm_score`]).
    pub calm: Option<f64>,
    /// Своих забегов из этой системы (система входа по логам, локально).
    pub my_runs: u32,
}

/// Ответ `systems_view`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SystemsView {
    pub base: Option<SystemHit>,
    pub rows: Vec<SystemRow>,
    pub coverage: Coverage,
    pub poll: Vec<PollState>,
    pub map_source: String,
    pub map_generated: String,
}

/// Фильтр строки (кроме радиуса).
pub fn passes(q: &SystemsQuery, s: &SysInfo) -> bool {
    let d = display_sec(s.sec);
    !s.pochven
        && (!q.only_highsec || is_highsec(s.sec))
        && q.min_sec.is_none_or(|m| d >= m - 1e-9)
        && (!q.only_station || s.station)
}

/// Таблица систем вокруг базы.
pub fn view(store: &Store, q: &SystemsQuery, now: NaiveDateTime) -> SystemsView {
    let map = map();
    let base = q.base.and_then(|b| map.get(b));
    let dist = match base {
        Some(b) => map.bfs(b.id, q.radius.clamp(1, MAX_RADIUS), q.highsec_route),
        None => HashMap::new(),
    };
    let cand: Vec<(&SysInfo, u32)> = dist.iter().filter_map(|(id, d)| Some((map.get(*id)?, *d))).filter(|(s, _)| passes(q, s)).collect();
    let ids: HashSet<u32> = cand.iter().map(|(s, _)| s.id).collect();
    let hist = History::load(store, &ids, now, 7);
    let mine = store.runs_by_entry_system();
    let mut rows: Vec<SystemRow> = cand
        .into_iter()
        .map(|(s, d)| {
            let stats = hist.stats(s.id);
            SystemRow {
                id: s.id,
                name: s.name.clone(),
                sec: display_sec(s.sec),
                sec_raw: s.sec,
                region: map.region(s.region_id).to_string(),
                constellation: map.constellations.get(&s.constellation_id).cloned().unwrap_or_default(),
                jumps_from_base: d,
                station: s.station,
                calm: calm_score(&stats),
                stats,
                my_runs: mine.get(&s.name.to_lowercase()).copied().unwrap_or(0),
            }
        })
        .collect();
    rows.sort_by(|a, b| a.jumps_from_base.cmp(&b.jumps_from_base).then(a.name.cmp(&b.name)));
    SystemsView {
        base: base.map(|b| map.hit(b)),
        rows,
        coverage: hist.coverage(),
        poll: KINDS.iter().map(|k| store.sys_poll(k)).collect(),
        map_source: map.source.clone(),
        map_generated: map.generated.clone(),
    }
}

/// Час суток (UTC) по накопленной истории: среднее за снимки этого часа.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct HourBucket {
    /// Час UTC (0..23) начала часа, за который снимок (`Last-Modified` − 1 ч).
    pub hour: u32,
    pub jumps: Option<f64>,
    /// Уничтожено кораблей + капсул (игроки).
    pub kills: Option<f64>,
    pub npc: Option<f64>,
    /// Снимков в этом часе (прыжки / убийства).
    pub samples: u32,
    pub kill_samples: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SystemHours {
    pub id: u32,
    pub name: String,
    pub hours: Vec<HourBucket>,
    /// Всего часов истории (прыжки), по которым построено.
    pub total: u32,
}

/// «Тихие часы»: распределение прыжков и убийств по часам суток (UTC) за 30 дней.
pub fn system_hours(store: &Store, id: u32, now: NaiveDateTime) -> Option<SystemHours> {
    let s = map().get(id)?;
    let ids: HashSet<u32> = [id].into();
    let want = |x: u32| ids.contains(&x);
    let since = now - Duration::days(KEEP_DAYS);
    let mut b: Vec<HourBucket> = (0..24).map(|h| HourBucket { hour: h, ..Default::default() }).collect();
    let mut sums = [[0f64; 3]; 24];
    let mut total = 0;
    for (kind, col) in [(KIND_JUMPS, 0usize), (KIND_KILLS, 1)] {
        for (t, data) in store.sys_hours(kind, since) {
            let h = (t - Duration::hours(1)).hour() as usize;
            let v = decode(kind, &data, &want).get(&id).copied().unwrap_or([0; 3]);
            if col == 0 {
                sums[h][0] += v[0] as f64;
                b[h].samples += 1;
                total += 1;
            } else {
                sums[h][1] += (v[0] + v[1]) as f64;
                sums[h][2] += v[2] as f64;
                b[h].kill_samples += 1;
            }
        }
    }
    for (h, x) in b.iter_mut().enumerate() {
        if x.samples > 0 {
            x.jumps = Some(sums[h][0] / x.samples as f64);
        }
        if x.kill_samples > 0 {
            x.kills = Some(sums[h][1] / x.kill_samples as f64);
            x.npc = Some(sums[h][2] / x.kill_samples as f64);
        }
    }
    Some(SystemHours { id, name: s.name.clone(), hours: b, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        parse_iso(s).unwrap()
    }

    #[test]
    fn display_sec_rounding() {
        assert_eq!(display_sec(0.945913), 0.9);
        assert_eq!(display_sec(0.95), 1.0);
        assert_eq!(display_sec(0.45), 0.5);
        assert_eq!(display_sec(0.4499), 0.4);
        assert_eq!(display_sec(0.04), 0.1, "0.0 < sec < 0.05 показывается как 0.1");
        assert_eq!(display_sec(0.0001), 0.1);
        assert_eq!(display_sec(0.0), 0.0);
        assert_eq!(display_sec(-0.01), 0.0);
        assert_eq!(display_sec(-0.05), -0.1);
        assert_eq!(display_sec(-0.44), -0.4);
        assert!(is_highsec(0.45) && is_highsec(0.5054) && !is_highsec(0.4205) && !is_highsec(0.4499));
    }

    #[test]
    fn embedded_map_is_sane() {
        let m = map();
        assert!(m.systems.len() > 5000, "{}", m.systems.len());
        assert!(m.source.contains("Static Data Export"));
        let jita = m.by_name("jita").unwrap();
        assert_eq!(jita.id, 30000142);
        assert!(jita.station && is_highsec(jita.sec));
        assert_eq!(m.region(jita.region_id), "The Forge");
        let perimeter = m.by_name("Perimeter").unwrap();
        assert!(jita.neighbors.contains(&perimeter.id) && perimeter.neighbors.contains(&jita.id), "врата в обе стороны");
        // граф симметричен
        for s in &m.systems {
            for n in &s.neighbors {
                assert!(m.get(*n).unwrap().neighbors.contains(&s.id), "{} → {}", s.name, n);
            }
        }
        assert!(m.systems.iter().any(|s| s.pochven));
        assert!(m.systems.iter().all(|s| s.id < 31_000_000), "без вормхолов и абисса");
    }

    #[test]
    fn search_prefix_first() {
        let v = map().search("jit", 5);
        assert_eq!(v[0].name, "Jita");
        assert_eq!(v[0].sec, 0.9);
        assert_eq!(v[0].region, "The Forge");
        assert!(map().search("", 5).is_empty());
        let v = map().search("ita", 50);
        assert!(v.iter().any(|h| h.name == "Jita"), "вхождение в середине имени");
        assert!(map().search("Niarja", 5).is_empty(), "Pochven в базу не предлагается");
    }

    /// Маленький граф: A(0.9)–B(0.3)–C(0.8), A–D(0.6)–E(0.5)–C; F(0.7, Pochven) соседа нет.
    fn toy() -> Map {
        let j = r#"{"source":"test","generated":"2026-12-13","regions":{"1":"R"},"constellations":{"2":"K"},
          "systems":[[1,"A",0.9,1,2,1,[2,4]],[2,"B",0.3,1,2,0,[1,3]],[3,"C",0.8,1,2,1,[2,5]],
                     [4,"D",0.6,1,2,0,[1,5]],[5,"E",0.46,1,2,0,[4,3]],[6,"F",0.7,1,2,2,[]]]}"#;
        Map::from_json(j).unwrap()
    }

    #[test]
    fn bfs_with_and_without_highsec_route() {
        let m = toy();
        let d = m.bfs(1, 5, false);
        assert_eq!((d[&1], d[&2], d[&3], d[&4], d[&5]), (0, 1, 2, 1, 2));
        let d = m.bfs(1, 5, true);
        assert!(!d.contains_key(&2), "лоусек B не проходим");
        assert_eq!((d[&3], d[&5]), (3, 2), "до C — в обход через D, E");
        let d = m.bfs(1, 1, false);
        assert_eq!(d.len(), 3, "радиус 1: A, B, D");
        assert!(m.bfs(99, 5, false).is_empty());
    }

    #[test]
    fn filters() {
        let m = toy();
        let q = SystemsQuery::default();
        let ok = |q: &SystemsQuery, n: &str| passes(q, m.by_name(n).unwrap());
        assert!(ok(&q, "A") && ok(&q, "E") && !ok(&q, "B"), "только хайсек: E (0.46 → 0.5) проходит, B нет");
        assert!(!ok(&q, "F"), "Pochven никогда");
        let q2 = SystemsQuery { only_highsec: false, ..Default::default() };
        assert!(ok(&q2, "B"));
        let q3 = SystemsQuery { min_sec: Some(0.7), ..Default::default() };
        assert!(ok(&q3, "C") && !ok(&q3, "D"));
        let q4 = SystemsQuery { only_station: true, ..Default::default() };
        assert!(ok(&q4, "A") && !ok(&q4, "D"));
    }

    #[test]
    fn calm_formula() {
        let s = SysStats { jumps_avg_24h: Some(20.0), ships_24h: Some(2), pods_24h: Some(1), ..Default::default() };
        assert_eq!(calm_score(&s), Some(100.0 - 10.0 - 10.0 - 2.0));
        let s = SysStats { jumps_1h: Some(10), ..Default::default() };
        assert_eq!(calm_score(&s), Some(95.0), "нет среднего — по последнему часу");
        let s = SysStats { jumps_avg_24h: Some(1500.0), ..Default::default() };
        assert_eq!(calm_score(&s), Some(0.0));
        assert_eq!(calm_score(&SysStats { npc_24h: Some(500), ..Default::default() }), None, "без прыжков — нет оценки");
        let s = SysStats { jumps_avg_24h: Some(0.0), npc_24h: Some(300), ..Default::default() };
        assert_eq!(calm_score(&s), Some(100.0), "NPC не штрафуются");
    }

    fn hm(v: &[(u32, [u32; 3])]) -> HashMap<u32, [u32; 3]> {
        v.iter().copied().collect()
    }

    #[test]
    fn aggregates_24h_and_7d() {
        let now = t("2026-12-13T12:10:00");
        // прыжки: 3 часа подряд (10, 20, 30) + один 3 дня назад (100) + один 8 дней назад (1000, вне 7д)
        let jumps = vec![
            (t("2026-12-05T12:00:00"), hm(&[(7, [1000, 0, 0])])),
            (t("2026-12-10T12:00:00"), hm(&[(7, [100, 0, 0])])),
            (t("2026-12-13T10:00:00"), hm(&[(7, [10, 0, 0])])),
            (t("2026-12-13T11:00:00"), hm(&[(7, [20, 0, 0])])),
            (t("2026-12-13T12:00:00"), hm(&[(7, [30, 0, 0]), (8, [5, 0, 0])])),
        ];
        let kills = vec![
            (t("2026-12-09T12:00:00"), hm(&[(7, [4, 1, 50])])),
            (t("2026-12-13T11:00:00"), hm(&[(7, [1, 1, 7])])),
            (t("2026-12-13T12:00:00"), hm(&[(8, [2, 0, 0])])),
        ];
        let h = History::from_parts(jumps, kills, now);
        let s = h.stats(7);
        assert_eq!(s.jumps_1h, Some(30));
        assert_eq!(s.jumps_avg_24h, Some(20.0));
        assert_eq!(s.jumps_avg_7d, Some(40.0), "(10+20+30+100)/4");
        assert_eq!((s.ships_1h, s.ships_24h, s.ships_7d), (Some(0), Some(1), Some(5)), "в последнем часе системы 7 нет — 0");
        assert_eq!((s.pods_1h, s.pods_24h), (Some(0), Some(1)));
        assert_eq!((s.npc_1h, s.npc_24h), (Some(0), Some(7)));
        let c = h.coverage();
        assert_eq!((c.jumps_24h, c.jumps_7d, c.kills_24h, c.kills_7d), (3, 4, 2, 3));
        assert!(c.fresh_jumps && c.fresh_kills);
        // система, которой нет ни в одном снимке, — нули, а не «нет данных»
        let z = h.stats(99);
        assert_eq!((z.jumps_1h, z.jumps_avg_24h, z.ships_24h), (Some(0), Some(0.0), Some(0)));
        // старые данные: «за последний час» нет
        let old = History::from_parts(vec![(t("2026-12-13T08:00:00"), hm(&[(7, [5, 0, 0])]))], vec![], now);
        let s = old.stats(7);
        assert_eq!((s.jumps_1h, s.jumps_avg_24h, s.ships_24h), (None, Some(5.0), None));
        assert!(!old.coverage().fresh_jumps);
    }

    #[test]
    fn parse_esi_answers_and_encode() {
        let j: Vec<SystemJumps> = serde_json::from_str(r#"[{"ship_jumps":12,"system_id":30000142},{"ship_jumps":3,"system_id":30003504},{"ship_jumps":0,"system_id":30000144}]"#).unwrap();
        let k: Vec<SystemKills> =
            serde_json::from_str(r#"[{"npc_kills":40,"pod_kills":1,"ship_kills":2,"system_id":30000142},{"npc_kills":5,"system_id":30000144}]"#).unwrap();
        assert_eq!(k[1], SystemKills { system_id: 30000144, ship_kills: 0, pod_kills: 0, npc_kills: 5 });
        let m = map();
        let bj = encode_jumps(m, &j);
        assert_eq!(bj.len(), 8, "Pochven и нули не хранятся");
        let all = |_: u32| true;
        assert_eq!(decode(KIND_JUMPS, &bj, &all)[&30000142], [12, 0, 0]);
        let bk = encode_kills(m, &k);
        let d = decode(KIND_KILLS, &bk, &all);
        assert_eq!(d[&30000142], [2, 1, 40]);
        assert_eq!(d[&30000144], [0, 0, 5]);
    }

    #[test]
    fn migration_creates_tables_and_bumps_version() {
        let s = Store::memory().unwrap();
        let v: i64 = s.db.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, SCHEMA_SYSTEMS);
        // база 0.4.0 (user_version 4, таблиц нет) → миграция
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA user_version=4").unwrap();
        migrate(&db).unwrap();
        let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 5);
        db.execute("INSERT INTO sys_hours(kind,hour,fetched_at,data) VALUES('jumps','x','y',x'00')", []).unwrap();
        migrate(&db).unwrap(); // повторно — ничего
        let n: i64 = db.query_row("SELECT COUNT(*) FROM sys_hours", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn save_dedups_and_prunes() {
        let s = Store::memory().unwrap();
        let h = t("2026-12-13T10:00:00");
        assert!(s.save_sys_hour(KIND_JUMPS, h, h, &[1, 0, 0, 0, 2, 0, 0, 0]).unwrap());
        assert!(!s.save_sys_hour(KIND_JUMPS, h, h, &[1, 0, 0, 0, 2, 0, 0, 0]).unwrap(), "тот же час — второй раз не сохраняется");
        let later = h + Duration::days(31);
        assert!(s.save_sys_hour(KIND_JUMPS, later, later, &[]).unwrap());
        let n: i64 = s.db.query_row("SELECT COUNT(*) FROM sys_hours", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "старше 30 дней удалено");
    }

    #[test]
    fn view_and_hours_from_store() {
        let s = Store::memory().unwrap();
        let m = map();
        let jita = m.by_name("Jita").unwrap().id;
        let perimeter = m.by_name("Perimeter").unwrap().id;
        let now = t("2026-12-13T12:10:00");
        for (i, h) in ["2026-12-13T10:00:00", "2026-12-13T11:00:00", "2026-12-13T12:00:00"].iter().enumerate() {
            let j = vec![SystemJumps { system_id: jita, ship_jumps: 1000 }, SystemJumps { system_id: perimeter, ship_jumps: 10 * (i as u32 + 1) }];
            s.save_sys_hour(KIND_JUMPS, t(h), t(h), &encode_jumps(m, &j)).unwrap();
        }
        let k = vec![SystemKills { system_id: perimeter, ship_kills: 1, pod_kills: 1, npc_kills: 0 }];
        s.save_sys_hour(KIND_KILLS, t("2026-12-13T12:00:00"), now, &encode_kills(m, &k)).unwrap();
        // свой забег из Perimeter
        let r: crate::RunSummary = serde_json::from_value(serde_json::json!({
            "id": "a", "char_id": 1, "char_name": "x", "started_at": "2026-12-12T10:00:00", "ended_at": "2026-12-12T10:18:00",
            "duration_s": 1080, "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0,
            "loot_isk": null, "entry_system": "Perimeter"
        }))
        .unwrap();
        s.upsert_run(&r, false).unwrap();
        let q = SystemsQuery { base: Some(jita), radius: 1, ..Default::default() };
        let v = view(&s, &q, now);
        assert_eq!(v.base.as_ref().unwrap().name, "Jita");
        assert_eq!(v.rows[0].name, "Jita");
        assert_eq!(v.rows[0].jumps_from_base, 0);
        assert!(v.rows.iter().all(|r| r.jumps_from_base <= 1 && r.sec >= 0.5));
        let p = v.rows.iter().find(|r| r.id == perimeter).unwrap();
        assert_eq!((p.stats.jumps_1h, p.stats.jumps_avg_24h, p.stats.ships_24h, p.stats.pods_24h), (Some(30), Some(20.0), Some(1), Some(1)));
        assert_eq!(p.calm, Some(100.0 - 10.0 - 5.0 - 2.0));
        assert_eq!(p.my_runs, 1);
        assert_eq!(v.coverage.jumps_24h, 3);
        assert_eq!(v.coverage.kills_24h, 1);
        assert!(view(&s, &SystemsQuery::default(), now).rows.is_empty(), "база не выбрана — пусто");
        let hrs = system_hours(&s, perimeter, now).unwrap();
        assert_eq!(hrs.total, 3);
        assert_eq!(hrs.hours[9].jumps, Some(10.0), "снимок 10:00 — час 09–10 UTC");
        assert_eq!(hrs.hours[11].jumps, Some(30.0));
        assert_eq!(hrs.hours[11].kills, Some(2.0));
        assert_eq!(hrs.hours[3].jumps, None);
    }
}
