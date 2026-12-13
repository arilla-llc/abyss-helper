//! Бюджет запросов ESI на одного персонажа: синтетический «толстый» персонаж
//! (3000 предметов, 600 типов, 3500 сделок, корабль с мутированными модулями).
//! Считаем запросы на каждом шаге и проверяем, что они не превышают лимиты.

use abyss_core::esi::{Esi, Http, HttpResponse, SCOPES};
use abyss_core::fit::{fit_from_snapshot, run_fit};
use abyss_core::price::JitaPrices;
use abyss_core::profit::{current_ship_item, sync_character};
use abyss_core::store::Store;
use chrono::NaiveDateTime;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

const CHAR: u64 = 90000001;
const SHIP: u64 = 9_000_000_001;
const TYPES: i32 = 600;

struct Big {
    /// Сколько типов склада называются как абисс-лут (им нужны детали).
    abyssal: i32,
    phase: Mutex<u32>,
    log: Mutex<Vec<String>>,
}

fn type_group(t: i32) -> i32 {
    1000 + t % 25
}

fn ok(body: String, hour: u32) -> HttpResponse {
    let mut headers = HashMap::new();
    headers.insert("last-modified".into(), format!("Sat, 05 Dec 2026 {hour:02}:00:00 GMT"));
    headers.insert("expires".into(), format!("Sat, 05 Dec 2026 {:02}:00:00 GMT", hour + 1));
    headers.insert("x-pages".into(), "1".into());
    HttpResponse { status: 200, body, headers }
}

impl Big {
    fn assets(&self, phase: u32) -> String {
        let mut v = vec![];
        let mut id = 1_000_000_000u64;
        // 3000 стопок в ангаре по 600 типам
        for i in 0..3000 {
            id += 1;
            let t = 10_000 + (i % TYPES);
            v.push(serde_json::json!({"item_id": id, "type_id": t, "quantity": 5, "is_singleton": false,
                "location_id": 60003760, "location_flag": "Hangar", "location_type": "station"}));
        }
        // корабль + 8 модулей, 4 из них мутированные
        v.push(serde_json::json!({"item_id": SHIP, "type_id": 587, "quantity": 1, "is_singleton": true,
            "location_id": 60003760, "location_flag": "Hangar", "location_type": "station"}));
        for s in 0..8u64 {
            let (t, item) = if s < 4 { (47702, 2_000_000_000 + s) } else { (2048, 3_000_000_000 + s) };
            v.push(serde_json::json!({"item_id": item, "type_id": t, "quantity": 1, "is_singleton": true,
                "location_id": SHIP, "location_flag": format!("MedSlot{s}"), "location_type": "item"}));
        }
        // вторая фаза: лут — 15 новых типов в трюме
        if phase >= 2 {
            for i in 0..15 {
                id += 1;
                v.push(serde_json::json!({"item_id": id, "type_id": 20_000 + i, "quantity": 3, "is_singleton": false,
                    "location_id": SHIP, "location_flag": "Cargo", "location_type": "item"}));
            }
        }
        serde_json::to_string(&v).unwrap()
    }

    fn wallet(&self, from: Option<i64>) -> String {
        // 3500 сделок: первая страница 2500 (самые новые), вторая — 1000
        let top: i64 = 100_000;
        let start = from.unwrap_or(top);
        let v: Vec<_> = (0..2500)
            .map(|k| start - k)
            .filter(|id| *id > top - 3500)
            .map(|id| serde_json::json!({"transaction_id": id, "date": "2026-12-01T10:00:00Z",
                "type_id": 10_000 + (id as i32 % TYPES), "quantity": 1, "unit_price": 1000.0, "is_buy": id % 2 == 0,
                "is_personal": true, "client_id": 1, "journal_ref_id": id, "location_id": 60003760}))
            .collect();
        serde_json::to_string(&v).unwrap()
    }
}

impl Http for Big {
    fn post_json(&self, url: &str, body: &str, _: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(format!("POST {url}"));
        let ids: Vec<i64> = serde_json::from_str(body).unwrap_or_default();
        let out: Vec<_> = ids
            .iter()
            .map(|id| serde_json::json!({"id": id, "name": if (*id as i32) < 10_000 + self.abyssal { format!("Abyssal Type {id}") } else { format!("Type {id}") }, "category": "inventory_type"}))
            .collect();
        Ok(ok(serde_json::to_string(&out).unwrap(), 9))
    }

    fn get(&self, url: &str, _bearer: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(url.to_string());
        let phase = *self.phase.lock().unwrap();
        let hour = 8 + phase;
        if url.starts_with("https://market.fuzzwork.co.uk/aggregates/") {
            let types = url.split("types=").nth(1).unwrap_or("");
            let m: serde_json::Map<String, serde_json::Value> = types
                .split(',')
                .filter(|t| !t.is_empty())
                .map(|t| (t.to_string(), serde_json::json!({"buy": {"max": "100"}, "sell": {"min": "120"}})))
                .collect();
            return Ok(ok(serde_json::Value::Object(m).to_string(), hour));
        }
        let path = url.trim_start_matches("https://esi.evetech.net/latest");
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let q: HashMap<&str, &str> = query.split('&').filter_map(|kv| kv.split_once('=')).collect();
        let seg: Vec<&str> = path.trim_matches('/').split('/').collect();
        let body = match seg.as_slice() {
            ["characters", _, "assets"] => self.assets(phase),
            ["characters", _, "wallet", "transactions"] => self.wallet(q.get("from_id").and_then(|s| s.parse().ok())),
            ["characters", _, "killmails", "recent"] => "[]".into(),
            ["characters", _, "ship"] => format!(r#"{{"ship_item_id": {SHIP}, "ship_name": "Big", "ship_type_id": 587}}"#),
            ["characters", _, "fleet"] => return Ok(HttpResponse { status: 404, body: r#"{"error":"not in fleet"}"#.into(), ..Default::default() }),
            ["dogma", "dynamic", "items", _, _] => {
                r#"{"created_by": 1, "mutator_type_id": 47408, "source_type_id": 527, "dogma_attributes": [{"attribute_id": 20, "value": -60.0}], "dogma_effects": []}"#.into()
            }
            ["universe", "types", id] => {
                let id: i32 = id.parse().unwrap();
                let g = match id {
                    587 => 25,
                    2048 => 60,
                    47702 | 527 => 46,
                    _ => type_group(id),
                };
                format!(r#"{{"type_id": {id}, "name": "Type {id}", "group_id": {g}, "published": true}}"#)
            }
            ["universe", "groups", id] => {
                let id: i32 = id.parse().unwrap();
                let cat = match id {
                    25 => 6,
                    46 | 60 => 7,
                    g if g % 3 == 0 => 8,
                    _ => 7,
                };
                format!(r#"{{"group_id": {id}, "name": "Group {id}", "category_id": {cat}, "published": true}}"#)
            }
            ["markets", "prices"] => "[]".into(),
            ["markets", _, "orders"] => "[]".into(),
            _ => return Ok(HttpResponse { status: 404, body: r#"{"error":"not found"}"#.into(), ..Default::default() }),
        };
        Ok(ok(body, hour))
    }
}

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}

/// Запросы с прошлого среза, сгруппированные по виду маршрута.
fn take(http: &Big) -> (usize, BTreeMap<String, usize>) {
    let log: Vec<String> = std::mem::take(&mut *http.log.lock().unwrap());
    let mut m = BTreeMap::new();
    for u in &log {
        let key = u
            .split('?')
            .next()
            .unwrap()
            .replace("https://esi.evetech.net/latest", "")
            .split('/')
            .map(|s| if s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty() { "{id}" } else { s })
            .collect::<Vec<_>>()
            .join("/");
        *m.entry(key).or_insert(0) += 1;
    }
    (log.len(), m)
}

fn report(step: &str, http: &Big) -> usize {
    let (n, m) = take(http);
    println!("\n== {step}: {n} запросов");
    for (k, v) in m {
        println!("   {v:5}  {k}");
    }
    n
}

#[test]
fn request_budget_per_character() {
    budget(0);
}

/// Худший случай: на складе 300 разных типов абисс-лута/мутаплазмид/филаментов.
#[test]
fn request_budget_abyss_hoarder() {
    budget(300);
}

fn budget(abyssal: i32) {
    let store = Store::memory().unwrap();
    let http = Big { abyssal, phase: Mutex::new(1), log: Mutex::new(vec![]) };
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let scopes: Vec<String> = SCOPES.iter().map(|s| s.to_string()).collect();

    // 1. первое подключение: история кошелька, справочник, склад, фиты
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t("2026-12-05T09:05:00")).unwrap();
    let first = report("первая синхронизация", &http);

    // 2. плановые синхронизации при том же кэше: докачка справочника порциями, потом — только 3 запроса
    let mut same = 0;
    for k in 0..6 {
        sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t(&format!("2026-12-05T09:{:02}:00", 10 + k))).unwrap();
        same = report(&format!("плановая №{} при том же кэше", k + 1), &http);
        assert!(same <= 180, "порция докачки: {same}");
    }

    // 3. новый снимок ассетов, 15 новых типов лута
    *http.phase.lock().unwrap() = 2;
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t("2026-12-05T10:05:00")).unwrap();
    let next = report("синхронизация с новым лутом", &http);

    // 4. вход в абисс: корабль + фит (ESI ship + снимок)
    let (ty, _, item) = current_ship_item(&esi, &store, CHAR, "ACCESS").unwrap();
    run_fit(&esi, &store, CHAR, item.unwrap(), ty, t("2026-12-05T10:06:00")).unwrap();
    let run = report("начало забега (корабль + фит)", &http);

    // 5. второй забег тем же кораблём
    let (ty, _, item) = current_ship_item(&esi, &store, CHAR, "ACCESS").unwrap();
    run_fit(&esi, &store, CHAR, item.unwrap(), ty, t("2026-12-05T10:26:00")).unwrap();
    let run2 = report("второй забег тем же кораблём", &http);

    // 6. открыть «Текущий фит»
    fit_from_snapshot(&esi, &store, CHAR, SHIP, 587).unwrap();
    let fitv = report("экран «Текущий фит»", &http);

    println!("\nИТОГО: первая {first}, повтор {same}, обычная {next}, забег {run}/{run2}, фит {fitv}");
    assert!(same <= 3, "повтор при том же кэше: {same}");
    assert!(next <= 40, "обычная синхронизация: {next}");
    assert!(run2 <= 3, "повторный забег: {run2}");
    assert!(fitv <= 2, "экран фита: {fitv}");
    assert!(first <= 180, "первая синхронизация: {first}");
}

// ---------------------------------------------------------------- «Системы» (0.5.0)

/// Публичный ESI систем: кэш обновляется в :05 каждого часа (`Expires` — следующий :05), `Last-Modified` — :05
/// текущего часа. `stale_once` — CDN один раз отдаёт прошлый ответ (тот же `Last-Modified`).
struct SysEsi {
    now: Mutex<NaiveDateTime>,
    log: Mutex<Vec<String>>,
    stale_once: Mutex<bool>,
}

impl Http for SysEsi {
    fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        assert!(bearer.is_none(), "системы — без авторизации");
        self.log.lock().unwrap().push(url.to_string());
        let now = *self.now.lock().unwrap();
        let mut lm = now.date().and_hms_opt(chrono::Timelike::hour(&now), 5, 0).unwrap();
        if lm > now {
            lm -= chrono::Duration::hours(1);
        }
        let mut stale = self.stale_once.lock().unwrap();
        if *stale && chrono::Timelike::hour(&now) == 2 {
            *stale = false;
            lm -= chrono::Duration::hours(1);
        }
        let exp = lm + chrono::Duration::hours(1);
        let fmt = |t: NaiveDateTime| t.format("%a, %d %b %Y %H:%M:%S GMT").to_string();
        let body = if url.contains("/universe/system_jumps/") {
            r#"[{"ship_jumps":1500,"system_id":30000142},{"ship_jumps":12,"system_id":30000144}]"#
        } else if url.contains("/universe/system_kills/") {
            r#"[{"npc_kills":3,"pod_kills":1,"ship_kills":1,"system_id":30000144}]"#
        } else {
            panic!("лишний запрос: {url}");
        };
        let mut headers = HashMap::new();
        headers.insert("last-modified".into(), fmt(lm));
        headers.insert("expires".into(), fmt(exp));
        Ok(HttpResponse { status: 200, body: body.into(), headers })
    }
}

/// Опрос систем раз в минуту в течение 6 часов: 2 запроса в час (прыжки + убийства), повтор того же
/// `Last-Modified` не сохраняется; вшитая карта — ни одного запроса.
#[test]
fn request_budget_systems() {
    use abyss_core::systems;
    let store = Store::memory().unwrap();
    let http = SysEsi { now: Mutex::new(t("2026-12-05T00:20:00")), log: Mutex::new(vec![]), stale_once: Mutex::new(true) };
    let esi = Esi::new(&http);

    // карта вшита: поиск базы, BFS и таблица — без сети
    let jita = systems::map().by_name("Jita").unwrap().id;
    assert!(!systems::map().search("Jit", 10).is_empty());
    assert!(systems::map().bfs(jita, 5, true).len() > 20);
    assert_eq!(esi.requests(), 0, "карта не запрашивается");

    let start = t("2026-12-05T00:20:00");
    let mut per_hour: BTreeMap<u32, usize> = BTreeMap::new();
    let mut saved = 0;
    let mut unchanged = 0;
    for m in 0..(6 * 60) {
        let now = start + chrono::Duration::minutes(m);
        *http.now.lock().unwrap() = now;
        let before = esi.requests();
        let r = systems::sync(&esi, &store, now);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.requests as usize, esi.requests() - before);
        saved += r.saved.len();
        unchanged += r.unchanged.len();
        *per_hour.entry((m / 60) as u32).or_default() += r.requests as usize;
    }
    println!("\n== системы: запросов по часам {per_hour:?}, сохранено {saved}, без изменений {unchanged}");
    assert!(per_hour.values().all(|&n| n <= 2), "не больше 2 запросов в час: {per_hour:?}");
    assert_eq!(esi.requests(), 12, "6 часов × 2");
    assert_eq!(unchanged, 1, "CDN отдал прошлый ответ — не сохранён второй раз");
    assert_eq!(saved, 11);
    let n: usize = per_hour.values().sum();
    assert_eq!(n, 12);
    let hrs = systems::system_hours(&store, systems::map().by_name("Perimeter").unwrap().id, start + chrono::Duration::hours(6)).unwrap();
    assert_eq!(hrs.total as usize, 5, "один снимок прыжков на час, повтор не задвоен");
    // скользящее окно 60 мин: не больше 2 запросов
    let poll = |k: &str| store.sys_poll(k);
    assert!(poll("jumps").next_at.is_some() && poll("kills").error.is_none());
    let log = http.log.lock().unwrap();
    assert!(log.iter().all(|u| u.contains("datasource=tranquility")));
}
