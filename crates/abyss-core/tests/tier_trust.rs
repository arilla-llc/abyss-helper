//! Достоверность тира и погоды: программа определяет их сама по сожжённому филаменту (копии трюма → ESI) или по
//! Овермайнду в журнале, и такой тир перекрывает ручной выбор. В пакет обмена уходит источник (`tier_source`) и
//! type_id филамента.

use abyss_core::cargo::{parse_inventory, CargoCopy};
use abyss_core::profit::TypeRow;
use abyss_core::share::build_packet;
use abyss_core::store::Store;
use abyss_core::tier_store::BurnKind;
use abyss_core::{RunSummary, ShareBlocks};
use serde_json::json;
use std::collections::HashMap;

fn run(id: &str, char_id: u64, name: &str, start: &str, end: &str, enemies: &[&str]) -> RunSummary {
    let mut r: RunSummary = serde_json::from_value(json!({
        "id": id, "char_id": char_id, "char_name": name, "started_at": start, "ended_at": end,
        "duration_s": abyss_core::cargo::secs_pub(start, end), "status": "completed", "weather": null, "weather_level": null,
        "rooms": [{ "idx": 1, "started_at": start, "duration_s": 300, "spawn": "Tessella", "enemies": enemies, "dmg_out": 0, "dmg_in": 0 }],
        "dmg_out": 0, "dmg_in": 0, "loot_isk": null
    }))
    .unwrap();
    r.entry_system = Some("Otanuomi".into());
    r
}

fn types() -> HashMap<String, TypeRow> {
    let t = |id, name: &str, group: &str| (name.to_string(), TypeRow { type_id: id, name: name.into(), group_id: 1, group_name: group.into(), category_id: 17 });
    HashMap::from([
        t(48121, "Triglavian Survey Database", "Triglavian Data"),
        t(47907, "Chaotic Electrical Filament", "Abyssal Filaments"),
        t(47894, "Raging Dark Filament", "Abyssal Filaments"),
        t(47889, "Fierce Exotic Filament", "Abyssal Filaments"),
    ])
}

fn copy(s: &Store, char_id: u64, at: &str, txt: &str) -> String {
    let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (47907, 20_000_000.0), (47894, 8_000_000.0), (47889, 3_000_000.0)]);
    s.process_cargo_copy(char_id, "x", CargoCopy::build(at, &parse_inventory(txt).unwrap(), &types()), false, &price).unwrap().kind
}

fn tier(s: &Store, id: &str) -> (Option<u8>, Option<String>, Option<String>, Option<String>) {
    let r = s.run_by_id(id).unwrap();
    (r.tier, r.tier_source, r.weather, r.filament)
}

fn some(t: u8, src: &str, w: &str, f: &str) -> (Option<u8>, Option<String>, Option<String>, Option<String>) {
    (Some(t), Some(src.into()), Some(w.into()), Some(f.into()))
}

fn packet(s: &Store, id: &str) -> serde_json::Value {
    s.share_packet(id, &ShareBlocks::default()).unwrap()
}

/// В трюме лежали Chaotic Electrical и Raging Dark, пользователь выбрал «сейчас жгу T5 Electrical», а убыл
/// Raging Dark: верим убыли — тир 4 Dark, источник `cargo`; ручная правка такого забега недоступна.
#[test]
fn cargo_burn_overrides_manual_choice() {
    let s = Store::memory().unwrap();
    let mut r = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", &[]);
    r.apply_tier(Some(5), Some("manual"), Some("Electrical"));
    s.upsert_run(&r, false).unwrap();
    assert_eq!(tier(&s, "a"), some(5, "manual", "Electrical", "Chaotic Electrical"));
    let p = packet(&s, "a");
    assert_eq!((p["tier"].as_u64(), p["tier_source"].as_str(), p["filament_type_id"].as_i64()), (Some(5), Some("manual"), Some(47907)), "{p}");

    copy(&s, 1, "2026-12-06T09:58:00", "Chaotic Electrical Filament\t2\nRaging Dark Filament\t3");
    assert_eq!(copy(&s, 1, "2026-12-06T10:16:00", "Chaotic Electrical Filament\t2\nRaging Dark Filament\t2\nTriglavian Survey Database\t100"), "run");
    assert_eq!(tier(&s, "a"), some(4, "cargo", "Dark", "Raging Dark"), "убыл Raging Dark — он и сожжён");
    let p = packet(&s, "a");
    assert_eq!((p["tier"].as_u64(), p["weather"].as_str(), p["tier_source"].as_str(), p["filament_type_id"].as_i64()), (Some(4), Some("Dark"), Some("cargo"), Some(47894)), "{p}");
    assert_eq!(p["loot"]["isk_burned"], json!(8_000_000.0), "и в луте сожжён он же");

    // ручная правка и сброс такого забега недоступны; повторный разбор логов и окно ESI тир не меняют
    assert!(!s.set_run_tier("a", Some(5), Some("Electrical")).unwrap());
    assert!(!s.set_run_tier("a", None, None).unwrap());
    s.upsert_run(&r, false).unwrap();
    s.save_filament_window(1, "2026-12-06T09:00:00", "2026-12-06T11:00:00", &[BurnKind::from_name("Fierce Exotic Filament", 1).unwrap()]).unwrap();
    assert_eq!(tier(&s, "a"), some(4, "cargo", "Dark", "Raging Dark"));
}

/// Убыли нет (сгорел и выпал такой же) или убыло несколько видов — трюм ничего не доказывает: остаётся выбор
/// пользователя, источник `manual`.
#[test]
fn ambiguous_cargo_does_not_verify() {
    let s = Store::memory().unwrap();
    let mut r = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", &[]);
    r.apply_tier(Some(5), Some("manual"), Some("Electrical"));
    s.upsert_run(&r, false).unwrap();
    copy(&s, 1, "2026-12-06T09:58:00", "Chaotic Electrical Filament\t2\nRaging Dark Filament\t3\nFierce Exotic Filament\t1");
    copy(&s, 1, "2026-12-06T10:16:00", "Chaotic Electrical Filament\t2\nRaging Dark Filament\t2\nTriglavian Survey Database\t100");
    assert_eq!(tier(&s, "a"), some(5, "manual", "Electrical", "Chaotic Electrical"), "убыло два вида (Raging Dark и Fierce Exotic)");
    assert_eq!(packet(&s, "a")["tier_source"], json!("manual"));
    // без тира вовсе: источника и филамента в пакете нет
    let b = run("b", 2, "Alt Pilot", "2026-12-06T12:00:00", "2026-12-06T12:15:00", &[]);
    s.upsert_run(&b, false).unwrap();
    let p = packet(&s, "b");
    assert_eq!((p["tier"].clone(), p["tier_source"].clone(), p["filament_type_id"].clone()), (json!(null), json!(null), json!(null)));
}

/// ESI: за окно между снимками ассетов сожжён один вид. Совпал с ручным выбором — источник становится `esi`
/// (подтверждён); не совпал — тир по ESI. Несколько видов — ручной выбор остаётся.
#[test]
fn esi_confirms_or_overrides_manual() {
    let s = Store::memory().unwrap();
    for (id, at, end) in [("a", "2026-12-06T10:00:00", "2026-12-06T10:15:00"), ("b", "2026-12-06T13:00:00", "2026-12-06T13:15:00"), ("c", "2026-12-06T16:00:00", "2026-12-06T16:15:00")] {
        let mut r = run(id, 1, "Main Pilot", at, end, &[]);
        r.apply_tier(Some(5), Some("manual"), Some("Electrical"));
        s.upsert_run(&r, false).unwrap();
    }
    let k = |n: &str| BurnKind::from_name(n, 1).unwrap();
    s.save_filament_window(1, "2026-12-06T09:00:00", "2026-12-06T11:00:00", &[k("Chaotic Electrical Filament")]).unwrap();
    assert_eq!(tier(&s, "a"), some(5, "esi", "Electrical", "Chaotic Electrical"));
    s.save_filament_window(1, "2026-12-06T12:00:00", "2026-12-06T14:00:00", &[k("Raging Dark Filament")]).unwrap();
    assert_eq!(tier(&s, "b"), some(4, "esi", "Dark", "Raging Dark"), "ESI главнее ручного выбора");
    s.save_filament_window(1, "2026-12-06T15:00:00", "2026-12-06T17:00:00", &[k("Raging Dark Filament"), k("Fierce Exotic Filament")]).unwrap();
    assert_eq!(tier(&s, "c"), some(5, "manual", "Electrical", "Chaotic Electrical"));
    let p = packet(&s, "b");
    assert_eq!((p["tier_source"].as_str(), p["filament_type_id"].as_i64()), (Some("esi"), Some(47894)));
    assert!(!s.set_run_tier("b", Some(6), Some("Gamma")).unwrap(), "тир по ESI вручную не правится");
    assert!(s.set_run_tier("c", Some(3), Some("Exotic")).unwrap(), "неподтверждённый — правится");
    assert_eq!(tier(&s, "c"), some(3, "esi", "Exotic", "Fierce Exotic"), "выбран вид, который в окне ESI есть, — подтверждён");
}

/// Овермайнд в журнале (у каждого тира свой) достовернее ручного выбора: тир — его; погода из выбора остаётся,
/// только если тир совпал. В пакете источник — `log`.
#[test]
fn overmind_in_log_beats_manual() {
    let s = Store::memory().unwrap();
    // выбран T3 Exotic, в комнате Benthic Abyssal Overmind (T5): разбор логов даёт overmind T5
    let mut a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", &["Benthic Abyssal Overmind"]);
    a.apply_tier(Some(3), Some("manual"), Some("Exotic"));
    s.upsert_run(&a, false).unwrap();
    let mut again = a.clone();
    again.apply_tier(Some(5), Some("overmind"), None);
    s.upsert_run(&again, false).unwrap();
    assert_eq!(tier(&s, "a"), (Some(5), Some("overmind".into()), None, None), "тир — по журналу, филамент неизвестен");
    let p = packet(&s, "a");
    assert_eq!((p["tier"].as_u64(), p["tier_source"].as_str(), p["filament_type_id"].clone()), (Some(5), Some("log"), json!(null)));
    // вручную другой тир не поставить; тот же тир — можно уточнить погоду (источник остаётся журналом)
    assert!(!s.set_run_tier("a", Some(3), Some("Exotic")).unwrap());
    assert!(s.set_run_tier("a", Some(5), Some("Gamma")).unwrap());
    assert_eq!(tier(&s, "a"), some(5, "overmind", "Gamma", "Chaotic Gamma"));
    // повторный разбор логов уточнённую погоду не теряет
    s.upsert_run(&again, false).unwrap();
    assert_eq!(tier(&s, "a"), some(5, "overmind", "Gamma", "Chaotic Gamma"));
    assert_eq!(packet(&s, "a")["filament_type_id"], json!(47903));

    // выбор совпал с Овермайндом: источник — журнал, погода — из выбора
    let mut b = run("b", 1, "Main Pilot", "2026-12-06T12:00:00", "2026-12-06T12:15:00", &["Benthic Abyssal Overmind"]);
    b.apply_tier(Some(5), Some("manual"), Some("Electrical"));
    s.upsert_run(&b, false).unwrap();
    let mut again = b.clone();
    again.apply_tier(Some(5), Some("overmind"), None);
    s.upsert_run(&again, false).unwrap();
    assert_eq!(tier(&s, "b"), some(5, "overmind", "Electrical", "Chaotic Electrical"));
    // а ручной выбор поверх Овермайнда при повторном разборе не возвращается
    s.upsert_run(&b, false).unwrap();
    assert_eq!(tier(&s, "b").1.as_deref(), Some("overmind"));
}

/// Группа своих окон: филамент сжёг один персонаж — тир по его трюму переходит на все окна группы, в том числе
/// на окно, вошедшее в группу позже.
#[test]
fn group_gets_tier_from_the_window_that_burned() {
    let s = Store::memory().unwrap();
    let mut a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", &[]);
    a.apply_tier(Some(5), Some("manual"), Some("Electrical"));
    let b = run("b", 2, "Alt Pilot", "2026-12-06T10:00:20", "2026-12-06T10:15:10", &[]);
    for r in [&a, &b] {
        s.upsert_run(r, false).unwrap();
        s.regroup(r).unwrap();
    }
    // сжёг Alt: у него убыли три Raging Dark (фрегаты жгут по три)
    copy(&s, 2, "2026-12-06T09:59:00", "Raging Dark Filament\t6");
    copy(&s, 2, "2026-12-06T10:16:30", "Raging Dark Filament\t3\nTriglavian Survey Database\t50");
    assert_eq!(tier(&s, "b"), some(4, "cargo", "Dark", "Raging Dark"));
    assert_eq!(tier(&s, "a"), some(4, "cargo", "Dark", "Raging Dark"), "ручной выбор Main перекрыт трюмом Alt");
    // третье окно записано позже — получает тир группы при объединении
    let c = run("c", 3, "Third Pilot", "2026-12-06T10:00:30", "2026-12-06T10:15:05", &[]);
    s.upsert_run(&c, false).unwrap();
    s.regroup(&c).unwrap();
    assert_eq!(s.run_by_id("c").unwrap().group_id.as_deref(), Some("a"));
    assert_eq!(tier(&s, "c"), some(4, "cargo", "Dark", "Raging Dark"));
    // окно ESI персонажа, который филамент не жёг (у него сожжённых нет), тир группы не сбрасывает
    s.save_filament_window(1, "2026-12-06T09:00:00", "2026-12-06T11:00:00", &[]).unwrap();
    assert_eq!(tier(&s, "a").1.as_deref(), Some("cargo"));
    for id in ["a", "b", "c"] {
        let p = packet(&s, id);
        assert_eq!((p["tier_source"].as_str(), p["filament_type_id"].as_i64(), p["group_known"].as_u64()), (Some("cargo"), Some(47894), Some(3)), "{p}");
    }
    let _ = build_packet;
}
