//! Тир забега: по Овермайнду, «сейчас жгу», наследование для живого забега, прогноз по тиру.

use abyss_core::parse::{Combat, Event, EventKind};
use abyss_core::store::Store;
use abyss_core::tracker::Tracker;
use abyss_core::CurrentFilament;
use chrono::NaiveDateTime;

const C: u64 = 7;

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("2026-12-05T{s}"), "%Y-%m-%dT%H:%M:%S").unwrap()
}
fn ev(at: &str, kind: EventKind) -> Event {
    Event { t: t(at), char_id: C, kind }
}
fn enter(at: &str) -> Event {
    ev(at, EventKind::System(None))
}
fn leave(at: &str) -> Event {
    ev(at, EventKind::System(Some("Jita".into())))
}
fn hit(at: &str, who: &str) -> Event {
    ev(at, EventKind::Combat(Combat::Out { target: who.into(), dmg: 100, weapon: "Light Entropic Disintegrator II".into() }))
}

#[test]
fn overmind_manual_and_recent() {
    let store = Store::memory().unwrap();
    let mut tr = Tracker::default();
    // забег 1: Benthic Overmind → T5 (overmind)
    let done = tr.feed(vec![enter("10:00:00"), hit("10:01:00", "Strikeneedle Tessella"), hit("10:02:00", "Benthic Abyssal Overmind"), leave("10:12:00")]);
    let r = &done[0].run;
    assert_eq!((r.tier, r.tier_source.as_deref(), r.filament.as_deref()), (Some(5), Some("overmind"), None));
    store.upsert_run(r, false).unwrap();
    tr.load_history(&store.all_runs(None));

    // живой забег 2 без Овермайнда — «вероятно» T5 по прошлому забегу
    tr.feed(vec![enter("10:20:00"), hit("10:21:00", "Lucid Warden")]);
    let live = tr.snapshot(t("10:22:00")).chars[0].run.clone().unwrap();
    assert_eq!((live.tier, live.tier_source.as_deref()), (Some(5), Some("recent")));

    // «сейчас жгу T4 Dark», закреплено за идущим забегом
    tr.set_current_filament(Some(&CurrentFilament { tier: 4, weather: "Dark".into(), since: Some("2026-12-05T10:22:30".into()) }));
    tr.pin_filament(None, Some((4, "Dark".into())));
    let live = tr.snapshot(t("10:23:00")).chars[0].run.clone().unwrap();
    assert_eq!((live.tier, live.tier_source.as_deref(), live.filament.as_deref(), live.weather.as_deref()), (Some(4), Some("manual"), Some("Raging Dark"), Some("Dark")));
    assert!(live.filament_choices.iter().any(|c| c.tier == 4 && c.current));
    let done = tr.feed(vec![leave("10:30:00")]);
    assert_eq!(done[0].run.tier_source.as_deref(), Some("manual"));

    // следующий забег начат после выбора T4 Dark, но в комнате Овермайнд T2: журнал достовернее ручного выбора
    // (0.6.1) — тир по Овермайнду, филамент из выбора не берётся
    tr.feed(vec![enter("10:40:00"), hit("10:41:00", "Twilit Abyssal Overmind")]);
    let live = tr.snapshot(t("10:42:00")).chars[0].run.clone().unwrap();
    assert_eq!((live.tier, live.tier_source.as_deref(), live.filament.as_deref()), (Some(2), Some("overmind"), None));
    let done = tr.feed(vec![leave("10:50:00")]);
    assert_eq!((done[0].run.tier, done[0].run.tier_source.as_deref(), done[0].run.filament.as_deref()), (Some(2), Some("overmind"), None));
    // выбор совпал с Овермайндом (T2 Dark): источник — журнал, погода и филамент — из выбора
    tr.set_current_filament(Some(&CurrentFilament { tier: 2, weather: "Dark".into(), since: Some("2026-12-05T10:51:00".into()) }));
    let done = tr.feed(vec![enter("10:52:00"), hit("10:53:00", "Twilit Abyssal Overmind"), leave("10:58:00")]);
    let r = &done[0].run;
    assert_eq!((r.tier, r.tier_source.as_deref(), r.filament.as_deref(), r.weather.as_deref()), (Some(2), Some("overmind"), Some("Agitated Dark"), Some("Dark")));

    // сброс: следующий — снова по Овермайнду
    tr.set_current_filament(None);
    let done = tr.feed(vec![enter("11:00:00"), hit("11:01:00", "Twilit Abyssal Overmind"), leave("11:10:00")]);
    assert_eq!((done[0].run.tier, done[0].run.tier_source.as_deref()), (Some(2), Some("overmind")));
}

#[test]
fn replay_does_not_apply_current_filament_to_old_runs() {
    let mut tr = Tracker::default();
    tr.set_current_filament(Some(&CurrentFilament { tier: 5, weather: "Electrical".into(), since: Some("2026-12-05T12:00:00".into()) }));
    let done = tr.feed(vec![enter("10:00:00"), hit("10:01:00", "Lucid Warden"), leave("10:10:00")]);
    assert_eq!(done[0].run.tier, None);
}

#[test]
fn forecast_uses_tier_averages() {
    use abyss_core::RunSummary;
    let mk = |id: &str, tier: Option<u8>, d: i64| -> RunSummary {
        let rooms: Vec<serde_json::Value> = [1, 2, 3].iter().map(|i| serde_json::json!({"idx": i, "started_at": "2026-12-01T10:00:00", "duration_s": d, "spawn": "Lucid", "enemies": [], "dmg_out": 0, "dmg_in": 0})).collect();
        serde_json::from_value(serde_json::json!({
            "id": id, "char_id": 99, "char_name": "x", "started_at": "2026-12-01T10:00:00", "ended_at": "2026-12-01T10:30:00",
            "duration_s": d * 3, "status": "completed", "weather": null, "weather_level": null,
            "rooms": rooms,
            "dmg_out": 0, "dmg_in": 0, "loot_isk": null, "tier": tier, "tier_source": tier.map(|_| "overmind")
        }))
        .unwrap()
    };
    // T5: комнаты по 300 с (3 забега), остальные — 100 с
    let mut hist = vec![mk("a", Some(5), 300), mk("b", Some(5), 300), mk("c", Some(5), 300)];
    for i in 0..6 {
        hist.push(mk(&format!("n{i}"), None, 100));
    }
    let mut tr = Tracker::default();
    tr.load_history(&hist);
    tr.feed(vec![enter("10:00:00"), hit("10:00:30", "Benthic Abyssal Overmind"), hit("10:00:40", "Lucid Warden")]);
    let live = tr.snapshot(t("10:01:00")).chars[0].run.clone().unwrap();
    assert_eq!(live.tier, Some(5));
    assert_eq!(live.spawn.as_deref(), Some("Overmind"));
    // спавна Overmind в истории нет → среднее комнаты 1 тира T5 (300) + 2×300
    assert!((live.exit_in_s.unwrap() - (240.0 + 600.0)).abs() < 1.0, "{:?}", live.exit_in_s);
    // без тира — общие средние (по 9 забегам: (900+600)/9 ≈ 166.7)
    let mut tr = Tracker::default();
    tr.load_history(&hist);
    tr.feed(vec![enter("10:00:00"), hit("10:00:40", "Lucid Warden")]);
    let live = tr.snapshot(t("10:01:00")).chars[0].run.clone().unwrap();
    assert_eq!(live.tier, None);
    assert_eq!(live.spawn_avg_s.map(|x| x.round()), Some(167.0));
}
