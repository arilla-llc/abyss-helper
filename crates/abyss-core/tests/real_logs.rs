//! Реальные логи (папка с Chatlogs/Gamelogs задаётся переменной ABYSS_REAL_LOGS; без неё тест пропускается): одиночные забеги не должны становиться групповыми,
//! а ремонт своих дронов («Imperial Navy Infiltrator* [CORP] [Imperial Navy Infiltrator*]») — признаком группы.

use abyss_core::Engine;
use std::path::Path;

#[test]
fn user_logs_solo_runs_stay_solo() {
    let Ok(dir) = std::env::var("ABYSS_REAL_LOGS") else {
        eprintln!("ABYSS_REAL_LOGS не задана — пропуск");
        return;
    };
    let dir = Path::new(&dir);
    if !dir.join("Gamelogs").is_dir() {
        eprintln!("нет логов пользователя — пропуск");
        return;
    }
    let db = std::env::temp_dir().join(format!("abyss-real-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db);
    let mut e = Engine::open(&db).unwrap();
    e.set_logs_dir(Some(dir.to_path_buf()));
    for _ in 0..3 {
        e.poll().unwrap();
    }
    let runs = e.runs(1000, 0, None);
    assert!(runs.len() > 10, "забегов: {}", runs.len());
    for r in &runs {
        assert!(r.group_id.is_none(), "одиночный забег стал групповым: {} {}", r.started_at, r.char_name);
        let others = r.party.as_ref().map(|p| p.others.clone()).unwrap_or_default();
        assert!(others.is_empty(), "{}: «другие игроки» {:?}", r.started_at, others);
    }
    let with_rep: Vec<&str> = runs.iter().filter(|r| r.party.is_some()).map(|r| r.started_at.as_str()).collect();
    eprintln!("забегов: {}, с признаками группы: {:?}", runs.len(), with_rep);
    let _ = std::fs::remove_file(&db);
}
