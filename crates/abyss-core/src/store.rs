//! Хранилище забегов в SQLite. Забег целиком лежит JSON-ом; ключевые поля — колонками для выборок.

use crate::model::*;
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::path::Path;

pub struct Store {
    pub(crate) db: Connection,
    /// Настройки отчётов: начало учёта, оценка по истории.
    opts: std::cell::RefCell<ReportOpts>,
}

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

/// Локальная дата (часовой пояс компьютера) для времени забега в UTC: `YYYY-MM-DD`.
pub fn local_day(utc_iso: &str) -> String {
    use chrono::{Local, NaiveDateTime, TimeZone};
    match NaiveDateTime::parse_from_str(utc_iso, "%Y-%m-%dT%H:%M:%S") {
        Ok(t) => Local.from_utc_datetime(&t).format("%Y-%m-%d").to_string(),
        Err(_) => utc_iso.get(..10).unwrap_or("").to_string(),
    }
}

/// «По мобам»: в скольких комнатах встречался, средние нейт/урон за комнату (по комнатам с данными
/// журнала — у старых забегов нейта/урона по мобам нет), доля комнат со скрамом, способности по справочнику.
pub fn by_mob(runs: &[RunSummary]) -> Vec<MobRow> {
    #[derive(Default)]
    struct Acc {
        family: String,
        rooms: u32,
        logged: u32,
        neut: f64,
        scram_rooms: u32,
        dmg_in: f64,
        dmg_out: f64,
    }
    let mut m: BTreeMap<String, Acc> = BTreeMap::new();
    for r in runs {
        for room in &r.rooms {
            if room.enemy_stats.is_empty() {
                for n in &room.enemies {
                    let a = m.entry(n.clone()).or_insert_with(|| Acc { family: crate::parse::family_of(n), ..Default::default() });
                    a.rooms += 1;
                }
                continue;
            }
            for e in &room.enemy_stats {
                let a = m.entry(e.name.clone()).or_insert_with(|| Acc { family: e.family.clone(), ..Default::default() });
                a.rooms += 1;
                // данные журнала по мобу есть у забегов этой версии: хоть одно попадание с уроном/нейтом/скрамом
                if e.dmg_in + e.dmg_out + e.neut_gj > 0 || e.scrams > 0 {
                    a.logged += 1;
                    a.neut += e.neut_gj as f64;
                    a.dmg_in += e.dmg_in as f64;
                    a.dmg_out += e.dmg_out as f64;
                    if e.scrams > 0 {
                        a.scram_rooms += 1;
                    }
                }
            }
        }
    }
    let mut v: Vec<MobRow> = m
        .into_iter()
        .filter(|(n, _)| !crate::parse::is_nonship(n))
        .map(|(name, a)| {
            let k = a.logged.max(1) as f64;
            let (neut, din, dout) = (a.neut / k, a.dmg_in / k, a.dmg_out / k);
            MobRow {
                abilities: crate::npc_ref::abilities(&name).iter().map(|s| s.to_string()).collect(),
                name,
                family: a.family,
                rooms: a.rooms,
                rooms_logged: a.logged,
                neut_avg: neut,
                scram_share: if a.logged > 0 { a.scram_rooms as f64 / a.logged as f64 } else { 0.0 },
                dmg_in_avg: din,
                dmg_out_avg: dout,
                danger: din + neut,
            }
        })
        .collect();
    v.sort_by(|a, b| b.danger.total_cmp(&a.danger).then(b.rooms.cmp(&a.rooms)).then(a.name.cmp(&b.name)));
    v
}

/// ISK в час: `net` за `secs` секунд в абиссе.
pub fn per_hour(net: f64, secs: i64) -> Option<f64> {
    (secs > 0).then(|| net * 3600.0 / secs as f64)
}

fn mean(v: &[f64]) -> Option<f64> {
    if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) }
}

fn median(v: &mut Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    Some(if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(path).map_err(e)?;
        Self::init(db)
    }

    pub fn memory() -> Result<Self, String> {
        Self::init(Connection::open_in_memory().map_err(e)?)
    }

    fn init(db: Connection) -> Result<Self, String> {
        // База открыта и потоком опроса логов, и потоком синхронизации ESI — ждём, а не падаем.
        db.busy_timeout(std::time::Duration::from_secs(5)).map_err(e)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS runs (
               id TEXT PRIMARY KEY,
               char_id INTEGER NOT NULL,
               started_at TEXT NOT NULL,
               status TEXT NOT NULL,
               manual INTEGER NOT NULL DEFAULT 0,
               shared INTEGER NOT NULL DEFAULT 0,
               json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS runs_start ON runs(started_at);",
        )
        .map_err(e)?;
        crate::ledger::init(&db)?;
        crate::tier_store::init(&db)?;
        crate::fit::init(&db)?;
        crate::run_loot::init(&db)?;
        crate::cargo::init(&db)?;
        crate::group::init(&db)?;
        crate::supplies::init(&db)?;
        crate::share::init(&db)?;
        let s = Self { db, opts: Default::default() };
        s.migrate_tiers()?;
        s.migrate_loot()?;
        s.migrate_one_burn()?;
        s.migrate_full_copies()?;
        // 0.5.0 (`user_version=5`): почасовые снимки активности систем (вкладка «Системы»)
        crate::systems::migrate(&s.db)?;
        Ok(s)
    }

    /// Настройки отчётов (из `Settings`): начало учёта и оценка по истории.
    pub fn set_opts(&self, o: ReportOpts) {
        *self.opts.borrow_mut() = o;
    }

    pub fn opts(&self) -> ReportOpts {
        self.opts.borrow().clone()
    }

    /// Однократно: привязать уже учтённый лут (ESI) к старым забегам.
    fn migrate_loot(&self) -> Result<(), String> {
        let v: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
        if v >= 2 {
            return Ok(());
        }
        self.recompute_all_run_loot()?;
        self.db.execute_batch("PRAGMA user_version=2").map_err(e)
    }

    /// Однократно (`user_version=3`): у забегов по копиям трюма оставить ровно один сожжённый филамент
    /// (раньше списывалась вся убыль филаментов между копиями, в т.ч. переложенные в станцию) и пересчитать
    /// привязку ESI (один забег — один филамент).
    fn migrate_one_burn(&self) -> Result<(), String> {
        let v: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
        if v >= 3 {
            return Ok(());
        }
        let rows: Vec<(String, String)> = {
            let mut st = self.db.prepare("SELECT run_id, json FROM run_loot WHERE source='clipboard'").map_err(e)?;
            let it = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?;
            it.flatten().collect()
        };
        for (id, j) in rows {
            let Ok(mut l) = serde_json::from_str::<RunLoot>(&j) else { continue };
            if l.burn_esi || (l.burned.len() <= 1 && l.burned.iter().all(|b| b.qty <= 1.0)) {
                continue;
            }
            let hint = self.run_by_id(&id).map(|r| crate::run_loot::BurnHint::of(&r)).unwrap_or_default();
            let labels: Vec<&str> = l.burned.iter().map(|b| b.name.as_str()).collect();
            l.burned = match crate::run_loot::pick_burn(&labels, &hint) {
                Some(i) => {
                    let b = &l.burned[i];
                    vec![RunBurn { name: b.name.clone(), qty: 1.0, isk: if b.qty > 0.0 { b.isk / b.qty } else { b.isk } }]
                }
                None => vec![], // не определился — филамент возьмётся из окна ESI
            };
            l.totals();
            let j = serde_json::to_string(&l).map_err(|x| x.to_string())?;
            self.db.execute("UPDATE run_loot SET json=?2 WHERE run_id=?1", params![id, j]).map_err(e)?;
        }
        self.recompute_all_run_loot()?;
        self.db.execute_batch("PRAGMA user_version=3").map_err(e)
    }

    /// Однократно (`user_version=4`): лут забегов по копиям трюма — по новому правилу (всё, что
    /// прибавилось, кроме расходников; сгорел и выпал такой же филамент — лут +1; расходники — минус).
    /// Копии прежних версий хранили только абисс-предметы, филаменты и расходники: по ним пересчитываются
    /// филаменты и расходники, прочий лут неизвестен — забег помечается `partial`. Цены — из того же
    /// лута забега и кэша цен (`prices`, без сети); без цены — «без цены».
    fn migrate_full_copies(&self) -> Result<(), String> {
        let v: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
        if v >= 4 {
            return Ok(());
        }
        let rows: Vec<(String, i64, String)> = {
            let mut st = self.db.prepare("SELECT run_id, char_id, json FROM run_loot WHERE source='clipboard'").map_err(e)?;
            let it = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(e)?;
            it.flatten().collect()
        };
        let mut copies: std::collections::HashMap<u64, Vec<crate::cargo::CargoCopy>> = Default::default();
        for (id, c, j) in rows {
            let Ok(old) = serde_json::from_str::<RunLoot>(&j) else { continue };
            let (Some(b_at), Some(a_at)) = (old.copy_before.clone(), old.copy_after.clone()) else { continue };
            let cs = copies.entry(c as u64).or_insert_with(|| self.cargo_copies(c as u64, ""));
            let (Some(b), Some(a)) = (cs.iter().find(|x| x.at == b_at), cs.iter().find(|x| x.at == a_at)) else { continue };
            let Some(run) = self.run_by_id(&id) else { continue };
            // цены: из прежнего лута забега, иначе последняя цена из кэша
            let mut price: std::collections::HashMap<i32, f64> = Default::default();
            for i in old.items.iter().filter(|i| i.qty > 0.0) {
                if let Some(v) = i.isk {
                    price.insert(i.type_id, v / i.qty);
                }
            }
            for bn in old.burned.iter().filter(|x| x.qty > 0.0) {
                for x in b.items.iter().chain(a.items.iter()).filter(|x| x.class == "filament" && crate::run_loot::burn_label(&x.name) == bn.name) {
                    price.insert(x.type_id, bn.isk / bn.qty);
                }
            }
            for t in crate::cargo::price_ids(b, a) {
                if let std::collections::hash_map::Entry::Vacant(v) = price.entry(t) {
                    if let Ok(p) = self.db.query_row("SELECT price FROM prices WHERE type_id=?1 ORDER BY day DESC LIMIT 1", [t], |r| r.get::<_, f64>(0)) {
                        v.insert(p);
                    }
                }
            }
            let used = if b.consumables && a.consumables { self.run_consumables_of(&id) } else { None };
            let mut l = crate::cargo::run_loot_of(b, a, &price, &crate::run_loot::BurnHint::of(&run), used.as_deref(), None);
            // старая копия: лут с непосчитанными предметами (например, филаментом) всё равно не меньше прежнего
            if l.partial && l.isk_loot + 0.5 < old.isk_loot {
                continue;
            }
            l.totals();
            let j = serde_json::to_string(&l).map_err(|x| x.to_string())?;
            self.db.execute("UPDATE run_loot SET json=?2 WHERE run_id=?1", params![id, j]).map_err(e)?;
        }
        self.recompute_all_run_loot()?;
        self.db.execute_batch("PRAGMA user_version=4").map_err(e)
    }

    /// Вставить или обновить забег. Забег, поправленный вручную, автоматикой не перезаписываем.
    /// Пометку `lost` (по killmail), корабль (из ESI) и ручной тир повторный разбор логов не затирает;
    /// тир из ESI уступает только ручному.
    pub fn upsert_run(&self, r: &RunSummary, manual: bool) -> Result<(), String> {
        let old: Option<(i64, String)> = self
            .db
            .query_row("SELECT manual, json FROM runs WHERE id=?1", [&r.id], |row| Ok((row.get(0)?, row.get(1)?)))
            .ok();
        if matches!(old, Some((1, _))) && !manual {
            return Ok(());
        }
        let mut r = r.clone();
        if let Some(prev) = old.and_then(|(_, j)| serde_json::from_str::<RunSummary>(&j).ok()) {
            if prev.status == "lost" {
                r.status = prev.status.clone();
            }
            if r.ship_type_id.is_none() {
                r.ship_type_id = prev.ship_type_id;
                r.ship_name = prev.ship_name.clone();
            }
            // фит (ESI) повторный разбор логов не затирает; досохранённый после синхронизации главнее
            if crate::fit::rank(&prev) > crate::fit::rank(&r) {
                r.ship_item_id = prev.ship_item_id;
                r.fit_hash = prev.fit_hash.clone();
                r.fit_stale = prev.fit_stale;
            }
            let (pr, nr) = (crate::tiers::source_rank(prev.tier_source.as_deref()), crate::tiers::source_rank(r.tier_source.as_deref()));
            // сохранённый тир повторный разбор логов не затирает, если он достовернее (трюм > ESI > Овермайнд >
            // вручную) или так же достоверен, но с известным филаментом (ручная правка, уточнённая погода)
            let manual = crate::tiers::source_rank(Some(crate::tiers::SOURCE_MANUAL));
            let same_keep = pr == nr && (pr == manual || (prev.tier == r.tier && prev.filament.is_some() && r.filament.is_none()));
            if pr > nr || same_keep {
                let w = prev.filament.is_some().then_some(prev.weather).flatten();
                r.apply_tier(prev.tier, prev.tier_source.as_deref(), w.as_deref());
            } else if pr == manual && r.tier_source.as_deref() == Some(crate::tiers::SOURCE_OVERMIND) && prev.tier == r.tier && prev.filament.is_some() {
                // Овермайнд подтвердил ручной тир — погода из выбора остаётся
                let w = prev.weather.clone();
                r.apply_tier(r.tier, Some(crate::tiers::SOURCE_OVERMIND), w.as_deref());
            }
            if r.tier_source.as_deref() != Some(crate::tiers::SOURCE_MANUAL) {
                r.filament_candidates = prev.filament_candidates;
            }
            // группа, выбор «делить/свой», ответ «сколько делили» и признаки из ESI повторный разбор не теряет
            if r.group_id.is_none() {
                r.group_id = prev.group_id.clone();
            }
            if r.group_split.is_none() {
                r.group_split = prev.group_split.clone();
            }
            if r.entry_system.is_none() {
                r.entry_system = prev.entry_system.clone();
            }
            r.party = match (r.party.take(), prev.party) {
                (Some(mut a), Some(b)) => {
                    a.size = b.size.or(a.size);
                    a.merge(&b);
                    Some(a)
                }
                (a, b) => a.or(b),
            };
        }
        r.group = None;
        r.loot = None;
        let json = serde_json::to_string(&r).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT INTO runs(id,char_id,started_at,status,manual,json) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(id) DO UPDATE SET status=excluded.status, manual=excluded.manual, json=excluded.json",
                params![r.id, r.char_id as i64, r.started_at, r.status, manual as i64, json],
            )
            .map_err(e)?;
        // окно сожжённых филаментов (ESI), если забег в него попал
        self.reapply_window_for(r.char_id, &r.started_at)
    }

    fn query(&self, sql: &str, p: &[&dyn rusqlite::ToSql]) -> Vec<RunSummary> {
        let Ok(mut st) = self.db.prepare(sql) else { return vec![] };
        let rows = st.query_map(p, |row| row.get::<_, String>(0));
        match rows {
            Ok(it) => it.flatten().filter_map(|j| serde_json::from_str(&j).ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub fn all_runs(&self, char_id: Option<u64>) -> Vec<RunSummary> {
        match char_id {
            Some(c) => self.query("SELECT json FROM runs WHERE char_id=?1 ORDER BY started_at", &[&(c as i64)]),
            None => self.query("SELECT json FROM runs ORDER BY started_at", &[]),
        }
    }

    pub fn runs(&self, limit: u32, offset: u32, char_id: Option<u64>) -> Vec<RunSummary> {
        self.runs_tier(limit, offset, char_id, None)
    }

    /// Забеги (новые сверху); `tier` — только этого тира.
    pub fn runs_tier(&self, limit: u32, offset: u32, char_id: Option<u64>, tier: Option<u8>) -> Vec<RunSummary> {
        if let Some(t) = tier {
            let mut v = self.all_runs(char_id);
            v.retain(|r| r.tier == Some(t));
            v.reverse();
            return v.into_iter().skip(offset as usize).take(limit as usize).collect();
        }
        match char_id {
            Some(c) => self.query(
                "SELECT json FROM runs WHERE char_id=?1 ORDER BY started_at DESC LIMIT ?2 OFFSET ?3",
                &[&(c as i64), &limit, &offset],
            ),
            None => self.query("SELECT json FROM runs ORDER BY started_at DESC LIMIT ?1 OFFSET ?2", &[&limit, &offset]),
        }
    }

    /// Сводка за локальный день `YYYY-MM-DD`.
    pub fn day_stats(&self, date: &str) -> DayStats {
        // берём с запасом ±1 день по UTC и фильтруем по локальной дате
        let all: Vec<RunSummary> = self
            .query("SELECT json FROM runs ORDER BY started_at DESC LIMIT 500", &[])
            .into_iter()
            .filter(|r| local_day(&r.started_at) == date)
            .collect();
        // группа своих окон — один забег (время от первого входа до последнего выхода)
        let runs = Store::collapse_groups(all.clone());
        let done: Vec<f64> = runs.iter().filter(|r| r.status == "completed").map(|r| r.duration_s as f64).collect();
        let mut d = DayStats {
            date: date.to_string(),
            runs: runs.len() as u32,
            completed: done.len() as u32,
            avg_s: mean(&done),
            best_s: done.iter().map(|x| *x as i64).min(),
            total_s: runs.iter().map(|r| r.duration_s).sum(),
            ..Default::default()
        };
        // «Заработано» за день (до подключения — оценка по времени в абиссе) и его разбивка
        let rep = self.profit_report(None, crate::report::ProfitQuery::earned(None));
        // лут по копиям трюма учитывается сразу, даже без ESI
        let has = rep.has_data || !self.clipboard_pending(None).is_empty();
        let day = if has { rep.days.iter().find(|x| x.date == date && (rep.has_data || x.isk_in != 0.0 || x.isk_out != 0.0)) } else { None };
        let runs = all;
        if let Some(p) = day {
            d.isk_in = Some(p.isk_in);
            d.isk_out = Some(p.isk_out);
            d.isk_net = Some(p.isk_net);
            let mut runs = runs;
            self.attach_loot(&mut runs);
            let det = self.day_detail(p, &runs);
            // ISK/ч — только по точному учёту (без оценки по истории), время — забегов с известным лутом
            let acc = self.accounted();
            let acc_s: i64 = Store::collapse_groups(runs.clone()).iter().filter(|r| acc.has(r)).map(|r| r.duration_s).sum();
            d.isk_per_hour = per_hour(det.exact_net, acc_s);
            d.detail = Some(det);
        } else if rep.has_data {
            let mut runs = runs;
            self.attach_loot(&mut runs);
            if runs.iter().any(|r| r.loot.is_some()) {
                let empty = ProfitDay {
                    date: date.into(), isk_in: 0.0, isk_out: 0.0, isk_net: 0.0, runs: 0, run_time_s: 0, isk_per_hour: None,
                    mutated: 0, items: vec![], history_share: 0.0, source: "exact".into(), breakdown: Default::default(), exact_net: 0.0,
                };
                d.detail = Some(self.day_detail(&empty, &runs));
                d.isk_in = Some(0.0);
                d.isk_out = Some(0.0);
                d.isk_net = Some(0.0);
            }
        }
        d
    }

    /// Разбивка дня: точный учёт по предметам, оценка по истории, привязано к забегам / нет.
    fn day_detail(&self, p: &ProfitDay, runs: &[RunSummary]) -> DayDetail {
        let part = |kind: &str, src: &[&str]| -> f64 {
            p.items.iter().filter(|i| i.kind == kind).flat_map(|i| i.parts.iter()).filter(|x| src.contains(&x.source.as_str())).filter_map(|x| x.isk).sum()
        };
        // точный учёт + лут по копиям трюма, который ESI ещё не подтвердил
        let loot = part("loot", &["exact", "clipboard"]);
        let burned = part("burn", &["exact", "clipboard"]);
        let supplies = part("supply", &["clipboard"]);
        let clipboard_loot = part("loot", &["clipboard"]);
        let clipboard = clipboard_loot - part("burn", &["clipboard"]);
        let shared = p.breakdown.shared;
        let estimate = p.isk_net - (loot - burned - supplies) - shared;
        let est_stock = p.breakdown.stock;
        let est_burned = (p.breakdown.burned - burned).max(0.0);
        let mut items: Vec<ProfitItem> = p
            .items
            .iter()
            .filter(|i| i.parts.iter().any(|x| x.source == "exact" || x.source == "clipboard"))
            .cloned()
            .collect();
        items.sort_by(|a, b| (a.kind == "burn").cmp(&(b.kind == "burn")).then(b.isk.unwrap_or(0.0).total_cmp(&a.isk.unwrap_or(0.0))));
        let att: Vec<&RunLoot> = runs.iter().filter_map(|r| r.loot.as_ref()).filter(|l| l.attribution != "pending").collect();
        let attributed: f64 = att.iter().map(|l| l.isk_net).sum();
        let ids: Vec<u64> = runs.iter().map(|r| r.char_id).collect();
        let chars: Vec<u64> = self.snapshot_chars();
        DayDetail {
            loot,
            burned,
            estimate: if estimate.abs() < 0.5 { 0.0 } else { estimate },
            estimate_sold: if estimate.abs() < 0.5 { 0.0 } else { estimate + est_burned - est_stock },
            estimate_stock: if estimate.abs() < 0.5 { 0.0 } else { est_stock },
            estimate_burned: if estimate.abs() < 0.5 { 0.0 } else { est_burned },
            items,
            attributed,
            attributed_runs: att.iter().filter(|l| l.isk_loot != 0.0 || l.isk_burned != 0.0).count() as u32,
            unattributed: (loot - burned - supplies) - attributed,
            pending_runs: runs.iter().filter(|r| r.loot.as_ref().is_some_and(|l| l.attribution == "pending")).count() as u32,
            baseline_at: self.all_ids("esi_history").into_iter().filter_map(|c| self.history_info(c)).map(|h| h.baseline_at).filter(|b| local_day(b).as_str() >= p.date.as_str()).min(),
            snapshot_at: chars.iter().chain(ids.iter()).filter_map(|c| self.snapshot_at(*c)).max(),
            clipboard: if clipboard.abs() < 0.5 { 0.0 } else { clipboard },
            clipboard_loot: if clipboard_loot.abs() < 0.5 { 0.0 } else { clipboard_loot },
            clipboard_runs: runs.iter().filter(|r| r.loot.as_ref().is_some_and(|l| l.attribution == "clipboard" && !(l.unconfirmed.is_empty() && l.unconfirmed_burned.is_empty()))).count() as u32,
            share_adjust: if shared.abs() < 0.5 { 0.0 } else { shared },
            supplies,
            exact_net: p.isk_net - if estimate.abs() < 0.5 { 0.0 } else { estimate },
        }
    }

    pub fn stats(&self, char_id: Option<u64>, days: Option<u32>) -> Stats {
        self.stats_tier(char_id, days, None)
    }

    /// Статистика; `tier` — только забеги этого тира (ISK за день — его доля по времени).
    pub fn stats_tier(&self, char_id: Option<u64>, days: Option<u32>, tier: Option<u8>) -> Stats {
        let mut runs = self.all_runs(char_id);
        if let Some(d) = days {
            let from = (chrono::Local::now() - chrono::Duration::days(d as i64)).format("%Y-%m-%d").to_string();
            runs.retain(|r| local_day(&r.started_at) >= from);
        }
        // «начало учёта»: забеги раньше в статистику не входят (не удаляются)
        if let Some(f) = self.opts().stats_from {
            runs.retain(|r| local_day(&r.started_at) >= f);
        }
        // расход зарядов — по каждому окну отдельно (до схлопывания группы), с фильтром тира
        let by_consumable = {
            let rs: Vec<RunSummary> = runs.iter().filter(|r| tier.is_none() || r.tier == tier).cloned().collect();
            crate::supplies::use_stats(&rs, &self.run_consumables(), false)
        };
        // группа своих окон — один забег
        let mut runs = Store::collapse_groups(runs);
        // доля дневного профита («Заработано», ESI) каждого забега — пропорционально времени в абиссе
        let profit = self.profit_by_day(char_id, "");
        let mut day_time: BTreeMap<String, i64> = BTreeMap::new();
        for r in &runs {
            *day_time.entry(local_day(&r.started_at)).or_default() += r.duration_s;
        }
        let share = |r: &RunSummary| -> Option<f64> {
            let d = local_day(&r.started_at);
            let p = profit.get(&d)?;
            let total = *day_time.get(&d)?;
            (total > 0).then(|| p.net() * r.duration_s as f64 / total as f64)
        };
        // ISK/ч — только точный учёт: дни, целиком оценённые «до подключения», и забеги без известного лута
        // (до подключения ESI, без копий трюма) не входят — ни ISK, ни время
        let acc = self.accounted();
        let mut acc_time: BTreeMap<String, i64> = BTreeMap::new();
        for r in runs.iter().filter(|r| acc.has(r)) {
            *acc_time.entry(local_day(&r.started_at)).or_default() += r.duration_s;
        }
        let exact_share = |r: &RunSummary| -> Option<f64> {
            if !acc.has(r) {
                return None;
            }
            let d = local_day(&r.started_at);
            let p = profit.get(&d)?;
            let total = *acc_time.get(&d)?;
            let only_estimate = p.estimate.abs() >= 0.5 && p.exact().abs() < 0.5;
            (total > 0 && !only_estimate).then(|| p.exact() * r.duration_s as f64 / total as f64)
        };
        let by_tier = {
            let mut bt: BTreeMap<(Option<u8>, Option<String>), (u32, Vec<f64>, f64, i64)> = BTreeMap::new();
            for r in &runs {
                let x = bt.entry((r.tier, r.weather.clone())).or_default();
                x.0 += 1;
                if r.status == "completed" {
                    x.1.push(r.duration_s as f64);
                }
                if let Some(isk) = exact_share(r) {
                    x.2 += isk;
                    x.3 += r.duration_s;
                }
            }
            let mut v: Vec<TierRow> = bt
                .into_iter()
                .map(|((tier, weather), (n, d, isk, secs))| TierRow { tier, weather, runs: n, avg_s: mean(&d), isk_per_hour: per_hour(isk, secs) })
                .collect();
            // известные тиры по убыванию, неизвестный — в конце
            v.sort_by(|a, b| b.tier.is_some().cmp(&a.tier.is_some()).then(b.tier.cmp(&a.tier)).then(b.runs.cmp(&a.runs)));
            v
        };
        let tier_isk: Option<BTreeMap<String, f64>> = tier.map(|t| {
            let mut m = BTreeMap::new();
            for r in runs.iter().filter(|r| r.tier == Some(t)) {
                if let Some(i) = share(r) {
                    *m.entry(local_day(&r.started_at)).or_default() += i;
                }
            }
            m
        });
        if let Some(t) = tier {
            runs.retain(|r| r.tier == Some(t));
        }
        let by_fit = self.by_fit(&runs, &exact_share);
        let done: Vec<&RunSummary> = runs.iter().filter(|r| r.status == "completed").collect();
        let mut durs: Vec<f64> = done.iter().map(|r| r.duration_s as f64).collect();

        let mut room_avg = [None, None, None];
        for (i, slot) in room_avg.iter_mut().enumerate() {
            let v: Vec<f64> = done.iter().filter_map(|r| r.rooms.get(i)).map(|x| x.duration_s as f64).collect();
            *slot = mean(&v);
        }

        let mut sp: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        for r in runs.iter().filter(|r| r.status == "completed" || r.status == "single_room") {
            for room in &r.rooms {
                sp.entry(room.spawn.clone()).or_default().push(room.duration_s);
            }
        }
        let mut by_spawn: Vec<SpawnStat> = sp
            .into_iter()
            .map(|(s, v)| SpawnStat {
                spawn: s,
                rooms: v.len() as u32,
                avg_s: v.iter().sum::<i64>() as f64 / v.len() as f64,
                max_s: *v.iter().max().unwrap(),
            })
            .collect();
        by_spawn.sort_by(|a, b| b.avg_s.total_cmp(&a.avg_s));

        let mut bd: BTreeMap<String, (u32, Vec<f64>, Option<f64>)> = BTreeMap::new();
        for r in &runs {
            let x = bd.entry(local_day(&r.started_at)).or_default();
            x.0 += 1;
            if r.status == "completed" {
                x.1.push(r.duration_s as f64);
            }
            if let Some(i) = r.loot_isk {
                x.2 = Some(x.2.unwrap_or(0.0) + i);
            }
        }
        // ISK за день — из учёта лута по ESI, если он есть; иначе сумма loot_isk забегов
        let by_day = bd
            .into_iter()
            .map(|(d, (n, v, isk))| {
                let esi = match &tier_isk {
                    Some(m) => m.get(&d).copied(),
                    None => profit.get(&d).map(|p| p.net()),
                };
                let isk = esi.or(isk);
                DayRow { date: d, runs: n, avg_s: mean(&v), isk }
            })
            .collect();

        let mut bs: BTreeMap<String, (u32, Vec<f64>)> = BTreeMap::new();
        for r in &runs {
            let x = bs.entry(r.ship_name.clone().unwrap_or_else(|| "Неизвестно".into())).or_default();
            x.0 += 1;
            if r.status == "completed" {
                x.1.push(r.duration_s as f64);
            }
        }
        let mut by_ship: Vec<ShipRow> = bs
            .into_iter()
            .map(|(ship, (n, v))| ShipRow { ship, runs: n, avg_s: mean(&v), best_s: v.iter().map(|x| *x as i64).min() })
            .collect();
        by_ship.sort_by(|a, b| b.runs.cmp(&a.runs).then(a.ship.cmp(&b.ship)));

        let mut bw: BTreeMap<(String, Option<u8>), (u32, Vec<f64>)> = BTreeMap::new();
        for r in &runs {
            let k = (r.weather.clone().unwrap_or_else(|| "Неизвестно".into()), r.weather_level);
            let x = bw.entry(k).or_default();
            x.0 += 1;
            if r.status == "completed" {
                x.1.push(r.duration_s as f64);
            }
        }
        let by_weather = bw
            .into_iter()
            .map(|((w, l), (n, v))| WeatherRow { weather: w, level: l, runs: n, avg_s: mean(&v) })
            .collect();

        Stats {
            total_runs: runs.len() as u32,
            avg_s: mean(&durs),
            median_s: median(&mut durs),
            best_s: done.iter().map(|r| r.duration_s).min(),
            room_avg_s: room_avg,
            by_spawn,
            by_day,
            by_weather,
            by_ship,
            by_tier,
            by_fit,
            by_mob: by_mob(&runs),
            by_consumable,
        }
    }

    /// «По фитам»: забеги с известным фитом; ISK/ч — доля дневного профита по времени (как `by_tier`).
    /// Отличия — от самого частого фита того же корабля.
    fn by_fit(&self, runs: &[RunSummary], share: &dyn Fn(&RunSummary) -> Option<f64>) -> Vec<FitRow> {
        let mut m: BTreeMap<String, (Option<i32>, String, u32, Vec<f64>, f64, i64)> = BTreeMap::new();
        for r in runs {
            let Some(h) = &r.fit_hash else { continue };
            let x = m.entry(h.clone()).or_insert_with(|| (r.ship_type_id, r.ship_name.clone().unwrap_or_else(|| "Неизвестно".into()), 0, vec![], 0.0, 0));
            x.2 += 1;
            if r.status == "completed" {
                x.3.push(r.duration_s as f64);
            }
            if let Some(isk) = share(r) {
                x.4 += isk;
                x.5 += r.duration_s;
            }
        }
        let mut rows: Vec<FitRow> = m
            .into_iter()
            .map(|(h, (ty, ship, n, d, isk, secs))| FitRow {
                ship,
                ship_type_id: ty,
                fit_hash: h,
                runs: n,
                avg_s: mean(&d),
                best_s: d.iter().map(|x| *x as i64).min(),
                isk_per_hour: per_hour(isk, secs),
                diff: None,
            })
            .collect();
        // корабли по числу забегов, внутри — фиты по числу забегов
        let mut ship_runs: BTreeMap<String, u32> = BTreeMap::new();
        for r in &rows {
            *ship_runs.entry(r.ship.clone()).or_default() += r.runs;
        }
        rows.sort_by(|a, b| ship_runs[&b.ship].cmp(&ship_runs[&a.ship]).then(a.ship.cmp(&b.ship)).then(b.runs.cmp(&a.runs)).then(a.fit_hash.cmp(&b.fit_hash)));
        let mut base: Option<(String, Option<crate::Fit>)> = None;
        for r in rows.iter_mut() {
            match &base {
                Some((ship, Some(f0))) if *ship == r.ship => {
                    if let Some(f) = self.fit(&r.fit_hash) {
                        r.diff = crate::fit::diff(f0, &f, 4);
                    }
                }
                Some((ship, None)) if *ship == r.ship => {}
                _ => base = Some((r.ship.clone(), self.fit(&r.fit_hash))),
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Миграция 4: забег по копиям прежней версии (только абисс-классы + расходники) пересчитан по новому
    /// правилу: сгорел и выпал такой же филамент — лут +1, расходники — минус; прочий лут неизвестен — `partial`.
    #[test]
    fn migration_recomputes_old_clipboard_runs() {
        use crate::cargo::{CargoCopy, CopyItem};
        let s = Store::memory().unwrap();
        let mut r: RunSummary = serde_json::from_value(serde_json::json!({
            "id": "a", "char_id": 1, "char_name": "x", "started_at": "2026-12-05T10:00:00", "ended_at": "2026-12-05T10:18:00",
            "duration_s": 1080, "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap();
        r.apply_tier(Some(5), Some(crate::tiers::SOURCE_MANUAL), Some("Electrical"));
        s.upsert_run(&r, false).unwrap();
        let it = |t: i32, n: &str, c: &str, q: i64| CopyItem { type_id: t, name: n.into(), class: c.into(), qty: q };
        // копии 0.1.0: consumables = true, full = false
        let b = CargoCopy { at: "2026-12-05T09:58:00".into(), items: vec![it(48121, "Triglavian Survey Database", "loot", 100), it(56133, "Chaotic Electrical Filament", "filament", 2), it(62290, "BlastShot Condenser Pack M", "charge", 900)], lines: 3, consumables: true, full: false };
        let a = CargoCopy { at: "2026-12-05T10:20:00".into(), items: vec![it(48121, "Triglavian Survey Database", "loot", 300), it(56133, "Chaotic Electrical Filament", "filament", 2), it(62290, "BlastShot Condenser Pack M", "charge", 600)], lines: 3, consumables: true, full: false };
        s.save_cargo_copy(1, &b).unwrap();
        s.save_cargo_copy(1, &a).unwrap();
        s.save_run_consumables(1, "a", &[Consumable { type_id: 62290, name: "BlastShot Condenser Pack M".into(), kind: "charge".into(), qty: 300 }]).unwrap();
        s.db.execute("INSERT INTO prices(type_id,day,price,source) VALUES(62290,'2026-12-05',1000,'jita_buy')", []).unwrap();
        // как считала 0.1.0: Electrical 2 → 2 — «филамент не сожжён», лут только TSD
        let mut old = RunLoot { attribution: "clipboard".into(), runs_in_window: 1, copy_before: Some(b.at.clone()), copy_after: Some(a.at.clone()), ..Default::default() };
        old.items.push(RunLootItem { type_id: 48121, name: "Triglavian Survey Database".into(), qty: 200.0, isk: Some(20_000_000.0), mutated: false });
        old.burned.push(RunBurn { name: "Chaotic Electrical".into(), qty: 1.0, isk: 25_000_000.0 });
        old.totals();
        s.save_clipboard_loot(1, "a", &old).unwrap();
        s.db.execute_batch("PRAGMA user_version=3").unwrap();
        s.migrate_full_copies().unwrap();
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert!(l.partial);
        assert_eq!(l.items.iter().find(|i| i.type_id == 56133).map(|i| i.isk), Some(Some(25_000_000.0)), "выпал такой же филамент");
        assert_eq!((l.isk_loot, l.isk_burned, l.isk_supplies), (45_000_000.0, 25_000_000.0, 300_000.0));
        let ver: i64 = s.db.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(ver, 4);
    }

    #[test]
    fn migration_keeps_one_burned_filament() {
        let s = Store::memory().unwrap();
        let mut r: RunSummary = serde_json::from_value(serde_json::json!({
            "id": "a", "char_id": 1, "char_name": "x", "started_at": "2026-12-05T10:00:00", "ended_at": "2026-12-05T10:18:00",
            "duration_s": 1080, "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap();
        r.apply_tier(Some(5), Some(crate::tiers::SOURCE_MANUAL), Some("Electrical"));
        s.upsert_run(&r, false).unwrap();
        let mut l = RunLoot { attribution: "clipboard".into(), runs_in_window: 1, ..Default::default() };
        for (n, isk) in [("Chaotic Dark", 20.0), ("Chaotic Firestorm", 22.0), ("Chaotic Electrical", 50.0)] {
            l.burned.push(RunBurn { name: n.into(), qty: if isk == 50.0 { 2.0 } else { 1.0 }, isk });
        }
        l.totals();
        s.save_clipboard_loot(1, "a", &l).unwrap();
        s.db.execute_batch("PRAGMA user_version=2").unwrap();
        s.migrate_one_burn().unwrap();
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert_eq!(l.burned, vec![RunBurn { name: "Chaotic Electrical".into(), qty: 1.0, isk: 25.0 }]);
        assert_eq!(l.isk_burned, 25.0);
        let ver: i64 = s.db.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(ver, 3);
    }
}
