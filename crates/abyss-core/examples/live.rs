//! Состояние трекера на момент `cut` по логам (история — из базы примера `import`).
//! `cargo run -p abyss-core --example live -- <папка логов EVE> <YYYY-MM-DDTHH:MM:SS> [путь к базе]`
use abyss_core::{source::LogSource, tracker::Tracker, Engine};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("использование: live <папка логов EVE> <YYYY-MM-DDTHH:MM:SS> [путь к базе]");
        std::process::exit(2);
    }
    let dir = args[0].clone();
    let cut = chrono::NaiveDateTime::parse_from_str(&args[1], "%Y-%m-%dT%H:%M:%S").expect("время: YYYY-MM-DDTHH:MM:SS");
    let db = args.get(2).map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("abyss-test.db"));
    // история из базы, собранной примером import
    let e = Engine::open(&db).unwrap();
    let mut tr = Tracker::default();
    tr.load_history(&e.runs(1000, 0, None));
    let mut src = LogSource::new(dir.into());
    let (ev, names) = src.poll().unwrap();
    for (i, n) in names { tr.set_name(i, n); }
    tr.feed(ev.into_iter().filter(|x| x.t <= cut).collect());
    println!("{}", serde_json::to_string_pretty(&tr.snapshot(cut)).unwrap());
}
