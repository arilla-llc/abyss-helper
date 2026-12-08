//! Учёт лута по ESI на фикстурах JSON (без сети): два снимка ассетов, сделки, цены, killmail, фиты.

use abyss_core::esi::{Esi, Http, HttpResponse, SCOPES};
use abyss_core::price::JitaPrices;
use abyss_core::profit::{current_ship, fittings, sync_character};
use abyss_core::store::Store;
use abyss_core::{ProfitQuery, RunSummary};
use chrono::NaiveDateTime;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

const CHAR: u64 = 90000001;

/// Отдаёт фикстуры по пути запроса; `phase` выбирает assets_N / wallet_N.
struct Fixtures {
    /// Префикс фикстур assets_/wallet_: "" — основной сценарий, "h" — история до подключения.
    prefix: &'static str,
    phase: Mutex<u32>,
    log: Mutex<Vec<String>>,
}

impl Fixtures {
    fn new(prefix: &'static str, phase: u32) -> Self {
        Fixtures { prefix, phase: Mutex::new(phase), log: Mutex::new(vec![]) }
    }
}

fn fixture(name: &str) -> Option<String> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read_to_string(p).ok()
}

fn not_found() -> HttpResponse {
    HttpResponse { status: 404, body: r#"{"error":"not found"}"#.into(), ..Default::default() }
}

/// Fuzzwork aggregates: из fuzzwork.json — запрошенные типы, неизвестные — нули (как настоящий сервис).
fn fuzzwork(url: &str) -> HttpResponse {
    let all: serde_json::Value = serde_json::from_str(&fixture("fuzzwork.json").unwrap()).unwrap();
    let types = url.split("types=").nth(1).unwrap_or("");
    let zero = serde_json::json!({"buy": {"max": "0"}, "sell": {"min": "0"}});
    let m: serde_json::Map<String, serde_json::Value> =
        types.split(',').filter(|t| !t.is_empty()).map(|t| (t.to_string(), all.get(t).cloned().unwrap_or(zero.clone()))).collect();
    HttpResponse { status: 200, body: serde_json::Value::Object(m).to_string(), ..Default::default() }
}

/// `/universe/names/`: имена из type_N.json; хоть один неизвестный ID — 404 на весь запрос.
fn names(body: &str) -> HttpResponse {
    let ids: Vec<i64> = serde_json::from_str(body).unwrap();
    let mut out = vec![];
    for id in ids {
        let Some(t) = fixture(&format!("type_{id}.json")) else { return not_found() };
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        out.push(serde_json::json!({"id": id, "name": v["name"], "category": "inventory_type"}));
    }
    HttpResponse { status: 200, body: serde_json::to_string(&out).unwrap(), ..Default::default() }
}

impl Http for Fixtures {
    fn post_json(&self, url: &str, body: &str, _: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(format!("POST {url}"));
        assert!(url.starts_with("https://esi.evetech.net/latest/universe/names/"), "{url}");
        Ok(names(body))
    }

    fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(url.to_string());
        if url.starts_with("https://market.fuzzwork.co.uk/aggregates/") {
            return Ok(fuzzwork(url));
        }
        let phase = *self.phase.lock().unwrap();
        let path = url.trim_start_matches("https://esi.evetech.net/latest");
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let q: HashMap<&str, &str> = query.split('&').filter_map(|kv| kv.split_once('=')).collect();
        let private = path.starts_with("/characters/");
        if private && bearer != Some("ACCESS") {
            return Ok(HttpResponse { status: 401, body: r#"{"error":"token is invalid"}"#.into(), ..Default::default() });
        }
        let seg: Vec<&str> = path.trim_matches('/').split('/').collect();
        let name = match seg.as_slice() {
            ["characters", _, "assets"] => format!("assets_{}{phase}.json", self.prefix),
            ["characters", _, "wallet", "transactions"] => format!("wallet_{}{phase}.json", self.prefix),
            ["characters", _, "killmails", "recent"] => "killmails_recent.json".into(),
            ["characters", _, "ship"] => if self.prefix == "f" { "ship_f.json".into() } else { "ship.json".into() },
            ["dogma", "dynamic", "items", t, i] => format!("dynamic_{t}_{i}.json"),
            ["characters", _, "fittings"] => "fittings.json".into(),
            ["killmails", id, _hash] => format!("killmail_{id}.json"),
            ["universe", "types", id] => format!("type_{id}.json"),
            ["universe", "groups", id] => format!("group_{id}.json"),
            ["markets", "prices"] => "market_prices.json".into(),
            ["markets", "10000002", "orders"] => format!("orders_{}.json", q.get("type_id").copied().unwrap_or("")),
            _ => String::new(),
        };
        let Some(body) = fixture(&name) else { return Ok(not_found()) };
        let mut headers = HashMap::new();
        let hour = 9 + phase;
        headers.insert("last-modified".into(), format!("Sat, 05 Dec 2026 {hour:02}:00:00 GMT"));
        headers.insert("expires".into(), format!("Sat, 05 Dec 2026 {:02}:00:00 GMT", hour + 1));
        headers.insert("x-pages".into(), "1".into());
        Ok(HttpResponse { status: 200, body, headers })
    }
}

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn run(id: &str, start: &str, end: &str) -> RunSummary {
    serde_json::from_value(serde_json::json!({
        "id": id, "char_id": CHAR, "char_name": "Test Pilot", "started_at": start, "ended_at": end,
        "duration_s": (t(end) - t(start)).num_seconds(), "status": "completed", "weather": "Electrical",
        "weather_level": 2, "log_weather": "Electrical", "log_weather_level": 2, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
    }))
    .unwrap()
}

#[test]
fn two_snapshots_make_profit_events() {
    let http = Fixtures::new("", 1);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    store.upsert_run(&run("r1", "2026-12-05T09:30:00", "2026-12-05T09:42:00"), false).unwrap();
    store.upsert_run(&run("r2", "2026-12-05T10:42:00", "2026-12-05T10:52:00"), false).unwrap();
    let scopes: Vec<String> = SCOPES.iter().map(|s| s.to_string()).collect();

    // первый снимок — только база
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t("2026-12-05T10:05:00")).unwrap();
    assert!(r.baseline);
    assert_eq!(r.next_due, t("2026-12-05T11:00:00"));
    assert_eq!(r.lost_runs, 1, "killmail 10:50 попадает в забег r2");
    assert!(store.profit_report(None, ProfitQuery::cash(None)).has_data);
    assert_eq!(store.profit_report(None, ProfitQuery::cash(None)).isk_in, 0.0);

    // второй снимок через час
    *http.phase.lock().unwrap() = 2;
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t("2026-12-05T11:05:00")).unwrap();
    assert!(!r.baseline);
    assert_eq!(r.lost_runs, 0, "killmail уже учтён");

    let rep = store.profit_report(None, ProfitQuery::cash(None));
    let item = |kind: &str, name: &str| rep.items.iter().find(|i| i.kind == kind && i.name == name).cloned();
    // TSD: 5 продано по 120 000 (выпало и продано между снимками) + 20 в трюме по лучшему buy Jita 4-4 (100 000)
    let tsd = item("loot", "Triglavian Survey Database").unwrap();
    assert_eq!(tsd.qty, 25);
    assert_eq!(tsd.isk, Some(5.0 * 120_000.0 + 20.0 * 100_000.0));
    // мутаплазмиды: в Jita 4-4 покупателей нет → средняя цена ESI
    let muta = item("loot", "Decayed Stasis Webifier Mutaplasmid").unwrap();
    assert_eq!(muta.isk, Some(2.0 * 2_500_000.0));
    // филаменты: было 10, куплено 2, стало 9 → сожжено 3 по цене покупки
    let burn = item("burn", "Calm Electrical Filament").unwrap();
    assert_eq!((burn.qty, burn.isk), (3, Some(4_500_000.0)));
    // мутированный модуль — без цены; тританиум (не абисс) — игнор
    assert_eq!(rep.mutated, 1);
    assert!(item("loot", "Tritanium").is_none());
    assert_eq!(rep.isk_in, 7_600_000.0);
    assert_eq!(rep.isk_out, 4_500_000.0);
    assert_eq!(rep.isk_net, 3_100_000.0);
    assert_eq!(rep.run_time_s, 12 * 60 + 10 * 60);
    // ISK/ч — по забегам с известным лутом: r1 (09:30) до точки отсчёта 10:00, его время не разбавляет итог
    assert_eq!(rep.isk_per_hour, Some(3_100_000.0 * 3600.0 / 600.0));
    assert_eq!(rep.unpriced, 0);

    // забег r2 помечен потерянным, и повторный разбор логов это не затирает
    store.upsert_run(&run("r2", "2026-12-05T10:42:00", "2026-12-05T10:52:00"), false).unwrap();
    let runs = store.all_runs(Some(CHAR));
    assert_eq!(runs.iter().find(|r| r.id == "r2").unwrap().status, "lost");
    assert_eq!(runs.iter().find(|r| r.id == "r1").unwrap().status, "completed");

    // за окно 10:00–11:00 сожжены только Calm Electrical → забег r2 (10:42) — T1 по ESI; r1 (09:30) вне окна
    let r2 = runs.iter().find(|r| r.id == "r2").unwrap();
    assert_eq!((r2.tier, r2.tier_source.as_deref(), r2.filament.as_deref()), (Some(1), Some("esi"), Some("Calm Electrical")));
    assert_eq!(runs.iter().find(|r| r.id == "r1").unwrap().tier, None);
    // повторный разбор логов ESI-тир не затирает; ручной — главнее
    store.set_run_tier("r2", Some(4), Some("Dark")).unwrap();
    store.upsert_run(&run("r2", "2026-12-05T10:42:00", "2026-12-05T10:52:00"), false).unwrap();
    let r2 = store.run_by_id("r2").unwrap();
    assert_eq!((r2.tier, r2.tier_source.as_deref(), r2.weather.as_deref()), (Some(4), Some("manual"), Some("Dark")));
    store.set_run_tier("r2", None, None).unwrap();
    let r2 = store.run_by_id("r2").unwrap();
    assert_eq!(r2.tier_source.as_deref(), Some("esi"), "сброс ручного — снова ESI");
    let st = store.stats_tier(None, None, Some(1));
    assert_eq!(st.total_runs, 1);
    assert!(store.stats(None, None).by_tier.iter().any(|t| t.tier == Some(1) && t.runs == 1));

    // сделка 11:30 позже снимка — дождётся следующего
    assert_eq!(store.unconsumed_tx(CHAR, "2026-12-05T12:00:00").len(), 1);

    // повтор с тем же кэшем ESI ничего не добавляет, справочник и цены берутся из кэша
    http.log.lock().unwrap().clear();
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes, t("2026-12-05T11:10:00")).unwrap();
    assert_eq!(store.profit_report(None, ProfitQuery::cash(None)).isk_in, 7_600_000.0);
    assert!(http.log.lock().unwrap().iter().all(|u| !u.contains("/universe/") && !u.contains("/markets/") && !u.contains("fuzzwork")));
    assert!(http.log.lock().unwrap().iter().all(|u| !u.contains("/killmails/777/")), "известный killmail повторно не запрашивается");

    // статистика: ISK по дням и сегодняшняя сводка
    let stats = store.stats(None, None);
    let total: f64 = stats.by_day.iter().filter_map(|d| d.isk).sum();
    assert_eq!(total, 3_100_000.0);
    let today = store.day_stats(&abyss_core::store::local_day("2026-12-05T11:00:00"));
    assert_eq!(today.isk_net, Some(3_100_000.0));
    assert_eq!(today.isk_out, Some(4_500_000.0));
    assert!(today.isk_per_hour.is_some());

    // лут окна 10:00–11:00 → единственному забегу r2 (кончился 10:52): точно.
    // За забег сгорает ровно один филамент: из 3 убывших Calm Electrical забегу — 1, остальные 2 не привязаны.
    let mut runs = store.all_runs(Some(CHAR));
    store.attach_loot(&mut runs);
    let l = runs.iter().find(|r| r.id == "r2").unwrap().loot.clone().unwrap();
    assert_eq!(l.attribution, "exact");
    assert_eq!((l.isk_loot, l.isk_burned, l.isk_net, l.mutated), (7_600_000.0, 1_500_000.0, 6_100_000.0, 1));
    assert_eq!((l.burned[0].name.as_str(), l.burned[0].qty), ("Calm Electrical", 1.0));
    assert!(runs.iter().find(|r| r.id == "r1").unwrap().loot.is_none(), "r1 до точки отсчёта");
    let det = today.detail.unwrap();
    assert_eq!((det.loot, det.burned, det.attributed, det.unattributed), (7_600_000.0, 4_500_000.0, 6_100_000.0, -3_000_000.0));
    assert_eq!(det.attributed_runs, 1);
    // забег после последнего снимка — ждём синхронизацию
    store.upsert_run(&run("r3", "2026-12-05T11:30:00", "2026-12-05T11:45:00"), false).unwrap();
    let mut runs = store.all_runs(Some(CHAR));
    store.attach_loot(&mut runs);
    assert_eq!(runs.iter().find(|r| r.id == "r3").unwrap().loot.as_ref().unwrap().attribution, "pending");
}

#[test]
fn bad_token_is_auth_error() {
    let http = Fixtures::new("", 1);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    let scopes: Vec<String> = SCOPES.iter().map(|s| s.to_string()).collect();
    let e = sync_character(&esi, &store, &prices, CHAR, "WRONG", &scopes, t("2026-12-05T10:05:00")).unwrap_err();
    assert!(matches!(e, abyss_core::esi::EsiError::Auth(ref m) if m == "token is invalid"), "{e:?}");
    // без права на ассеты — тоже ошибка доступа, без запросов
    let e = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &[], t("2026-12-05T10:05:00")).unwrap_err();
    assert!(matches!(e, abyss_core::esi::EsiError::Auth(_)));
}

#[test]
fn rate_limit_and_server_errors() {
    struct Limited(u16);
    impl Http for Limited {
        fn get(&self, _: &str, _: Option<&str>) -> Result<HttpResponse, String> {
            let mut h = HashMap::new();
            h.insert("x-esi-error-limit-reset".into(), "37".into());
            h.insert("retry-after".into(), "12".into());
            Ok(HttpResponse { status: self.0, body: "{}".into(), headers: h })
        }
    }
    use abyss_core::esi::EsiError;
    assert_eq!(Esi::new(&Limited(420)).market_prices().unwrap_err(), EsiError::RateLimited(37));
    assert_eq!(Esi::new(&Limited(429)).market_prices().unwrap_err(), EsiError::RateLimited(12));
    assert_eq!(Esi::new(&Limited(503)).market_prices().unwrap_err(), EsiError::Server(503));
    assert_eq!(EsiError::Server(503).retry_after_s(), 120);
}

#[test]
fn ship_and_fittings() {
    let http = Fixtures::new("", 1);
    let esi = Esi::new(&http);
    let store = Store::memory().unwrap();
    assert_eq!(current_ship(&esi, &store, CHAR, "ACCESS").unwrap(), (587, "Rifter".to_string()));
    let fits = fittings(&esi, &store, CHAR, "ACCESS").unwrap();
    assert_eq!(fits.len(), 1);
    assert_eq!(fits[0].ship_name, "Rifter");
    assert_eq!(fits[0].items[0].name, "Abyssal Stasis Webifier");
    assert_eq!(fits[0].items[1].flag, "Cargo");

    // корабль сохраняется в завершённый забег и переживает повторный разбор логов
    store.upsert_run(&run("r9", "2026-12-05T09:30:00", "2026-12-05T09:42:00"), false).unwrap();
    assert!(store.set_run_ship("r9", (587, "Rifter".into())).unwrap());
    store.upsert_run(&run("r9", "2026-12-05T09:30:00", "2026-12-05T09:42:00"), false).unwrap();
    let r = store.all_runs(None).pop().unwrap();
    assert_eq!(r.ship_name.as_deref(), Some("Rifter"));
    assert_eq!(store.stats(None, None).by_ship[0].ship, "Rifter");
}

fn scopes() -> Vec<String> {
    SCOPES.iter().map(|s| s.to_string()).collect()
}

#[test]
fn first_connect_imports_sales_history_and_stock() {
    let http = Fixtures::new("h", 1);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    // оценка «до подключения» — по настройке (по умолчанию выключена)
    store.set_opts(abyss_core::ReportOpts { include_estimate: true, ..Default::default() });
    // забег в день старой продажи — Stats.by_day.isk включает историю
    store.upsert_run(&run("old", "2026-11-10T09:00:00", "2026-11-10T09:15:00"), false).unwrap();

    // точка отсчёта 10:00
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T10:05:00")).unwrap();
    assert!(r.baseline);
    // TSD: 30 продано 10.11 (3,3 млн) + из 15 проданных 26.11 десять — перепродажа купленных → 5 × 105 000;
    // филаменты: куплено 6, на складе 4 → сожжено 2 × 1,4 млн; мутированный модуль и тританиум — игнор;
    // сделка 10:30 — после точки отсчёта, не история
    assert_eq!(r.history, 3);
    let h = store.history_info(CHAR).unwrap();
    assert_eq!((h.deals, h.events, h.days), (6, 3, 25));
    assert_eq!(h.baseline_at, "2026-12-05T10:00:00");
    assert_eq!(h.from.as_deref(), Some("2026-11-10T12:00:00"));
    assert_eq!(h.stock_isk, 20.0 * 100_000.0 + 2_500_000.0);

    let rep = store.profit_report(None, ProfitQuery::cash(None));
    assert_eq!(rep.history.isk_in, 3_300_000.0 + 525_000.0);
    assert_eq!(rep.history.isk_out, 2_800_000.0);
    assert_eq!(rep.exact.isk_in + rep.exact.isk_out, 0.0);
    assert_eq!(rep.isk_in, rep.history.isk_in);
    assert!(rep.items.iter().all(|i| i.source == "history"));
    let d = rep.days.iter().find(|d| d.date == "2026-11-10").unwrap();
    assert_eq!((d.source.as_str(), d.history_share, d.isk_in), ("history", 1.0, 3_300_000.0));
    // статистика — «Заработано»: продажи + склад − филаменты, на единственный день с забегом в периоде истории
    let st = store.stats(None, None);
    assert_eq!(st.by_day.iter().find(|d| d.date == "2026-11-10").unwrap().isk, Some(3_825_000.0 + 4_500_000.0 - 2_800_000.0));
    // склад — не доход
    let stock = rep.stock.clone().unwrap();
    assert_eq!(stock.isk, 4_500_000.0);
    assert_eq!(stock.at, "2026-12-05T10:00:00");
    assert_eq!(stock.mutated, 1);
    assert_eq!(stock.items[0].name, "Decayed Stasis Webifier Mutaplasmid");
    assert_eq!(stock.filaments.len(), 1);
    let f = &stock.filaments[0];
    assert_eq!((f.label.as_str(), f.tier, f.weather.as_deref(), f.qty), ("Calm Electrical", Some(1), Some("Electrical"), 4));
    assert_eq!(rep.stock_baseline, Some(4_500_000.0));
    assert_eq!(rep.baseline_at.as_deref(), Some("2026-12-05T10:00:00"));

    // следующий снимок 11:00: точный учёт. TSD 20→18 при продаже 2 (10:30) — не доход;
    // филаменты 4→3 — сожжён 1 по цене последней покупки
    *http.phase.lock().unwrap() = 2;
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T11:05:00")).unwrap();
    assert_eq!((r.baseline, r.history), (false, 0));
    let rep = store.profit_report(None, ProfitQuery::cash(None));
    assert_eq!(rep.exact, abyss_core::IskTotals::new(0.0, 1_400_000.0));
    assert_eq!(rep.history.isk_in, 3_825_000.0);
    assert_eq!(rep.isk_out, 2_800_000.0 + 1_400_000.0);
    assert_eq!(rep.days.iter().find(|d| d.date == "2026-12-05").unwrap().source, "exact");
    let burn: Vec<_> = rep.items.iter().filter(|i| i.kind == "burn").collect();
    assert_eq!(burn.len(), 1, "одна строка на предмет: {burn:?}");
    let parts: Vec<_> = burn[0].parts.iter().map(|p| (p.source.as_str(), p.qty)).collect();
    assert_eq!((burn[0].source.as_str(), burn[0].qty), ("mixed", 3));
    assert!(parts.contains(&("history", 2)) && parts.contains(&("exact", 1)), "{parts:?}");
    let stock = rep.stock.unwrap();
    assert_eq!((stock.isk, stock.at.as_str(), stock.filaments[0].qty), (4_300_000.0, "2026-12-05T11:00:00", 3));
    assert_eq!(rep.stock_baseline, Some(4_500_000.0), "оценка на момент подключения не меняется");

    // переподключение с новой точкой отсчёта (снимок забыт): история не задваивается
    // и не заходит за первую точку отсчёта (сделка 10:30 уже учтена точным механизмом)
    store.reset_snapshot(CHAR).unwrap();
    *http.phase.lock().unwrap() = 3;
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T12:05:00")).unwrap();
    assert!(r.baseline);
    assert_eq!(r.history, 0);
    let h2 = store.history_info(CHAR).unwrap();
    assert_eq!((h2.baseline_at.as_str(), h2.events, h2.deals, h2.stock_isk), ("2026-12-05T10:00:00", 3, 6, 4_500_000.0));
    let rep2 = store.profit_report(None, ProfitQuery::cash(None));
    assert_eq!((rep2.isk_in, rep2.isk_out), (rep.isk_in, rep.isk_out));
    assert_eq!(rep2.stock.unwrap().at, "2026-12-05T12:00:00");
}

/// Сценарий пользователя: купил филаменты в день A (28.11), бегал в дни B (30.11, 30 мин) и C (02.12, 20 мин),
/// в день C продал часть лута, остаток — на складе в момент подключения (05.12 10:00).
#[test]
fn earned_spreads_history_estimate_by_time_in_abyss() {
    let http = Fixtures::new("u", 1);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    // оценка «до подключения» — по настройке (по умолчанию выключена)
    store.set_opts(abyss_core::ReportOpts { include_estimate: true, ..Default::default() });
    store.upsert_run(&run("b1", "2026-11-30T12:00:00", "2026-11-30T12:20:00"), false).unwrap();
    store.upsert_run(&run("b2", "2026-11-30T13:00:00", "2026-11-30T13:10:00"), false).unwrap();
    store.upsert_run(&run("c1", "2026-12-02T12:00:00", "2026-12-02T12:20:00"), false).unwrap();
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T10:05:00")).unwrap();

    let m = 1_000_000.0;
    let sold = 300.0 * 110_000.0; // 33 млн, день C
    let stock = 200.0 * 100_000.0; // 20 млн на складе в момент подключения
    let burned = 6.0 * 2.0 * m; // куплено 10, осталось 4 → сожжено 6 по 2 млн
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;

    // «Деньги» — как раньше: по датам сделок
    let cash = store.profit_report(None, ProfitQuery::cash(None));
    let day = |r: &abyss_core::ProfitReport, d: &str| r.days.iter().find(|x| x.date == d).cloned();
    assert_eq!(cash.mode, abyss_core::ProfitMode::Cash);
    assert_eq!(day(&cash, "2026-11-28").unwrap().isk_net, -burned);
    assert_eq!(day(&cash, "2026-11-30").unwrap().isk_net, 0.0);
    assert_eq!(day(&cash, "2026-12-02").unwrap().isk_net, sold);
    assert_eq!(day(&cash, "2026-12-02").unwrap().source, "history");
    assert_eq!(cash.isk_net, sold - burned);
    assert_eq!(cash.breakdown.stock, 0.0);

    // «Заработано»: продажи + склад − сожжённые, по времени в абиссе: B — 30 мин, C — 20 мин
    let rep = store.profit_report(None, ProfitQuery::earned(None));
    let total = sold + stock - burned;
    assert!(near(rep.isk_net, total), "{}", rep.isk_net);
    assert!(near(rep.history.isk_net, total) && rep.exact.isk_net == 0.0);
    let b = day(&rep, "2026-11-30").unwrap();
    let c = day(&rep, "2026-12-02").unwrap();
    assert!(near(b.isk_net, total * 0.6) && near(c.isk_net, total * 0.4), "{} {}", b.isk_net, c.isk_net);
    assert_eq!((b.source.as_str(), c.source.as_str()), ("estimate", "estimate"));
    assert!(near(b.breakdown.stock, stock * 0.6) && near(b.breakdown.burned, burned * 0.6) && near(b.breakdown.sold, sold * 0.6));
    assert!(day(&rep, "2026-11-28").is_none_or(|d| d.isk_net == 0.0), "покупка филаментов — не расход дня A");
    assert!(near(rep.breakdown.sold, sold) && near(rep.breakdown.stock, stock) && near(rep.breakdown.burned, burned));
    // ISK/ч — только по точному учёту: дни-оценки «до подключения» не входят (иначе склад, накопленный
    // за месяцы, делится на минуты забегов — «лярды в час»)
    assert_eq!(rep.isk_per_hour, None);
    assert!(store.stats(None, None).by_tier.iter().all(|t| t.isk_per_hour.is_none()));
    // предмет — одна строка: продажи + склад
    let tsd = rep.items.iter().find(|i| i.name == "Triglavian Survey Database").unwrap();
    assert_eq!((tsd.qty, tsd.source.as_str()), (500, "mixed"));
    assert!(near(tsd.isk.unwrap(), sold + stock));
    // филаменты: куплено 10 / сожжено 6 / осталось 4, впрок 4 на 8 млн
    let f = &rep.filaments[0];
    assert_eq!((f.label.as_str(), f.bought_qty, f.burned_qty, f.left_qty, f.spare_qty), ("Calm Electrical", 10, 6, 4, 4));
    assert_eq!((f.bought_isk, f.burned_isk, f.spare_isk), (20.0 * m, burned, 8.0 * m));
    // статистика по дням — тоже «Заработано»
    let st = store.stats(None, None);
    assert!(near(st.by_day.iter().find(|d| d.date == "2026-11-30").unwrap().isk.unwrap(), total * 0.6));

    // тир: только T5 (b1, 20 из 30 мин дня B) — доля по времени
    store.set_run_tier("b1", Some(5), Some("Electrical")).unwrap();
    let t5 = store.profit_report(None, ProfitQuery { tier: Some(5), ..ProfitQuery::earned(None) });
    assert_eq!(t5.days.len(), 1);
    assert!(near(t5.isk_net, total * 0.6 * 2.0 / 3.0), "{}", t5.isk_net);
    assert_eq!((t5.run_time_s, t5.days[0].runs), (1200, 1));

    // после подключения — точный учёт: +30 TSD по Jita, сожжён 1 филамент
    *http.phase.lock().unwrap() = 2;
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T11:05:00")).unwrap();
    let rep = store.profit_report(None, ProfitQuery::earned(None));
    let d5 = day(&rep, "2026-12-05").unwrap();
    assert_eq!((d5.source.as_str(), d5.isk_net), ("exact", 3.0 * m - 2.0 * m));
    assert!(near(rep.isk_net, total + 1.0 * m));
    let tsd = rep.items.iter().find(|i| i.name == "Triglavian Survey Database").unwrap();
    assert_eq!(tsd.qty, 530);
    let f = &rep.filaments[0];
    assert_eq!((f.burned_qty, f.left_qty, f.spare_qty), (7, 3, 3));
    let cash2 = store.profit_report(None, ProfitQuery::cash(None));
    assert_eq!(cash2.isk_net, sold - burned + 1.0 * m);

    // оценка выключена (по умолчанию): только точный учёт — история продаж и склад не входят никуда
    store.set_opts(abyss_core::ReportOpts::default());
    let ex = store.profit_report(None, ProfitQuery::earned(None));
    assert_eq!((ex.isk_net, ex.history.isk_net), (1.0 * m, 0.0));
    assert!(ex.days.iter().all(|d| d.source == "exact"), "{:?}", ex.days.iter().map(|d| &d.source).collect::<Vec<_>>());
    assert_eq!(store.profit_report(None, ProfitQuery::cash(None)).isk_net, 1.0 * m);
    let st = store.stats(None, None);
    assert!(st.by_day.iter().find(|d| d.date == "2026-11-30").unwrap().isk.is_none(), "дни до подключения — без оценки");
    assert!(st.by_tier.iter().all(|t| t.isk_per_hour.is_none()), "ISK/ч только по дням с точным учётом (забегов 05.12 нет)");
    // «начало учёта» 05.12 (даже с оценкой): дни раньше не входят ни в профит, ни в статистику
    store.set_opts(abyss_core::ReportOpts { include_estimate: true, stats_from: Some("2026-12-05".into()) });
    let from = store.profit_report(None, ProfitQuery::earned(None));
    assert!(from.days.iter().all(|d| d.date.as_str() >= "2026-12-05"));
    assert!(near(from.isk_net, 1.0 * m), "{}", from.isk_net);
    assert_eq!(store.stats(None, None).total_runs, 0);
    store.set_opts(abyss_core::ReportOpts { include_estimate: true, ..Default::default() });

    // подключение до версии со stock_items: склад при подключении восстановлен (230 − 30 выпавших)
    let mut h = store.history_info(CHAR).unwrap();
    assert_eq!(h.stock_items.len(), 1);
    h.stock_items.clear();
    store.save_history_info(CHAR, &h).unwrap();
    let rep = store.profit_report(None, ProfitQuery::earned(None));
    let tsd = rep.items.iter().find(|i| i.name == "Triglavian Survey Database").unwrap();
    let st = tsd.parts.iter().find(|p| p.source == "stock").unwrap();
    assert_eq!(st.qty, 200);
    assert!(near(st.isk.unwrap(), stock));
}

#[test]
fn wallet_history_is_paged_by_from_id() {
    /// Кошелёк: первая страница — 2500 сделок, по from_id — ещё 100, дальше пусто.
    struct Paged(Fixtures);
    impl Http for Paged {
        fn post_json(&self, url: &str, body: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
            self.0.post_json(url, body, bearer)
        }
        fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
            if !url.contains("/wallet/transactions/") {
                return self.0.get(url, bearer);
            }
            self.0.log.lock().unwrap().push(url.to_string());
            let from: Option<u64> = url.split("from_id=").nth(1).and_then(|x| x.split('&').next()).and_then(|x| x.parse().ok());
            let ids: Vec<u64> = match from {
                None => (10_000..12_500).collect(),
                Some(f) if f < 10_000 && f >= 5_099 => (5_000..5_100).collect(),
                Some(_) => vec![],
            };
            let txs: Vec<serde_json::Value> = ids
                .iter()
                .map(|id| serde_json::json!({"transaction_id": id, "date": "2026-12-01T12:00:00Z", "type_id": 48121,
                    "quantity": 1, "unit_price": 100000.0, "is_buy": false}))
                .collect();
            Ok(HttpResponse { status: 200, body: serde_json::to_string(&txs).unwrap(), ..Default::default() })
        }
    }
    let http = Paged(Fixtures::new("", 1));
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    // оценка «до подключения» — по настройке (по умолчанию выключена)
    store.set_opts(abyss_core::ReportOpts { include_estimate: true, ..Default::default() });
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T10:05:00")).unwrap();
    assert_eq!(r.history, 2600);
    assert_eq!(store.history_info(CHAR).unwrap().deals, 2600);
    assert_eq!(store.profit_report(None, ProfitQuery::cash(None)).history.isk_in, 2600.0 * 100_000.0);
    let wallet_calls = http.0.log.lock().unwrap().iter().filter(|u| u.contains("/wallet/")).count();
    assert_eq!(wallet_calls, 2, "вторая страница неполная — дальше не листаем");
}

#[test]
fn many_new_types_cost_few_requests() {
    /// 50 новых типов в ассетах: имена одним POST, детали — только похожим на абисс-предметы.
    struct Many(Fixtures);
    const JUNK: std::ops::Range<i32> = 30_000..30_048;
    impl Http for Many {
        fn post_json(&self, url: &str, body: &str, _: Option<&str>) -> Result<HttpResponse, String> {
            self.0.log.lock().unwrap().push(format!("POST {url}"));
            let ids: Vec<i64> = serde_json::from_str(body).unwrap();
            let out: Vec<serde_json::Value> = ids
                .iter()
                .map(|id| {
                    let name = match *id {
                        48121 => "Triglavian Survey Database".to_string(),
                        47762 => "Calm Electrical Filament".to_string(),
                        x => format!("Junk Item {x}"),
                    };
                    serde_json::json!({"id": id, "name": name, "category": "inventory_type"})
                })
                .collect();
            Ok(HttpResponse { status: 200, body: serde_json::to_string(&out).unwrap(), ..Default::default() })
        }
        fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
            if url.contains("/assets/") {
                self.0.log.lock().unwrap().push(url.to_string());
                let mut a: Vec<serde_json::Value> = JUNK
                    .map(|t| serde_json::json!({"item_id": t as u64 + 9_000_000, "type_id": t, "quantity": 3, "is_singleton": false}))
                    .collect();
                a.push(serde_json::json!({"item_id": 1, "type_id": 48121, "quantity": 7, "is_singleton": false}));
                a.push(serde_json::json!({"item_id": 2, "type_id": 47762, "quantity": 2, "is_singleton": false}));
                let mut h = HashMap::new();
                h.insert("last-modified".into(), "Sat, 05 Dec 2026 10:00:00 GMT".into());
                return Ok(HttpResponse { status: 200, body: serde_json::to_string(&a).unwrap(), headers: h });
            }
            if url.contains("/killmails/recent/") {
                self.0.log.lock().unwrap().push(url.to_string());
                return Ok(HttpResponse { status: 200, body: "[]".into(), ..Default::default() });
            }
            self.0.get(url, bearer)
        }
    }
    let http = Many(Fixtures::new("", 1));
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);

    // 1) 50 новых (мусорных) типов, абисс-типы уже в справочнике: ≤ 6 запросов
    let store = Store::memory().unwrap();
    use abyss_core::profit::TypeRow;
    let row = |id, name: &str, gid, g: &str| TypeRow { type_id: id, name: name.into(), group_id: gid, group_name: g.into(), category_id: 17 };
    store.save_type(&row(48121, "Triglavian Survey Database", 1995, "Triglavian Data")).unwrap();
    store.save_type(&row(47762, "Calm Electrical Filament", 1979, "Abyssal Filaments")).unwrap();
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T10:05:00")).unwrap();
    let log = http.0.log.lock().unwrap().clone();
    // wallet, assets, names (одним POST), fuzzwork (одним запросом), killmails
    assert!(r.requests <= 6, "{} запросов: {log:#?}", r.requests);
    assert_eq!(r.requests, log.len());
    assert!(log.iter().all(|u| !u.contains("/universe/types/") && !u.contains("/markets/")), "{log:#?}");
    let stock = store.profit_report(None, ProfitQuery::cash(None)).stock.unwrap();
    assert_eq!(stock.isk, 7.0 * 100_000.0);
    assert_eq!(stock.filaments[0].qty, 2);

    // 2) пустой справочник: детали — только двум типам, похожим на абисс-предметы
    http.0.log.lock().unwrap().clear();
    let store = Store::memory().unwrap();
    let r = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &scopes(), t("2026-12-05T10:05:00")).unwrap();
    let log = http.0.log.lock().unwrap().clone();
    assert_eq!(log.iter().filter(|u| u.contains("/universe/types/")).count(), 2, "{log:#?}");
    assert_eq!(log.iter().filter(|u| u.contains("/universe/names/")).count(), 1);
    assert!(r.requests <= 9, "+ 2 типа и 2 группы: {log:#?}");
    assert_eq!(store.profit_report(None, ProfitQuery::cash(None)).stock.unwrap().isk, 7.0 * 100_000.0);
}

// ---------------------------------------------------------------- фит забега по снимку ассетов

const SHIP: u64 = 2000000001;

fn fit_scopes() -> Vec<String> {
    use abyss_core::esi::{SCOPE_ASSETS, SCOPE_SHIP, SCOPE_WALLET};
    [SCOPE_ASSETS, SCOPE_WALLET, SCOPE_SHIP].iter().map(|s| s.to_string()).collect()
}

const EFT: &str = "[Rifter, Abyss {SHORT}]
Damage Control II
Gyrostabilizer II

Stasis Webifier II
1MN Afterburner II

200mm AutoCannon II, Republic Fleet EMP S
200mm AutoCannon II, Republic Fleet EMP S

Small Projectile Burst Aerator I


Warrior II x2


Nanite Repair Paste x50
Republic Fleet EMP S x500
";

/// Хэш состава фита из фикстуры: алгоритм (FNV-1a по каноничной строке) не должен меняться между версиями.
const FIT_HASH: &str = "0b3e3448ca3deb76";

#[test]
fn fit_from_assets_with_charges_drones_and_mutated() {
    use abyss_core::fit::{fit_from_snapshot, run_fit, short};
    use abyss_core::profit::current_ship_item;
    let http = Fixtures::new("f", 2);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    let now = t("2026-12-05T11:05:00");
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &fit_scopes(), now).unwrap();

    assert_eq!(current_ship_item(&esi, &store, CHAR, "ACCESS").unwrap(), (587, "Rifter".to_string(), Some(SHIP)));
    let rf = run_fit(&esi, &store, CHAR, SHIP, 587, now).unwrap();
    assert!(!rf.fit_stale);
    let hash = rf.fit_hash.expect("фит снят");
    let f = store.fit(&hash).unwrap();
    assert_eq!(f.ship_name, "Rifter");
    assert_eq!(f.ship_item_id, SHIP);
    assert_eq!(f.taken_at, "2026-12-05T11:00:00");
    assert_eq!(f.high.len(), 2);
    let c = f.high[0].charge.as_ref().expect("заряд в хае");
    assert_eq!((c.name.as_str(), c.qty), ("Republic Fleet EMP S", 40));
    assert_eq!(f.med[0].name, "Abyssal Stasis Webifier");
    let m = f.med[0].mutated.as_ref().expect("мутированный");
    assert_eq!((m.source_type_id, m.source_name.as_str()), (527, "Stasis Webifier II"));
    assert_eq!(m.mutator_name, "Decayed Stasis Webifier Mutaplasmid");
    let attrs: Vec<(&str, f64)> = m.attrs.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    assert_eq!(attrs, vec![("Скорость", -61.24), ("Оптимал", 14512.3), ("CPU", 26.4), ("Капа за цикл", 5.1)]);
    assert!(f.med[1].mutated.is_none() && f.med[1].charge.is_none());
    assert_eq!(f.low.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Damage Control II", "Gyrostabilizer II"]);
    assert_eq!(f.rig.len(), 1);
    assert!(f.subsystem.is_empty());
    assert_eq!(f.drones.iter().map(|d| (d.name.as_str(), d.qty)).collect::<Vec<_>>(), [("Warrior II", 2)]);
    // в трюме только заряды и паста, Tritanium — нет
    assert_eq!(f.cargo_summary.iter().map(|d| (d.name.as_str(), d.qty)).collect::<Vec<_>>(), [("Nanite Repair Paste", 50), ("Republic Fleet EMP S", 500)]);
    assert_eq!(f.eft, EFT.replace("{SHORT}", &short(&hash)));
    assert_eq!(hash, FIT_HASH);

    // мутированный модуль — из кэша по item_id, второй раз в ESI не ходим
    let dogma = || http.log.lock().unwrap().iter().filter(|u| u.contains("/dogma/dynamic/")).count();
    assert_eq!(dogma(), 1);
    let again = fit_from_snapshot(&esi, &store, CHAR, SHIP, 587).unwrap().unwrap();
    assert_eq!(again.fit_hash, hash);
    assert_eq!(dogma(), 1);
}

#[test]
fn fit_hash_ignores_order_charges_and_quantities() {
    use abyss_core::esi::Asset;
    use abyss_core::fit::build_fit;
    use abyss_core::profit::{AssetSnapshot, TypeRow};
    let assets: Vec<Asset> = serde_json::from_str(&fixture("assets_f2.json").unwrap()).unwrap();
    let types: HashMap<i32, TypeRow> = [
        (2889, "200mm AutoCannon II", 7), (21894, "Republic Fleet EMP S", 8), (47702, "Abyssal Stasis Webifier", 7),
        (438, "1MN Afterburner II", 7), (2048, "Damage Control II", 7), (519, "Gyrostabilizer II", 7),
        (31668, "Small Projectile Burst Aerator I", 7), (2486, "Warrior II", 18), (587, "Rifter", 6), (12345, "Barrage S", 8),
    ]
    .into_iter()
    .map(|(id, n, c)| (id, TypeRow { type_id: id, name: n.into(), group_id: 1, group_name: String::new(), category_id: c }))
    .collect();
    let empty = HashMap::new();
    let hash = |a: &[Asset]| {
        let (s, _) = AssetSnapshot::from_assets(a, "2026-12-05T11:00:00");
        build_fit(&s, SHIP, 587, &types, &empty).unwrap().fit_hash
    };
    let h0 = hash(&assets);
    // без данных о мутации хэш тот же (item_id мутированного — по названию типа)
    assert_eq!(h0, FIT_HASH);

    // другой порядок, другие заряды и количества — тот же фит
    let mut b = assets.clone();
    b.reverse();
    for a in b.iter_mut() {
        if a.type_id == 21894 {
            a.type_id = 12345;
            a.quantity = 7;
        }
        if a.type_id == 2486 {
            a.quantity = 5;
        }
    }
    assert_eq!(hash(&b), h0);
    // поменяли модули местами между слотами одной группы — тот же фит
    let mut c = assets.clone();
    for a in c.iter_mut() {
        a.location_flag = match a.location_flag.as_str() {
            "LoSlot0" => "LoSlot1".into(),
            "LoSlot1" => "LoSlot0".into(),
            f => f.into(),
        };
    }
    assert_eq!(hash(&c), h0);
    // другой модуль — другой фит
    let mut d = assets.clone();
    d.iter_mut().filter(|a| a.type_id == 519).for_each(|a| a.type_id = 2048);
    assert_ne!(hash(&d), h0);
    let fit = |a: &[Asset]| build_fit(&AssetSnapshot::from_assets(a, "2026-12-05T11:00:00").0, SHIP, 587, &types, &empty).unwrap();
    assert_eq!(abyss_core::fit::diff(&fit(&assets), &fit(&d), 4).as_deref(), Some("+Damage Control II −Gyrostabilizer II"));
    assert_eq!(abyss_core::fit::diff(&fit(&assets), &fit(&b), 4), None);
    // корабля нет в снимке — фита нет
    let (s, _) = AssetSnapshot::from_assets(&assets[..2], "2026-12-05T11:00:00");
    assert!(build_fit(&s, SHIP, 587, &types, &empty).is_none());
}

#[test]
fn stale_fit_is_backfilled_after_next_asset_sync() {
    use abyss_core::fit::run_fit;
    let http = Fixtures::new("f", 1);
    let esi = Esi::new(&http);
    let prices = JitaPrices::new(&esi);
    let store = Store::memory().unwrap();
    // первый снимок (10:00): корабль в ангаре, но содержимого в ассетах ещё нет
    sync_character(&esi, &store, &prices, CHAR, "ACCESS", &fit_scopes(), t("2026-12-05T10:05:00")).unwrap();
    let rf = run_fit(&esi, &store, CHAR, SHIP, 587, t("2026-12-05T10:20:00")).unwrap();
    assert!(rf.fit_stale && rf.fit_hash.is_none() && rf.ship_item_id == Some(SHIP));

    let mut r = run("rf", "2026-12-05T10:20:00", "2026-12-05T10:33:00");
    r.ship_type_id = Some(587);
    r.ship_name = Some("Rifter".into());
    store.upsert_run(&r, false).unwrap();
    assert!(store.set_run_fit("rf", &rf).unwrap());
    // старый забег (больше 2 часов назад) не трогаем
    let mut old = run("old", "2026-12-05T08:30:00", "2026-12-05T08:42:00");
    old.ship_item_id = Some(SHIP);
    old.fit_stale = true;
    store.upsert_run(&old, false).unwrap();

    *http.phase.lock().unwrap() = 2;
    let res = sync_character(&esi, &store, &prices, CHAR, "ACCESS", &fit_scopes(), t("2026-12-05T11:05:00")).unwrap();
    assert_eq!(res.fits, 1);
    let runs = store.all_runs(Some(CHAR));
    let got = runs.iter().find(|x| x.id == "rf").unwrap();
    assert!(!got.fit_stale);
    assert_eq!(got.fit_hash.as_deref(), Some(FIT_HASH));
    assert!(runs.iter().find(|x| x.id == "old").unwrap().fit_hash.is_none());

    // повторный разбор логов (без фита) фит не затирает
    store.upsert_run(&r, false).unwrap();
    assert_eq!(store.all_runs(Some(CHAR)).iter().find(|x| x.id == "rf").unwrap().fit_hash.as_deref(), Some(FIT_HASH));

    // статистика по фитам
    let st = store.stats(None, None);
    assert_eq!(st.by_fit.len(), 1);
    assert_eq!((st.by_fit[0].ship.as_str(), st.by_fit[0].runs, st.by_fit[0].fit_hash.as_str()), ("Rifter", 1, FIT_HASH));
}
