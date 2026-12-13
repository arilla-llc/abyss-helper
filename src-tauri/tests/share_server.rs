//! Сквозная проверка обмена результатами против настоящего сервера общей базы (abyss-helper-server).
//! Запуск — `src-tauri/tests/share-e2e.sh` (поднимает сервер с временной базой и тестовым JWKS, подписывает
//! тестовые JWT). Без `ABYSS_SHARE_E2E_URL` тест пропускается.

use abyss_core::cargo::{parse_inventory, CargoCopy};
use abyss_core::profit::TypeRow;
use abyss_core::share::{Q_ERROR, Q_QUEUED, Q_SENT};
use abyss_core::store::Store;
use abyss_core::{Fit, RunSummary, ShareBlocks, SharingSettings};
use abyss_helper_lib::share::{self, Client, Res};
use chrono::{Duration, NaiveDateTime};
use serde_json::{json, Value};
use std::collections::HashMap;

const CHAR: u64 = 95000001;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn ok(r: Res) -> Value {
    match r {
        Res::Ok(v) => v,
        r => panic!("ожидался 2xx: {r:?}"),
    }
}

fn status(r: &Res) -> u16 {
    match r {
        Res::Ok(_) => 200,
        Res::Api { status, .. } => *status,
        Res::Net(e) => panic!("сеть: {e}"),
    }
}

/// Забег как его пишет трекер: в журнале — NPC и чужой корабль флота, свои дроны, система входа, флот.
fn run(id: &str, st: NaiveDateTime) -> RunSummary {
    let en = |name: &str, fam: &str, dout: u64, din: u64, neut: u64, scr: u32| {
        json!({ "name": name, "family": fam, "hits_out": 10, "hits_in": 5, "dmg_out": dout, "dmg_in": din, "neut_gj": neut, "scrams": scr })
    };
    serde_json::from_value(json!({
        "id": id, "char_id": CHAR, "char_name": "E2E Main", "started_at": iso(st), "ended_at": iso(st + Duration::seconds(1105)),
        "duration_s": 1105, "status": "completed", "weather": "Electrical", "weather_level": 3,
        "rooms": [
            { "idx": 1, "started_at": iso(st), "duration_s": 278, "spawn": "Ephialtes", "enemies": [], "dmg_out": 100001, "dmg_in": 12000,
              "enemy_stats": [en("Ephialtes Spearfisher", "Ephialtes", 40000, 3000, 0, 4), en("Gila [TICK] [Other Pilot]", "", 0, 0, 0, 0),
                              en("Hammerhead II* [CORP] [Hammerhead II*]", "", 0, 0, 0, 0)],
              "threats": [{ "kind": "scram", "source": "log", "mobs": [{ "name": "Ephialtes Spearfisher", "count": null, "amount": 4.0 }] }] },
            { "idx": 2, "started_at": iso(st + Duration::seconds(285)), "duration_s": 340, "spawn": "Leshak+Tessella", "enemies": [], "dmg_out": 240000, "dmg_in": 23000,
              "enemy_stats": [en("Blinding Leshak", "Leshak", 150000, 22000, 0, 0), en("Tessella", "Tessella", 90000, 1000, 1800, 0)],
              "threats": [{ "kind": "neut", "source": "log", "mobs": [{ "name": "Tessella", "count": null, "amount": 1800.0 }] }] },
            { "idx": 3, "started_at": iso(st + Duration::seconds(632)), "duration_s": 466, "spawn": "Lucid", "enemies": [], "dmg_out": 80000, "dmg_in": 4000,
              "enemy_stats": [en("Lucid Deepwatcher", "Lucid", 80000, 4000, 0, 0)], "threats": [] }
        ],
        "dmg_out": 420001, "dmg_in": 39000, "loot_isk": null,
        "ship_type_id": 17715, "ship_name": "Gila", "tier": 5, "tier_source": "manual", "filament": "Chaotic Electrical",
        "ship_item_id": 1041234567890u64, "fit_hash": "a3f2c19e07b4d851", "fit_stale": false, "entry_system": "1DQ1-A",
        "party": { "others": ["Other Pilot"], "sources": ["rep"], "fleet_role": null, "fleet_size": null, "size": null }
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
        "rig": [], "subsystem": [], "drones": [{ "type_id": 2486, "name": "Vespa II", "qty": 2 }],
        "cargo_summary": [{ "type_id": 28668, "name": "Nanite Repair Paste", "qty": 50 }],
        "fit_hash": "a3f2c19e07b4d851", "taken_at": "2026-12-10T10:00:00", "eft": ""
    }))
    .unwrap()
}

fn copy(at: NaiveDateTime, txt: &str) -> CargoCopy {
    let t = |id, name: &str, gid, g: &str, cat| (name.to_string(), TypeRow { type_id: id, name: name.into(), group_id: gid, group_name: g.into(), category_id: cat });
    let types = HashMap::from([t(48121, "Triglavian Survey Database", 1, "Triglavian Data", 17), t(56133, "Chaotic Electrical Filament", 2, "Abyssal Filaments", 17)]);
    CargoCopy::build(&iso(at), &parse_inventory(txt).unwrap(), &types)
}

/// Лут забега по копиям трюма (с неизвестной строкой — псевдо-id).
fn add_loot(s: &Store, st: NaiveDateTime) {
    let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0)]);
    s.process_cargo_copy(CHAR, "E2E Main", copy(st - Duration::minutes(5), "Triglavian Survey Database\t10\nChaotic Electrical Filament\t2"), false, &price).unwrap();
    let o = s
        .process_cargo_copy(CHAR, "E2E Main", copy(st + Duration::minutes(20), "Triglavian Survey Database\t210\nChaotic Electrical Filament\t1\nSomething Unknown Thing\t1"), false, &price)
        .unwrap();
    assert_eq!(o.kind, "run");
}

#[test]
fn share_against_real_server() {
    let Some(url) = env("ABYSS_SHARE_E2E_URL") else {
        eprintln!("ABYSS_SHARE_E2E_URL не задана — пропуск (см. src-tauri/tests/share-e2e.sh)");
        return;
    };
    let token = env("ABYSS_SHARE_E2E_TOKEN").expect("ABYSS_SHARE_E2E_TOKEN");
    let c = Client::new(&url).unwrap();

    // чужая подпись — 401, ключа нет
    if let Some(bad) = env("ABYSS_SHARE_E2E_BAD") {
        let r = c.auth(&bad).unwrap_err();
        assert_eq!(status(&r), 401, "{r:?}");
        assert!(r.err_code().starts_with("unauthorized"));
        eprintln!("✓ чужая подпись JWT → 401 ({})", r.err_code());
    }

    // «Поддержать ISK»: публичное /v1/site — поле имени персонажа донатов есть (значение — из окружения сервера)
    let site = ok(c.site());
    assert!(site.get("donation_character_name").is_some() && site.get("boosty_url").is_some(), "{site}");
    eprintln!("✓ GET /v1/site: donation_character_name={}", site["donation_character_name"]);

    // подключение: токен EVE один раз → API-ключ
    let a = c.auth(&token).unwrap();
    assert!(a.api_key.starts_with("ahk_") && a.pseudonym.starts_with("Pilot-") && a.public_name == a.pseudonym && a.created);
    let key = a.api_key.clone();
    eprintln!("✓ POST /v1/auth/eve → {} (created={})", a.public_name, a.created);

    // забег из базы клиента: прямой POST — всё принято, ничего не выброшено/не проигнорировано
    let s = Store::memory().unwrap();
    let st = (chrono::Utc::now() - Duration::hours(3)).naive_utc();
    let st = NaiveDateTime::parse_from_str(&iso(st), "%Y-%m-%dT%H:%M:%S").unwrap();
    let id1 = "7d2a5e3f-0c9f-5a41-9e63-2f8c4d9a1b32";
    s.upsert_run(&run(id1, st), false).unwrap();
    s.save_fit(&gila()).unwrap();
    add_loot(&s, st);
    let mut p = s.share_packet(id1, &ShareBlocks::default()).unwrap();
    p["client_version"] = json!(env!("CARGO_PKG_VERSION"));
    let text = p.to_string();
    for bad in ["E2E Main", "Other Pilot", "1DQ1-A", "TICK", "Hammerhead"] {
        assert!(!text.contains(bad), "в пакете «{bad}»");
    }
    let r = ok(c.post_run(&key, &p));
    assert_eq!(r["stored"], json!({ "combat": true, "fit": true, "loot": true, "rooms": 3 }), "{r}");
    assert_eq!(r["dropped"], json!([]), "сервер ничего не вычищал: {r}");
    assert_eq!(r["ignored_fields"], json!([]), "лишних полей нет: {r}");
    assert_eq!(r["suspicious"], json!(false), "{r}");
    assert_eq!(r["started_hour"], json!(format!("{}:00:00Z", &iso(st)[..13])));
    eprintln!("✓ POST /v1/runs прямой пакет: stored={} dropped=[] ignored_fields=[]", r["stored"]);

    // очередь: «Без лута» → фоновый проход отправляет; сервер заменяет забег целиком (loot=false)
    let sharing = SharingSettings { enabled: true, server_url: url.clone(), ..Default::default() };
    let now = chrono::Utc::now().timestamp();
    s.share_enqueue(id1, &share::blocks_for("noloot", &sharing), now).unwrap();
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now);
    assert_eq!((o.sent, o.unauthorized, o.last_error.clone()), (1, false, None), "{o:?}");
    assert_eq!(s.share_row(id1).unwrap().status, Q_SENT);
    let me = ok(c.me(&key));
    assert_eq!(me["runs_count"], json!(1));
    assert_eq!((me["runs"][0]["loot"].as_bool(), me["runs"][0]["combat"].as_bool(), me["runs"][0]["fit_hash"].as_str()), (Some(false), Some(true), Some("a3f2c19e07b4d851")));
    eprintln!("✓ очередь: «Без лута» отправлено, на сервере забег заменён (loot=false)");

    // лут пришёл позже: забег без лута отправлен, после копий трюма — пересборка и переотправка целиком
    let id2 = "8e3b6f40-1daf-5b52-8f74-3a9d5eab2c43";
    let st2 = st + Duration::minutes(40);
    s.upsert_run(&run(id2, st2), false).unwrap();
    s.share_enqueue(id2, &ShareBlocks::default(), now).unwrap();
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now + 1);
    assert_eq!(o.sent, 1, "{o:?}");
    let me = ok(c.me(&key));
    let r2 = |me: &Value| me["runs"].as_array().unwrap().iter().find(|r| r["run_uuid"] == id2).cloned().unwrap();
    assert_eq!(r2(&me)["loot"], json!(false));
    add_loot(&s, st2);
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now + 2);
    assert_eq!(o.sent, 1, "переотправка после лута: {o:?}");
    assert_eq!(r2(&ok(c.me(&key)))["loot"], json!(true));
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now + 3);
    assert_eq!(o.sent, 0, "без изменений не переотправляем");
    eprintln!("✓ лут пришёл позже → пакет пересобран и отправлен заново; без изменений — тишина");

    // «Всегда»: новый забег ставится и уходит сам
    let id3 = "9f4c7051-2eb0-5c63-9085-4bae6fbc3d54";
    let st3 = (chrono::Utc::now() - Duration::minutes(25)).naive_utc();
    let st3 = NaiveDateTime::parse_from_str(&iso(st3), "%Y-%m-%dT%H:%M:%S").unwrap();
    s.upsert_run(&run(id3, st3), false).unwrap();
    let always = SharingSettings { mode: "always".into(), ..sharing.clone() };
    let o = share::tick(&s, &c, &key, &always, "0.3.0", now + 4);
    assert_eq!((o.sent, s.share_row(id3).map(|r| r.status)), (1, Some(Q_SENT.to_string())), "{o:?}");
    assert_eq!(ok(c.me(&key))["runs_count"], json!(3));
    eprintln!("✓ режим «всегда»: новый забег отправлен сам");

    // 422 — без повтора: забег «из будущего» (часы компьютера ушли вперёд) сервер не примет
    let id4 = "a05d8162-3fc1-5d74-a196-5cbf70cd4e65";
    s.upsert_run(&run(id4, st3 + Duration::hours(5)), false).unwrap();
    s.share_enqueue(id4, &ShareBlocks::default(), now).unwrap();
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now + 5);
    let row = s.share_row(id4).unwrap();
    assert_eq!((o.sent, row.status.as_str()), (0, Q_ERROR), "{o:?}");
    assert!(row.last_error.as_deref().unwrap_or("").contains("422"), "{:?}", row.last_error);
    assert!(s.share_due(now + 100_000, 10).is_empty(), "422 не повторяется");
    eprintln!("✓ 422 → ошибка без повтора: {}", row.last_error.unwrap());

    // имя: задать, занято (409) другим аккаунтом, неверное (422), снять
    let v = ok(c.patch_name(&key, Some("E2E Tester")));
    assert_eq!((v["display_name"].as_str(), v["public_name"].as_str()), (Some("E2E Tester"), Some("E2E Tester")));
    if let Some(t2) = env("ABYSS_SHARE_E2E_TOKEN2") {
        let k2 = c.auth(&t2).unwrap().api_key;
        let r = c.patch_name(&k2, Some("e2e tester"));
        assert_eq!(status(&r), 409, "имя занято без учёта регистра: {r:?}");
        let r = c.patch_name(&k2, Some("Pilot-1234"));
        assert_eq!(status(&r), 422, "{r:?}");
        ok(c.delete_me(&k2));
    }
    let v = ok(c.patch_name(&key, None));
    assert_eq!(v["public_name"].as_str(), Some(a.pseudonym.as_str()));
    eprintln!("✓ PATCH /v1/me: имя, 409 занято, 422 неверное, снять → псевдоним");

    // что хранится: без систем/имён других игроков; персонаж — только для дедупликации
    let me = ok(c.me(&key));
    let t = me.to_string();
    assert!(!t.contains("1DQ1-A") && !t.contains("Other Pilot") && !t.contains("TICK"));
    assert!(me["not_stored"].as_array().unwrap().len() >= 3);
    eprintln!("✓ GET /v1/me: runs_count={}, fits={}, keys={}", me["runs_count"], me["fits"], me["api_keys"].as_array().unwrap().len());

    // «Отключить»: ключ отозван → 401 → очередь просит переподключить
    assert_eq!(status(&c.delete_key(&key)), 200);
    s.share_enqueue(id1, &ShareBlocks::default(), now).unwrap();
    let o = share::tick(&s, &c, &key, &sharing, "0.3.0", now + 6);
    assert!(o.unauthorized && o.sent == 0, "{o:?}");
    assert_eq!(s.share_row(id1).unwrap().status, Q_QUEUED, "остаётся в очереди до переподключения");
    eprintln!("✓ DELETE /v1/auth/key → отправка 401 → «нужно переподключить обмен»");

    // переподключение тем же персонажем — тот же аккаунт и псевдоним; очередь уходит
    let t3 = env("ABYSS_SHARE_E2E_TOKEN3").unwrap_or(token.clone());
    let a2 = c.auth(&t3).unwrap();
    assert_eq!((a2.pseudonym.as_str(), a2.created), (a.pseudonym.as_str(), false));
    let o = share::tick(&s, &c, &a2.api_key, &sharing, "0.3.0", now + 7);
    assert_eq!(o.sent, 1, "{o:?}");

    // «Удалить мои данные на сервере»
    assert_eq!(status(&c.delete_me(&a2.api_key)), 200);
    assert_eq!(status(&c.me(&a2.api_key)), 401);
    eprintln!("✓ DELETE /v1/me → 204, ключ больше не действует");
}
