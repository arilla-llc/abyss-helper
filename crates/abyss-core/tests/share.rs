//! Обмен результатами: пакет забега для сервера (`share::build_packet`) и очередь `share_queue`.
//! Пакет из реального по составу забега (журнал боя с чужими кораблями, флот, система входа, копии трюма,
//! фит из ESI) не содержит систем, имён персонажей и игроков; блоки выключаются.

use abyss_core::cargo::{parse_inventory, CargoCopy};
use abyss_core::profit::TypeRow;
use abyss_core::share::{build_packet, started_hour, Q_DECLINED, Q_QUEUED, Q_SENT};
use abyss_core::store::Store;
use abyss_core::{Fit, RunSummary, ShareBlocks};
use chrono::{Duration, NaiveDateTime};
use serde_json::{json, Value};
use std::collections::HashMap;

const CHAR: u64 = 90000001;
const ID: &str = "5b0f3c1e-8a7d-5e2f-9c41-0d6a2b7e9f10";

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn start() -> NaiveDateTime {
    (chrono::Utc::now() - Duration::hours(3)).naive_utc().with_nanosecond_zero()
}

trait NoNanos {
    fn with_nanosecond_zero(self) -> Self;
}
impl NoNanos for NaiveDateTime {
    fn with_nanosecond_zero(self) -> Self {
        NaiveDateTime::parse_from_str(&iso(self), "%Y-%m-%dT%H:%M:%S").unwrap()
    }
}

/// Забег как его пишет трекер: три комнаты, в журнале — NPC, чужой корабль флота «Gila [TICK] [Other Pilot]»,
/// свои дроны со «*», угрозы; система входа, флот (другой игрок), фит и корабль из ESI.
fn real_run(id: &str, st: NaiveDateTime) -> RunSummary {
    let room = |idx: u32, off: i64, dur: i64, spawn: &str, enemies: Value, threats: Value, out: u64, inn: u64| {
        json!({ "idx": idx, "started_at": iso(st + Duration::seconds(off)), "duration_s": dur, "spawn": spawn,
                "enemies": [], "dmg_out": out, "dmg_in": inn, "enemy_stats": enemies, "threats": threats })
    };
    let en = |name: &str, fam: &str, dout: u64, din: u64, neut: u64, scr: u32| {
        json!({ "name": name, "family": fam, "hits_out": 10, "hits_in": 5, "dmg_out": dout, "dmg_in": din, "neut_gj": neut, "scrams": scr })
    };
    serde_json::from_value(json!({
        "id": id, "char_id": CHAR, "char_name": "Main Pilot", "started_at": iso(st), "ended_at": iso(st + Duration::seconds(1105)),
        "duration_s": 1105, "status": "completed", "weather": "Electrical", "weather_level": 3,
        "rooms": [
            room(1, 0, 278, "Ephialtes", json!([
                en("Ephialtes Spearfisher", "Ephialtes", 40000, 3000, 0, 4),
                en("Ephialtes Lancer", "Ephialtes", 60000, 9000, 0, 0),
                en("Gila [TICK] [Other Pilot]", "", 0, 0, 0, 0),
                en("Hammerhead II* [CORP] [Hammerhead II*]", "", 0, 0, 0, 0),
                en("Other Pilot", "", 1, 1, 0, 0),
            ]), json!([
                { "kind": "scram", "source": "log", "mobs": [{ "name": "Ephialtes Spearfisher", "count": null, "amount": 4.0 },
                                                          { "name": "Other Pilot", "count": null, "amount": 1.0 }] },
                { "kind": "web", "source": "ref", "mobs": [{ "name": "Ephialtes Entangler", "count": null, "amount": null }] },
                { "kind": "teleport", "source": "log", "mobs": [{ "name": "Ephialtes Lancer" }] }
            ]), 100001, 12000),
            room(2, 285, 340, "Leshak+Tessella", json!([
                en("Blinding Leshak", "Leshak", 150000, 22000, 0, 0),
                en("Tessella", "Tessella", 90000, 1000, 1800, 0),
            ]), json!([{ "kind": "neut", "source": "log", "mobs": [{ "name": "Tessella", "count": null, "amount": 1800.0 }] }]), 240000, 23000),
            room(3, 632, 466, "Lucid", json!([en("Lucid Deepwatcher", "Lucid", 80000, 4000, 0, 0)]), json!([]), 80000, 4000),
        ],
        "dmg_out": 420001, "dmg_in": 39000, "loot_isk": null,
        "ship_type_id": 17715, "ship_name": "Gila", "tier": 5, "tier_source": "manual", "filament": "Chaotic Electrical",
        "ship_item_id": 1041234567890u64, "fit_hash": "a3f2c19e07b4d851", "fit_stale": false,
        "entry_system": "1DQ1-A",
        "party": { "others": ["Other Pilot"], "sources": ["rep", "esi_fleet"], "fleet_role": "squad_member", "fleet_size": null, "size": null }
    }))
    .unwrap()
}

fn gila() -> Fit {
    serde_json::from_value(json!({
        "ship_type_id": 17715, "ship_name": "Gila", "ship_item_id": 1041234567890u64,
        "high": [{ "type_id": 1877, "name": "Rapid Light Missile Launcher II", "charge": { "type_id": 27361, "name": "Caldari Navy Scourge Light Missile", "qty": 40 }, "mutated": null }],
        "med": [{ "type_id": 47702, "name": "Abyssal Stasis Webifier", "charge": null, "mutated": {
            "source_type_id": 527, "source_name": "Stasis Webifier II", "mutator_type_id": 47702, "mutator_name": "Unstable Stasis Webifier Mutaplasmid",
            "attrs": [["Скорость", -62.4], ["Оптимал", 15210.0]] } }],
        "low": [{ "type_id": 4405, "name": "Drone Damage Amplifier II", "charge": null, "mutated": null }],
        "rig": [], "subsystem": [],
        "drones": [{ "type_id": 2486, "name": "Vespa II", "qty": 2 }],
        "cargo_summary": [{ "type_id": 28668, "name": "Nanite Repair Paste", "qty": 50 }],
        "fit_hash": "a3f2c19e07b4d851", "taken_at": "2026-12-10T10:00:00", "eft": ""
    }))
    .unwrap()
}

fn types() -> HashMap<String, TypeRow> {
    let t = |id, name: &str, group_id, group: &str, cat| (name.to_string(), TypeRow { type_id: id, name: name.into(), group_id, group_name: group.into(), category_id: cat });
    HashMap::from([
        t(48121, "Triglavian Survey Database", 1, "Triglavian Data", 17),
        t(56133, "Chaotic Electrical Filament", 2, "Abyssal Filaments", 17),
        t(28668, "Nanite Repair Paste", 916, "Nanite Repair Paste", 8),
    ])
}

fn copy(at: NaiveDateTime, txt: &str) -> CargoCopy {
    CargoCopy::build(&iso(at), &parse_inventory(txt).unwrap(), &types())
}

/// Забег + фит + лут по копиям трюма (с неизвестной строкой — псевдо-id < 0).
fn store_with_run() -> (Store, NaiveDateTime) {
    let s = Store::memory().unwrap();
    let st = start();
    s.upsert_run(&real_run(ID, st), false).unwrap();
    s.save_fit(&gila()).unwrap();
    let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0), (28668, 20_000.0)]);
    s.process_cargo_copy(CHAR, "Main Pilot", copy(st - Duration::minutes(5), "Triglavian Survey Database\t10\nChaotic Electrical Filament\t2\nNanite Repair Paste\t100"), false, &price).unwrap();
    let o = s
        .process_cargo_copy(
            CHAR,
            "Main Pilot",
            copy(st + Duration::minutes(20), "Triglavian Survey Database\t210\nChaotic Electrical Filament\t1\nSomething Unknown Thing\t1\nNanite Repair Paste\t60"),
            false,
            &price,
        )
        .unwrap();
    assert_eq!(o.kind, "run");
    (s, st)
}

fn all() -> ShareBlocks {
    ShareBlocks::default()
}

#[test]
fn packet_of_real_run_has_no_places_or_names() {
    let (s, st) = store_with_run();
    let p = s.share_packet(ID, &all()).expect("завершённый забег");
    let text = p.to_string();
    for bad in ["Main Pilot", "Other Pilot", "1DQ1-A", "TICK", "CORP", "Hammerhead II", "Pilot]", "ship_item_id", "entry_system", "char_", "party", "taken_at", "1041234567890", "squad_member"] {
        assert!(!text.contains(bad), "в пакете «{bad}»: {text}");
    }
    let o = p.as_object().unwrap();
    let keys: Vec<&str> = o.keys().map(|k| k.as_str()).collect();
    for k in &keys {
        assert!(
            ["run_uuid", "started_hour", "duration_s", "status", "tier", "weather", "weather_level", "ship_type_id", "ship_name", "rooms", "fit", "loot", "group_size", "share", "tier_source", "filament_type_id", "pilot"].contains(k),
            "лишнее поле {k}"
        );
    }
    assert_eq!(p["run_uuid"], ID);
    assert_eq!(p["started_hour"], json!(format!("{}:00:00Z", &iso(st)[..13])));
    assert_eq!((p["status"].as_str(), p["tier"].as_u64(), p["weather"].as_str(), p["weather_level"].as_u64()), (Some("completed"), Some(5), Some("Electrical"), Some(3)));
    assert_eq!((p["ship_type_id"].as_i64(), p["ship_name"].as_str()), (Some(17715), Some("Gila")));
    // комнаты: только NPC; неизвестный вид угрозы и игроки в угрозах вырезаны
    let rooms = p["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 3);
    let names: Vec<&str> = rooms[0]["enemies"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Ephialtes Spearfisher", "Ephialtes Lancer"]);
    assert_eq!(rooms[0]["scrams"], json!(4.0));
    let kinds: Vec<&str> = rooms[0]["threats"].as_array().unwrap().iter().map(|t| t["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["scram", "web"]);
    assert_eq!(rooms[0]["threats"][0]["mobs"].as_array().unwrap().len(), 1);
    assert_eq!((rooms[1]["spawn"].as_str(), rooms[1]["neut_gj"].as_f64()), (Some("Leshak+Tessella"), Some(1800.0)));
    assert_eq!(rooms[1]["dmg_out"], json!(240000.0));
    // фит: модули, EFT с заголовком «Abyss XXXX», без item_id
    let fit = &p["fit"];
    assert_eq!(fit["fit_hash"], "a3f2c19e07b4d851");
    assert!(fit["eft"].as_str().unwrap().starts_with("[Gila, Abyss A3F2]"));
    assert_eq!(fit["med"][0]["mutated"]["source_name"], "Stasis Webifier II");
    // лут по копиям трюма: строка без типа (псевдо-id) не уходит
    let loot = &p["loot"];
    assert_eq!(loot["source"], "clipboard");
    let items = loot["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["type_id"].as_i64().unwrap() > 0), "{items:?}");
    assert!(items.iter().any(|i| i["name"] == "Triglavian Survey Database" && i["qty"] == json!(200.0)));
    assert!(!items.iter().any(|i| i["name"] == "Something Unknown Thing"));
    assert_eq!(loot["isk_loot"], json!(20_000_000.0));
    assert_eq!(loot["isk_burned"], json!(25_000_000.0));
    assert_eq!(p["group_size"], json!(1));
}

#[test]
fn blocks_switch_off() {
    let (s, _) = store_with_run();
    let p = s.share_packet(ID, &ShareBlocks { combat: false, fit: false, loot: false }).unwrap();
    assert!(p["fit"].is_null() && p["loot"].is_null() && p["share"].is_null());
    for r in p["rooms"].as_array().unwrap() {
        let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["duration_s", "idx", "spawn"].iter().map(|x| x.to_string()).collect::<Vec<_>>().iter().collect::<Vec<_>>(), "без боя — только комната");
    }
    let p = s.share_packet(ID, &ShareBlocks { combat: true, fit: true, loot: false }).unwrap();
    assert!(p["loot"].is_null() && !p["fit"].is_null() && p["rooms"][0].get("enemies").is_some());
}

#[test]
fn not_shared_while_active_or_without_loot_yet() {
    let st = start();
    let mut r = real_run(ID, st);
    r.status = "active".into();
    r.ended_at = None;
    assert!(build_packet(&r, None, &all(), None).is_none(), "идущий забег не отправляется");
    // лут «ждём синхронизацию» — блока лута нет; фит другого корабля — тоже нет
    let mut r = real_run(ID, st);
    r.loot = Some(abyss_core::RunLoot { attribution: "pending".into(), ..Default::default() });
    let mut f = gila();
    f.ship_type_id = 1;
    let p = build_packet(&r, Some(&f), &all(), None).unwrap();
    assert!(p["loot"].is_null() && p["fit"].is_null());
    // группа: свои 2 окна + «делили на 3»; больше 3 кораблей в абисс не входит — старые 4/5 уходят как 3
    r.group_id = Some("g".into());
    r.party.as_mut().unwrap().size = Some(3);
    assert_eq!(build_packet(&r, None, &all(), None).unwrap()["group_size"], json!(3));
    r.party.as_mut().unwrap().size = Some(5);
    assert_eq!(build_packet(&r, None, &all(), None).unwrap()["group_size"], json!(3));
    assert_eq!(started_hour("2026-12-11T14:59:59").as_deref(), Some("2026-12-11T14:00:00Z"));
}

#[test]
fn queue_send_refresh_decline() {
    let (s, st) = store_with_run();
    let now = 1_000;
    assert!(s.share_row(ID).is_none());
    s.share_enqueue(ID, &ShareBlocks { combat: true, fit: true, loot: false }, now).unwrap();
    let due = s.share_due(now, 10);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].status, Q_QUEUED);
    let payload = due[0].payload.clone().unwrap();
    assert!(serde_json::from_str::<Value>(&payload).unwrap()["loot"].is_null(), "«Без лута» запомнено для забега");
    assert!(s.share_mark_sent(ID, &payload, now + 1).unwrap());
    assert_eq!(s.share_row(ID).unwrap().status, Q_SENT);
    assert_eq!(s.share_counts().sent, 1);
    // ничего не изменилось — не переотправляем
    assert_eq!(s.share_refresh(0, now + 2).unwrap(), 0);
    // ответ «сколько делили» → пакет изменился → снова в очередь (сервер заменит целиком)
    s.set_run_share(ID, Some(2)).unwrap();
    assert_eq!(s.share_refresh(0, now + 3).unwrap(), 1);
    let row = s.share_row(ID).unwrap();
    assert_eq!(row.status, Q_QUEUED);
    let p: Value = serde_json::from_str(row.payload.as_deref().unwrap()).unwrap();
    assert_eq!(p["group_size"], json!(2));
    assert!(p["loot"].is_null(), "блоки забега сохраняются при пересборке");
    // пока отправляли, пакет пересобрали — «отправлено» не ставится для старого пакета
    assert!(!s.share_mark_sent(ID, &payload, now + 4).unwrap());
    s.share_mark_retry(ID, 1, now + 60, "HTTP 503").unwrap();
    assert!(s.share_due(now + 10, 10).is_empty(), "бэкофф");
    assert_eq!(s.share_due(now + 60, 10).len(), 1);

    // отказ «Нет»: забег больше не спрашиваем; уже отправленный отказом не затирается
    let id2 = "6c1f4d2e-9b8e-5f30-8d52-1e7b3c8f0a21";
    s.upsert_run(&real_run(id2, st + Duration::minutes(30)), false).unwrap();
    let since = iso(st - Duration::hours(1));
    assert_eq!(s.share_unasked(&since).iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [id2]);
    s.share_decline(id2, now).unwrap();
    s.share_decline(ID, now).unwrap();
    assert_eq!(s.share_row(id2).unwrap().status, Q_DECLINED);
    assert_eq!(s.share_row(ID).unwrap().status, Q_QUEUED);
    assert!(s.share_unasked(&since).is_empty());
    s.share_clear().unwrap();
    assert!(s.share_rows().is_empty());
}

#[test]
fn late_loot_requeues_sent_run() {
    // лут пришёл позже: без копий трюма лута нет → после второй копии он есть → пакет пересобирается
    let s = Store::memory().unwrap();
    let st = start();
    s.upsert_run(&real_run(ID, st), false).unwrap();
    s.share_enqueue(ID, &all(), 10).unwrap();
    let p = s.share_due(10, 1)[0].payload.clone().unwrap();
    assert!(serde_json::from_str::<Value>(&p).unwrap()["loot"].is_null());
    s.share_mark_sent(ID, &p, 11).unwrap();
    let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0)]);
    s.process_cargo_copy(CHAR, "Main Pilot", copy(st - Duration::minutes(5), "Triglavian Survey Database\t10\nChaotic Electrical Filament\t2"), false, &price).unwrap();
    s.process_cargo_copy(CHAR, "Main Pilot", copy(st + Duration::minutes(20), "Triglavian Survey Database\t60\nChaotic Electrical Filament\t1"), false, &price).unwrap();
    assert_eq!(s.share_refresh(0, 12).unwrap(), 1);
    let row = s.share_row(ID).unwrap();
    let p: Value = serde_json::from_str(row.payload.as_deref().unwrap()).unwrap();
    assert_eq!((row.status.as_str(), p["loot"]["source"].as_str()), (Q_QUEUED, Some("clipboard")));
}

/// Ручная отправка («Поделиться…»): блоки выбираются для конкретного забега, предпросмотр — тот же пакет,
/// что уйдёт, и выбор сохраняется при пересборке (настройки при этом не участвуют).
#[test]
fn manual_send_uses_per_run_blocks_and_preview_matches() {
    let (s, _) = store_with_run();
    let only_loot = ShareBlocks { combat: false, fit: false, loot: true };
    let preview = s.share_packet(ID, &only_loot).unwrap();
    assert!(preview["fit"].is_null(), "фит выключен для этого забега");
    assert!(!preview["loot"].is_null(), "лут включён");
    let rooms = preview["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 3, "комнаты (спавн и время) уходят всегда");
    assert!(rooms.iter().all(|r| r.get("dmg_out").is_none_or(Value::is_null) && r.get("enemies").is_none_or(|e| e.as_array().is_none_or(|a| a.is_empty()))), "без боя: {rooms:?}");
    // всё включено — другой пакет
    let full = s.share_packet(ID, &all()).unwrap();
    assert!(!full["fit"].is_null() && full != preview);
    // в очередь уходит ровно то, что показал предпросмотр
    s.share_enqueue(ID, &only_loot, 100).unwrap();
    let row = s.share_row(ID).unwrap();
    assert_eq!(serde_json::from_str::<Value>(row.payload.as_deref().unwrap()).unwrap(), preview);
    assert_eq!(row.blocks, only_loot);
    // пересборка (ответ «сколько делили») — блоки забега те же
    s.share_mark_sent(ID, row.payload.as_deref().unwrap(), 101).unwrap();
    s.set_run_share(ID, Some(2)).unwrap();
    assert_eq!(s.share_refresh(0, 102).unwrap(), 1);
    let p: Value = serde_json::from_str(s.share_row(ID).unwrap().payload.as_deref().unwrap()).unwrap();
    assert!(p["fit"].is_null() && !p["loot"].is_null());
    // повторная ручная отправка с другим набором заменяет выбор
    s.share_enqueue(ID, &ShareBlocks { combat: true, fit: true, loot: false }, 103).unwrap();
    let p: Value = serde_json::from_str(s.share_row(ID).unwrap().payload.as_deref().unwrap()).unwrap();
    assert!(!p["fit"].is_null() && p["loot"].is_null());
    // идущего / несуществующего забега в предпросмотре нет
    assert!(s.share_packet("nope", &all()).is_none());
}

/// Групповой забег: у всех своих окон одного забега — один случайный `group_uuid` (UUID v4, не выводится из
/// id забегов/персонажей), `group_known` = свои окна, `group_size` = вся группа; лут у каждого окна свой
/// (его копия трюма) — в сумме не задваивается; при пересборке пакета идентификатор тот же. У соло полей нет.
#[test]
fn group_runs_share_one_random_uuid() {
    let s = Store::memory().unwrap();
    let st = start();
    let ids = ["11111111-1111-5111-8111-111111111111", "22222222-2222-5222-8222-222222222222", "33333333-3333-5333-8333-333333333333"];
    let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0)]);
    for (i, id) in ids.iter().enumerate() {
        let mut r = real_run(id, st + Duration::seconds(i as i64 * 20));
        r.char_id = CHAR + i as u64;
        r.char_name = format!("Box {i}");
        r.party = None;
        s.upsert_run(&r, false).unwrap();
        s.regroup(&r).unwrap();
    }
    // лут: филамент сжёг первый, базы данных подобрали первый (100 шт.) и третий (50 шт.); второй — без копий
    s.process_cargo_copy(CHAR, "Box 0", copy(st - Duration::minutes(5), "Chaotic Electrical Filament\t2"), false, &price).unwrap();
    s.process_cargo_copy(CHAR, "Box 0", copy(st + Duration::minutes(21), "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t100"), false, &price).unwrap();
    s.process_cargo_copy(CHAR + 2, "Box 2", copy(st - Duration::minutes(4), "Triglavian Survey Database\t5"), false, &price).unwrap();
    s.process_cargo_copy(CHAR + 2, "Box 2", copy(st + Duration::minutes(22), "Triglavian Survey Database\t55"), false, &price).unwrap();
    s.set_group_split(ids[0], Some("split"), false).unwrap();

    let p: Vec<Value> = ids.iter().map(|id| s.share_packet(id, &all()).unwrap()).collect();
    let g = p[0]["group_uuid"].as_str().expect("group_uuid").to_string();
    let u = uuid::Uuid::parse_str(&g).unwrap();
    assert_eq!(u.get_version_num(), 4, "случайный UUID");
    assert!(!ids.contains(&g.as_str()), "не id забега");
    for x in &p {
        assert_eq!((x["group_uuid"].as_str(), x["group_known"].as_u64(), x["group_size"].as_u64()), (Some(g.as_str()), Some(3), Some(3)), "{x}");
        assert!(x["share"].is_null(), "вся группа — свои окна: доли нет");
        let t = x.to_string();
        assert!(!t.contains("Box ") && !t.contains("1DQ1-A"), "{t}");
    }
    // лут — у каждого окна свой, даже при «делить поровну» (делёж — только в «моём итоге» программы)
    assert_eq!((p[0]["loot"]["isk_loot"].as_f64(), p[0]["loot"]["isk_burned"].as_f64()), (Some(10_000_000.0), Some(25_000_000.0)));
    assert!(p[1]["loot"].is_null(), "без копий трюма лута окна нет");
    assert_eq!((p[2]["loot"]["isk_loot"].as_f64(), p[2]["loot"]["isk_burned"].as_f64()), (Some(5_000_000.0), Some(0.0)));
    // пересборка — тот же пакет; повторный разбор логов и перегруппировка идентификатор не меняют
    let again = real_run(ids[1], st + Duration::seconds(20));
    let mut again = again;
    again.char_id = CHAR + 1;
    again.char_name = "Box 1".into();
    again.party = None;
    s.upsert_run(&again, false).unwrap();
    s.regroup(&again).unwrap();
    let q = s.share_packet(ids[1], &all()).unwrap();
    assert_eq!((&q["group_uuid"], &q["group_known"], &q["group_size"]), (&p[1]["group_uuid"], &p[1]["group_known"], &p[1]["group_size"]));
    assert_eq!(s.share_packet(ids[0], &all()).unwrap(), p[0], "пересборка без изменений — тот же пакет");

    // в группе был ещё игрок? нет: 3 своих окна — это уже вся группа. А вот 2 окна + чужой игрок:
    let s2 = Store::memory().unwrap();
    for (i, id) in ids.iter().take(2).enumerate() {
        let mut r = real_run(id, st + Duration::seconds(i as i64 * 20));
        r.char_id = CHAR + i as u64;
        r.char_name = format!("Box {i}");
        s2.upsert_run(&r, false).unwrap();
        s2.regroup(&r).unwrap();
    }
    s2.process_cargo_copy(CHAR, "Box 0", copy(st - Duration::minutes(5), "Chaotic Electrical Filament\t2"), false, &price).unwrap();
    s2.process_cargo_copy(CHAR, "Box 0", copy(st + Duration::minutes(21), "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t100"), false, &price).unwrap();
    s2.set_run_share(ids[0], Some(3)).unwrap();
    let a = s2.share_packet(ids[0], &all()).unwrap();
    let b = s2.share_packet(ids[1], &all()).unwrap();
    assert_eq!(a["group_uuid"], b["group_uuid"]);
    assert_ne!(a["group_uuid"].as_str(), Some(g.as_str()), "в другой базе — другой случайный идентификатор");
    assert_eq!((a["group_known"].as_u64(), a["group_size"].as_u64(), a["share"].as_f64()), (Some(2), Some(3), Some(0.667)));
    assert_eq!(a["loot"]["isk_loot"].as_f64(), Some(10_000_000.0), "лут — как в трюме, без деления на долю");

    // один свой персонаж в чужой группе: идентификатор появляется с ответом «делили на 2» и дальше не меняется
    let s3 = Store::memory().unwrap();
    s3.upsert_run(&real_run(ID, st), false).unwrap();
    let solo = s3.share_packet(ID, &all()).unwrap();
    assert!(solo.get("group_uuid").is_none() && solo.get("group_known").is_none(), "соло — без полей группы: {solo}");
    s3.set_run_share(ID, Some(2)).unwrap();
    let one = s3.share_packet(ID, &all()).unwrap();
    let g1 = one["group_uuid"].as_str().unwrap().to_string();
    assert_eq!((one["group_known"].as_u64(), one["group_size"].as_u64()), (Some(1), Some(2)));
    assert_ne!(g1, ID);
    s3.set_run_share(ID, Some(3)).unwrap();
    let one = s3.share_packet(ID, &all()).unwrap();
    assert_eq!((one["group_uuid"].as_str(), one["group_size"].as_u64()), (Some(g1.as_str()), Some(3)));
    // ответ «1» — снова соло
    s3.set_run_share(ID, Some(1)).unwrap();
    assert!(s3.share_packet(ID, &all()).unwrap().get("group_uuid").is_none());
}

/// Комнаты в пакете: номер, спавн, длительность, урон, мобы и угрозы. Журнал EVE пишет только скрам, нейт и
/// урон — сетки/дампы/пейнтеры/ремонт добавляются по справочнику способностей NPC (`source = ref`), в истории
/// забега их нет. Имена игроков в угрозы не попадают; без блока «бой» угроз и мобов в пакете нет.
#[test]
fn rooms_carry_threats_from_log_and_npc_reference() {
    let r = real_run(ID, start());
    let p = build_packet(&r, None, &all(), None).unwrap();
    let rooms = p["rooms"].as_array().unwrap();
    assert_eq!(rooms.iter().map(|x| (x["idx"].as_u64().unwrap(), x["spawn"].as_str().unwrap(), x["duration_s"].as_i64().unwrap())).collect::<Vec<_>>(),
               vec![(1, "Ephialtes", 278), (2, "Leshak+Tessella", 340), (3, "Lucid", 466)]);
    let kinds = |i: usize| -> Vec<(String, String, Vec<String>)> {
        rooms[i]["threats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let mobs = t["mobs"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap().to_string()).collect();
                (t["kind"].as_str().unwrap().to_string(), t["source"].as_str().unwrap().to_string(), mobs)
            })
            .collect()
    };
    let s = |a: &str, b: &str, m: &[&str]| (a.to_string(), b.to_string(), m.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    // комната 1: скрам — факт журнала (игрок вычищен), сетка — как записана; неизвестный вид отброшен
    assert_eq!(kinds(0), vec![s("scram", "log", &["Ephialtes Spearfisher"]), s("web", "ref", &["Ephialtes Entangler"])]);
    assert_eq!(rooms[0]["threats"][0]["mobs"][0]["amount"], json!(4.0));
    // комната 2: нейт из журнала + по справочнику Blinding Leshak — дамп и ремонт своих
    assert_eq!(kinds(1), vec![s("neut", "log", &["Tessella"]), s("damp", "ref", &["Blinding Leshak"]), s("rep", "ref", &["Blinding Leshak"])]);
    assert_eq!(rooms[1]["threats"][1]["mobs"][0], json!({ "name": "Blinding Leshak", "count": null, "amount": null }));
    // комната 3: в журнале угроз не было, по справочнику Lucid Deepwatcher — пейнтер
    assert_eq!(kinds(2), vec![s("paint", "ref", &["Lucid Deepwatcher"])]);
    // скрамблер, который не успел сработать (в журнале его скрама нет), — по справочнику; сработавший — только из журнала
    let mut r2 = r.clone();
    r2.rooms[2].enemy_stats.push(serde_json::from_value(json!({ "name": "Ephialtes Spearfisher", "family": "Ephialtes", "hits_out": 1, "hits_in": 0, "dmg_out": 10, "dmg_in": 0, "neut_gj": 0, "scrams": 0 })).unwrap());
    r2.rooms[2].enemies = vec!["Lucid Warden".into(), "Other Pilot".into(), "Lucid Deepwatcher".into()];
    let p2 = build_packet(&r2, None, &all(), None).unwrap();
    let t: Vec<(String, String)> = p2["rooms"][2]["threats"].as_array().unwrap().iter().map(|t| (t["kind"].as_str().unwrap().into(), t["mobs"][0]["name"].as_str().unwrap().into())).collect();
    assert_eq!(t, vec![("scram".to_string(), "Ephialtes Spearfisher".to_string()), ("web".into(), "Lucid Warden".into()), ("paint".into(), "Lucid Deepwatcher".into())]);
    assert!(!p2.to_string().contains("Other Pilot"));
    // пересборка пакета стабильна (иначе забег переотправлялся бы бесконечно)
    assert_eq!(p, build_packet(&r, None, &all(), None).unwrap());
    // без блока «бой» — только номер, спавн и длительность
    let off = build_packet(&r, None, &ShareBlocks { combat: false, ..all() }, None).unwrap();
    for x in off["rooms"].as_array().unwrap() {
        assert!(x.get("threats").is_none() && x.get("enemies").is_none() && x.get("dmg_out").is_none(), "{x}");
        assert!(x["idx"].is_u64() && x["spawn"].is_string() && x["duration_s"].is_i64());
    }
}

/// Метка пилота: случайная, одна на персонажа, не id и не имя; после «удалить мои данные» — новая.
#[test]
fn pilot_mark_is_random_and_stable() {
    let (s, _) = store_with_run();
    let mark = || s.share_packet(ID, &all()).unwrap()["pilot"].as_str().unwrap().to_string();
    let a = mark();
    assert!(a.len() == 32 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(a, mark());
    s.share_clear().unwrap();
    assert_ne!(a, mark());
}
