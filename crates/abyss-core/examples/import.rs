//! Импорт логов EVE в тестовую базу и печать забегов.
//! `cargo run -p abyss-core --example import -- <папка логов EVE> [путь к базе]`
//! (база по умолчанию — `abyss-test.db` во временной папке ОС).
use abyss_core::Engine;
fn main() {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next() else {
        eprintln!("использование: import <папка логов EVE> [путь к базе]");
        std::process::exit(2);
    };
    let db = args.next().map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("abyss-test.db"));
    let mut e = Engine::open(&db).unwrap();
    e.set_logs_dir(Some(dir.into()));
    let t = std::time::Instant::now();
    e.poll().unwrap();
    eprintln!("poll {:?}", t.elapsed());
    for r in e.runs(100, 0, None).iter().rev() {
        let rooms: Vec<String> = r.rooms.iter().map(|x| format!("{}:{:02} {}", x.duration_s/60, x.duration_s%60, x.spawn)).collect();
        let tier = r.tier.map(|t| format!("T{t}({})", r.tier_source.as_deref().unwrap_or("?"))).unwrap_or_else(|| "T?".into());
        println!("{} {:>2}:{:02} {:<11} {:<13} {:?}{:?} | {}", &r.started_at[5..16], r.duration_s/60, r.duration_s%60, r.status, tier, r.weather.as_deref().unwrap_or("-"), r.weather_level, rooms.join(" | "));
    }
    // тиры по дням
    let mut days: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for r in e.runs(1000, 0, None).iter().rev() {
        days.entry(r.started_at[..10].to_string()).or_default().push(r.tier.map(|t| format!("T{t}")).unwrap_or_else(|| "?".into()));
    }
    for (d, v) in &days {
        println!("{d}: {}", v.join(" "));
    }
    println!("{}", serde_json::to_string_pretty(&e.stats(None, None)).unwrap());
    println!("{}", serde_json::to_string(&e.snapshot()).unwrap());
}
