//! Сквозные сценарии по копиям трюма (Ctrl+C до входа и после выхода), без сети:
//! лут = всё, что прибавилось (кроме расходников), один сожжённый филамент, расходники — минус в итоге;
//! «Сегодня» обновляется сразу после второй копии; статистика расхода без известного фита/корабля.

use abyss_core::cargo::{parse_inventory, CargoCopy};
use abyss_core::profit::TypeRow;
use abyss_core::store::Store;
use abyss_core::{Engine, ReportOpts, RunSummary};
use chrono::{Duration, Local, NaiveDateTime, TimeZone};
use std::collections::HashMap;

const CHAR: u64 = 90000001;

fn t(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// UTC ISO для сегодняшнего локального времени `h:m` (сводка «Сегодня» — по локальной дате).
fn today_utc(h: u32, m: u32) -> NaiveDateTime {
    let lt = Local::now().date_naive().and_hms_opt(h, m, 0).unwrap();
    Local.from_local_datetime(&lt).earliest().unwrap().naive_utc()
}

fn run(id: &str, start: NaiveDateTime, mins: i64) -> RunSummary {
    let end = start + Duration::minutes(mins);
    let mut r: RunSummary = serde_json::from_value(serde_json::json!({
        "id": id, "char_id": CHAR, "char_name": "Test Pilot", "started_at": iso(start), "ended_at": iso(end),
        "duration_s": mins * 60, "status": "completed", "weather": "Electrical", "weather_level": 2,
        "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
    }))
    .unwrap();
    // «сейчас жгу: T5 Electrical»; корабля и фита нет (ESI /ship/ не ответил или нет права)
    r.apply_tier(Some(5), Some(abyss_core::tiers::SOURCE_MANUAL), Some("Electrical"));
    r
}

fn types() -> HashMap<String, TypeRow> {
    let t = |id, name: &str, group_id, group: &str, cat| (name.to_string(), TypeRow { type_id: id, name: name.into(), group_id, group_name: group.into(), category_id: cat });
    HashMap::from([
        t(48121, "Triglavian Survey Database", 1, "Triglavian Data", 17),
        t(56133, "Chaotic Electrical Filament", 2, "Abyssal Filaments", 17),
        t(56131, "Chaotic Dark Filament", 2, "Abyssal Filaments", 17),
        t(47702, "Abyssal Stasis Webifier", 3, "Stasis Web", 7),
        t(60001, "Veles Supratidal Entropic Disintegrator Blueprint", 4, "Entropic Disintegrator Blueprint", 9),
        t(62290, "BlastShot Condenser Pack M", 5, "Advanced Vorton Projector Charge", 8),
        t(28668, "Nanite Repair Paste", 916, "Nanite Repair Paste", 8),
        t(46002, "Agency 'Hardshell' TB5 Dose II", 303, "Booster", 20),
        // тип известен только по имени (детали не запрошены) — расходник по названию
        t(47926, "Standard Blue Pill Booster", 0, "", 0),
    ])
}

fn copy(at: NaiveDateTime, txt: &str) -> CargoCopy {
    CargoCopy::build(&iso(at), &parse_inventory(txt).unwrap(), &types())
}

fn prices() -> HashMap<i32, f64> {
    HashMap::from([
        (48121, 100_000.0),
        (56133, 25_000_000.0),
        (56131, 20_000_000.0),
        (62290, 1_000.0),
        (28668, 20_000.0),
        (46002, 5_000_000.0),
        (47926, 2_000_000.0),
        // чертежа и мутированного модуля на рынке нет — «без цены»
    ])
}

const BEFORE: &str = "Triglavian Survey Database*\t100\nChaotic Electrical Filament*\t2\nBlastShot Condenser Pack M*\t900\nNanite Repair Paste*\t300\nAgency 'Hardshell' TB5 Dose II*\t2\nStandard Blue Pill Booster*\t1";
const AFTER: &str = "Triglavian Survey Database*\t300\nChaotic Electrical Filament*\t2\nChaotic Dark Filament*\t1\nAbyssal Stasis Webifier*\t\nVeles Supratidal Entropic Disintegrator Blueprint*\nSomething Unknown Thing*\t1\nBlastShot Condenser Pack M*\t600\nNanite Repair Paste*\t260\nAgency 'Hardshell' TB5 Dose II*\t1\nStandard Blue Pill Booster*\t1";

/// Лут 65 млн (TSD 20 + выпавший такой же Electrical 25 + Dark 20), филамент −25, расходники −6,1
/// (BlastShot 300 × 1000 + паста 40 × 20 000 + бустер 5 млн) → итог 33,9 млн.
const NET: f64 = 65_000_000.0 - 25_000_000.0 - 6_100_000.0;

#[test]
fn copies_before_after_full_rule() {
    let s = Store::memory().unwrap();
    let start = today_utc(12, 0);
    let r = run("a", start, 18);
    s.upsert_run(&r, false).unwrap();
    let price = |_: &[i32]| prices();
    let o = s.process_cargo_copy(CHAR, "Test Pilot", copy(start - Duration::minutes(50), BEFORE), false, &price).unwrap();
    assert_eq!(o.kind, "baseline");
    let o = s.process_cargo_copy(CHAR, "Test Pilot", copy(start + Duration::minutes(19), AFTER), false, &price).unwrap();
    assert_eq!((o.kind.as_str(), o.paired), ("run", true), "копия «до» за 50 мин — ещё пара (окно 60 мин)");
    assert!((o.isk_net - NET).abs() < 1.0, "{}", o.isk_net);

    let mut v = s.all_runs(Some(CHAR));
    s.attach_loot(&mut v);
    let l = v[0].loot.clone().unwrap();
    let item = |n: &str| l.items.iter().find(|i| i.name == n).map(|i| (i.qty, i.isk));
    assert_eq!(item("Triglavian Survey Database"), Some((200.0, Some(20_000_000.0))));
    assert_eq!(item("Chaotic Electrical Filament"), Some((1.0, Some(25_000_000.0))), "сгорел один и выпал такой же — лут +1");
    assert_eq!(item("Chaotic Dark Filament"), Some((1.0, Some(20_000_000.0))), "другой филамент — лут");
    assert_eq!(item("Abyssal Stasis Webifier"), Some((1.0, None)), "мутированный — в списке, без цены");
    assert_eq!(item("Veles Supratidal Entropic Disintegrator Blueprint"), Some((1.0, None)), "чертёж без цены — в списке");
    assert_eq!(item("Something Unknown Thing"), Some((1.0, None)), "строка без типа — тоже лут");
    assert!(item("BlastShot Condenser Pack M").is_none() && item("Nanite Repair Paste").is_none(), "расходники — не лут");
    assert!(l.items.iter().find(|i| i.name == "Abyssal Stasis Webifier").unwrap().mutated);
    assert_eq!((l.burned.len(), l.burned[0].name.as_str(), l.isk_burned), (1, "Chaotic Electrical", 25_000_000.0));
    let sup: Vec<(&str, i64)> = l.supplies.iter().map(|x| (x.name.as_str(), x.qty)).collect();
    assert_eq!(sup.len(), 3, "{sup:?}");
    assert!(sup.contains(&("BlastShot Condenser Pack M", 300)) && sup.contains(&("Nanite Repair Paste", 40)) && sup.contains(&("Agency 'Hardshell' TB5 Dose II", 1)));
    assert!((l.isk_supplies - 6_100_000.0).abs() < 1.0);
    assert!((l.isk_loot - 65_000_000.0).abs() < 1.0);
    assert!(!l.partial);
    assert_eq!(v[0].consumables.as_ref().map(|c| c.len()), Some(3), "статистика расхода — та же пара");

    // «Сегодня» — сразу, без ESI: итог, расходники, ISK/ч (итог / время в абиссе)
    let today = Local::now().format("%Y-%m-%d").to_string();
    let d = s.day_stats(&today);
    assert!((d.isk_net.unwrap() - NET).abs() < 1.0, "{:?}", d.isk_net);
    let det = d.detail.clone().unwrap();
    assert!((det.supplies - 6_100_000.0).abs() < 1.0);
    assert!((d.isk_per_hour.unwrap() - NET * 3600.0 / 1080.0).abs() < 10.0);
    assert!(det.items.iter().any(|i| i.kind == "supply" && i.name == "BlastShot Condenser Pack M"));
    // профит и статистика — тоже
    let rep = s.profit_report(None, abyss_core::ProfitQuery::earned(None));
    assert!((rep.isk_net - NET).abs() < 1.0);
    assert!((rep.breakdown.supplies - 6_100_000.0).abs() < 1.0);
    assert_eq!(rep.unpriced, 2, "чертёж и неизвестная строка без цены (мутированный — отдельно)");
    let st = s.stats(None, None);
    assert!((st.by_day[0].isk.unwrap() - NET).abs() < 1.0);
    assert!(st.by_tier[0].isk_per_hour.unwrap() > 0.0);
}

#[test]
fn burn_hint_and_unknown_hint() {
    // без выбора: в трюме был один вид — он и сгорел (выпал такой же: убыли нет, лут +1)
    let b = copy(t("2026-12-07T10:00:00"), "Chaotic Electrical Filament\t1");
    let a = copy(t("2026-12-07T10:20:00"), "Chaotic Electrical Filament\t1");
    let l = abyss_core::cargo::run_loot_of(&b, &a, &prices(), &Default::default(), None, None);
    assert_eq!((l.isk_loot, l.isk_burned, l.isk_net), (25_000_000.0, 25_000_000.0, 0.0));
    // в трюме два вида, выбор не сделан, тир/погода неизвестны, убыл один — он
    let b = copy(t("2026-12-07T10:00:00"), "Chaotic Electrical Filament\t2\nChaotic Dark Filament\t1");
    let a = copy(t("2026-12-07T10:20:00"), "Chaotic Electrical Filament\t1\nChaotic Dark Filament\t1");
    let l = abyss_core::cargo::run_loot_of(&b, &a, &prices(), &Default::default(), None, None);
    assert_eq!((l.burned[0].name.as_str(), l.items.len()), ("Chaotic Electrical", 0));
}

/// Расходники по названию, когда категория типа неизвестна; реальная копия пользователя.
#[test]
fn consumables_by_name_on_real_copy() {
    use abyss_core::supplies::consumable_kind_by_name as k;
    assert_eq!(k("Nanite Repair Paste"), Some("paste"));
    assert_eq!(k("BlastShot Condenser Pack M"), Some("charge"));
    assert_eq!(k("ElectroPunch Ultra M"), Some("charge"));
    assert_eq!(k("StrikeSnipe Ultra M"), Some("charge"));
    assert_eq!(k("Agency 'Hardshell' TB5 Dose II"), Some("booster"));
    assert_eq!(k("Standard Blue Pill Booster"), Some("booster"));
    assert_eq!(k("Navy Cap Booster 400"), Some("charge"));
    assert_eq!(k("Caldari Navy Scourge Light Missile"), Some("charge"));
    for not in ["Medium Shield Booster II", "Rapid Light Missile Launcher II", "Zero-Point Condensate", "Baryon Exotic Plasma M Blueprint", "Gravid Medium Cap Battery Mutaplasmid", "Pith X-Type Large Shield Booster"] {
        assert_eq!(k(not), None, "{not}");
    }
    // копия трюма пользователя (05.12.2026), все типы известны только по имени (группа 0)
    let txt = "Nanite Repair Paste*\t295\nBlastShot Condenser Pack M*\t902\nElectroPunch Ultra M*\t3936\nStrikeSnipe Ultra M*\t1169\nAgency 'Hardshell' TB5 Dose II*\t2\nStandard Blue Pill Booster*\t2\nZero-Point Condensate*\t124\nGravid Medium Cap Battery Mutaplasmid*\t1\nChaotic Electrical Filament*\t1\nRaging Firestorm Filament*\t1\nTriglavian Survey Database*\t219\nBaryon Exotic Plasma M Blueprint*\t\nVeles Supratidal Entropic Disintegrator Blueprint*\n";
    let lines = parse_inventory(txt).unwrap();
    let only_names: HashMap<String, TypeRow> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (l.name.clone(), TypeRow { type_id: 1000 + i as i32, name: l.name.clone(), group_id: 0, group_name: String::new(), category_id: 0 }))
        .collect();
    let c = CargoCopy::build("2026-12-05T10:00:00", &lines, &only_names);
    let class = |n: &str| c.items.iter().find(|i| i.name == n).map(|i| i.class.as_str());
    assert_eq!(class("Nanite Repair Paste"), Some("paste"));
    assert_eq!(class("BlastShot Condenser Pack M"), Some("charge"));
    assert_eq!(class("ElectroPunch Ultra M"), Some("charge"));
    assert_eq!(class("StrikeSnipe Ultra M"), Some("charge"));
    assert_eq!(class("Agency 'Hardshell' TB5 Dose II"), Some("booster"));
    assert_eq!(class("Standard Blue Pill Booster"), Some("booster"));
    assert_eq!(class("Zero-Point Condensate"), Some("other"));
    assert_eq!(c.items.len(), lines.len(), "хранятся все строки");
    assert!(c.full && c.consumables);
}

/// Пользователь: 5 забегов с копиями, а «заряды: мало данных (0/3)» — у забегов нет корабля/фита
/// (ESI `/ship/` не ответил), и «Готов к заходу?» сразу выходил с 0. Теперь — откат на «любой корабль этого тира».
#[test]
fn supply_stats_without_known_fit_or_ship() {
    let s = Store::memory().unwrap();
    let price = |_: &[i32]| prices();
    // три забега, расход BlastShot 300 / 500 / 400; перед вторым трюм пополнен
    let plan = [(1000, 700), (1300, 800), (720, 320)];
    let mut last = None;
    for (i, (b, a)) in plan.iter().enumerate() {
        let start = today_utc(9, 0) + Duration::minutes(30 * i as i64);
        let r = run(&format!("r{i}"), start, 18);
        s.upsert_run(&r, false).unwrap();
        s.process_cargo_copy(CHAR, "Test Pilot", copy(start - Duration::minutes(2), &format!("BlastShot Condenser Pack M\t{b}\nChaotic Electrical Filament\t3")), false, &price).unwrap();
        let o = s.process_cargo_copy(CHAR, "Test Pilot", copy(start + Duration::minutes(19), &format!("BlastShot Condenser Pack M\t{a}\nChaotic Electrical Filament\t2")), false, &price).unwrap();
        assert_eq!(o.kind, "run");
        last = Some(r);
    }
    let last = s.all_runs(Some(CHAR)).into_iter().find(|r| Some(&r.id) == last.as_ref().map(|x| &x.id)).unwrap();
    assert!(last.ship_type_id.is_none() && last.fit_hash.is_none());
    let r = s.readiness(CHAR, Some(&last), Some((5, "Electrical".into())));
    assert_eq!(r.supply_runs, 3, "раньше было 0/3");
    assert_eq!((r.supply_group.as_deref(), r.supply_group_label.as_deref()), (Some("any_ship"), Some("любой корабль · T5")));
    assert_eq!((r.runs_7d, r.copy_runs_7d), (3, 3));
    let w = r.warning.expect("⚠ может не хватить");
    assert_eq!((w.name.as_str(), w.need, w.have), ("BlastShot Condenser Pack M", 500, Some(320)));
    // в статистике — тоже (корабль «Неизвестно»)
    let st = s.stats(None, None);
    assert_eq!((st.by_consumable[0].runs, st.by_consumable[0].max), (3, 500));
}

/// «Начало учёта»: статистика и профит — с этой даты; «Сегодня» не затрагивается; ничего не удаляется.
#[test]
fn stats_from_hides_older_days() {
    let s = Store::memory().unwrap();
    let price = |_: &[i32]| prices();
    let old = t("2026-11-01T10:00:00");
    s.upsert_run(&run("old", old, 18), false).unwrap();
    s.process_cargo_copy(CHAR, "x", copy(old - Duration::minutes(2), "Triglavian Survey Database\t10"), false, &price).unwrap();
    s.process_cargo_copy(CHAR, "x", copy(old + Duration::minutes(19), "Triglavian Survey Database\t5010"), false, &price).unwrap();
    let now = today_utc(12, 0);
    s.upsert_run(&run("new", now, 18), false).unwrap();
    s.process_cargo_copy(CHAR, "x", copy(now - Duration::minutes(2), "Triglavian Survey Database\t5010"), false, &price).unwrap();
    s.process_cargo_copy(CHAR, "x", copy(now + Duration::minutes(19), "Triglavian Survey Database\t5110"), false, &price).unwrap();
    assert_eq!(s.stats(None, None).total_runs, 2);
    let all = s.profit_report(None, abyss_core::ProfitQuery::earned(None)).isk_net;
    assert!((all - 510_000_000.0).abs() < 1.0, "{all}");

    let today = Local::now().format("%Y-%m-%d").to_string();
    s.set_opts(ReportOpts { stats_from: Some(today.clone()), include_estimate: false });
    let st = s.stats(None, None);
    assert_eq!(st.total_runs, 1);
    let rep = s.profit_report(None, abyss_core::ProfitQuery::earned(None));
    assert!((rep.isk_net - 10_000_000.0).abs() < 1.0, "{}", rep.isk_net);
    assert!(rep.days.iter().all(|d| d.date >= today));
    assert!((s.day_stats(&today).isk_net.unwrap() - 10_000_000.0).abs() < 1.0);
    assert_eq!(s.all_runs(None).len(), 2, "ничего не удалено");
}

/// Вторая копия трюма → «Сегодня» в снимке (оверлей, «Сейчас») обновляется сразу: копию обрабатывает
/// своё соединение с базой (поток буфера обмена), оболочка сбрасывает кэш сводки (`invalidate_today`).
#[test]
fn today_updates_right_after_second_copy() {
    let dir = std::env::temp_dir().join(format!("abyss-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("abyss.db");
    let engine = Engine::open(&db).unwrap();
    let clip = Store::open(&db).unwrap();
    let start = today_utc(12, 0);
    clip.upsert_run(&run("a", start, 18), false).unwrap();
    let price = |_: &[i32]| prices();
    clip.process_cargo_copy(CHAR, "Test Pilot", copy(start - Duration::minutes(3), BEFORE), false, &price).unwrap();
    assert_eq!(engine.snapshot().today.isk_net, None, "до второй копии итога нет");
    clip.process_cargo_copy(CHAR, "Test Pilot", copy(start + Duration::minutes(20), AFTER), false, &price).unwrap();
    engine.invalidate_today();
    let today = engine.snapshot().today;
    assert!((today.isk_net.unwrap() - NET).abs() < 1.0, "{:?}", today.isk_net);
    assert!(today.isk_per_hour.unwrap() > 0.0);
    assert_eq!(today.runs, 1);
    let _ = std::fs::remove_dir_all(&dir);
}
