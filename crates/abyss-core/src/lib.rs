//! Ядро трекера абисса. Публичный API — `Engine`.
//! Время в логах EVE — UTC (EVE time), поэтому «сейчас» берём как UTC.

pub mod cargo;
pub mod esi;
pub mod fit;
pub mod group;
mod ledger;
pub mod model;
pub mod multibox;
pub mod npc_ref;
pub mod parse;
pub mod price;
pub mod profit;
mod report;
pub mod rooms_ref;
pub mod run_loot;
pub mod share;
pub mod source;
pub mod store;
pub mod supplies;
pub mod systems;
pub mod tier_store;
pub mod tiers;
pub mod tracker;

pub use model::*;
pub use report::ProfitQuery;

use std::path::{Path, PathBuf};

/// Вопросы оверлея о делёжке лута — по забегам, закончившимся за последние столько минут.
const ASK_WINDOW_MIN: i64 = 30;

pub struct Engine {
    store: store::Store,
    source: Option<source::LogSource>,
    tracker: tracker::Tracker,
    logs_dir: Option<PathBuf>,
    /// Когда последний раз перечитывали филаменты в ассетах (для быстрого выбора).
    assets_at: Option<std::time::Instant>,
    /// Сводка «Сегодня» дорогая (разбор забегов и профита) — кэшируем на несколько секунд.
    today: std::cell::RefCell<Option<(String, std::time::Instant, DayStats)>>,
    /// «Готов к заходу?» по персонажам (статистика расхода по всем забегам) — тоже с кэшем на 10 с.
    ready: std::cell::RefCell<std::collections::HashMap<u64, (String, std::time::Instant, Readiness)>>,
}

/// За сколько дней при запуске перепроверять тир забегов по копиям трюма.
const REPAIR_DAYS: i64 = 30;

impl Engine {
    /// Открыть базу (создаётся при отсутствии).
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let store = store::Store::open(db_path)?;
        // 0.6.5: тир по убыли филамента в трюме (новый тип филамента раньше не узнавался) и тир группы по
        // сожжённому филаменту — на все её окна, поверх ручного/«сейчас жгу»; изменённые забеги уйдут на сервер заново
        let now = chrono::Utc::now();
        let since = (now - chrono::Duration::days(REPAIR_DAYS)).format("%Y-%m-%dT%H:%M:%S").to_string();
        match store.repair_cargo_tiers(&since) {
            Ok(ids) => {
                if let Err(e) = store.share_touch(&ids, now.timestamp()) {
                    eprintln!("тир по трюму: {e}");
                }
            }
            Err(e) => eprintln!("тир по трюму: {e}"),
        }
        if let Err(e) = store.repair_group_tiers(now.timestamp()) {
            eprintln!("тир групп: {e}");
        }
        let mut tracker = tracker::Tracker::default();
        tracker.load_history(&store.all_runs(None));
        Ok(Self { store, source: None, tracker, logs_dir: None, assets_at: None, today: Default::default(), ready: Default::default() })
    }

    /// Папка логов по умолчанию: `Documents\EVE\logs`.
    pub fn default_logs_dir() -> Option<PathBuf> {
        source::default_logs_dir()
    }

    pub fn logs_dir(&self) -> Option<PathBuf> {
        self.logs_dir.clone()
    }

    /// Сменить папку логов. Старые логи из неё импортируются при следующем `poll`.
    pub fn set_logs_dir(&mut self, dir: Option<PathBuf>) {
        let dir = dir.map(source::normalize_logs_dir);
        self.logs_dir = dir.clone();
        self.source = dir.map(source::LogSource::new);
        self.tracker.reset_live();
    }

    /// Прочитать новые строки логов и обновить состояние. Вызывать раз в ~0.5–1 с.
    pub fn poll(&mut self) -> Result<(), String> {
        let Some(src) = self.source.as_mut() else { return Ok(()) };
        let (events, names) = src.poll()?;
        for (id, n) in names {
            self.tracker.set_name(id, n);
        }
        for (id, t) in src.presence() {
            self.tracker.touch(id, t);
        }
        let finished = self.tracker.feed(events);
        self.refresh_asset_filaments();
        if !finished.is_empty() {
            self.invalidate_today();
            for f in &finished {
                self.store.upsert_run(&f.run, f.manual)?;
            }
            // свои окна, вошедшие почти одновременно, — одна группа
            for f in &finished {
                self.store.regroup(&f.run)?;
            }
            // историю пересчитываем из базы: при перезапуске логи читаются заново и не должны задваиваться
            self.tracker.load_history(&self.store.all_runs(None));
        }
        Ok(())
    }

    /// Настройки отчётов из `Settings`: «начало учёта» и оценка по истории продаж.
    pub fn set_report_opts(&self, o: ReportOpts) {
        self.store.set_opts(o);
        self.invalidate_today();
    }

    /// Сбросить кэш «Сегодня»: копия трюма посчитала лут забега, прошла синхронизация ESI и т.п.
    /// (база общая с потоками ESI/буфера — следующий снимок пересчитает сводку).
    pub fn invalidate_today(&self) {
        self.today.borrow_mut().take();
        self.ready.borrow_mut().clear();
    }

    /// «Готов к заходу?» персонажа с кэшем на 10 с (ключ — последний забег и «сейчас жгу»).
    fn readiness(&self, char_id: u64, last: Option<&RunSummary>) -> Readiness {
        let fil = self.tracker.current_filament();
        let key = format!("{:?}|{:?}", last.map(|r| (&r.id, &r.fit_hash, r.tier)), fil);
        if let Some((k, at, v)) = self.ready.borrow().get(&char_id) {
            if *k == key && at.elapsed() < std::time::Duration::from_secs(10) {
                return v.clone();
            }
        }
        let v = self.store.readiness(char_id, last, fil);
        self.ready.borrow_mut().insert(char_id, (key, std::time::Instant::now(), v.clone()));
        v
    }

    /// Сводка за сегодня с кэшем на 10 с (сбрасывается, когда завершился забег).
    fn today_stats(&self) -> DayStats {
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        if let Some((d, at, v)) = self.today.borrow().as_ref() {
            if *d == date && at.elapsed() < std::time::Duration::from_secs(10) {
                return v.clone();
            }
        }
        let v = self.store.day_stats(&date);
        *self.today.borrow_mut() = Some((date, std::time::Instant::now(), v.clone()));
        v
    }

    /// Клиент EVE запущен: хоть один персонаж писал в логи за последние `within_min` минут
    /// (время логов — UTC, сравниваем с UTC). Нужен, чтобы не читать буфер обмена, когда игра закрыта.
    pub fn eve_active(&self, within_min: i64) -> bool {
        let now = tracker::now_utc();
        self.source
            .as_ref()
            .map(|s| s.presence().any(|(_, t)| (now - t).num_minutes() < within_min))
            .unwrap_or(false)
    }

    /// Мультибокс: персонажи из логов (id, имя) и их бой «сейчас» — без запросов к базе (для частого опроса).
    pub fn combat_now(&self) -> Vec<(u64, String, Option<multibox::CharCombat>)> {
        self.tracker.combat_now(tracker::now_utc())
    }

    /// Когда клиент каждого персонажа последний раз писал логи (UTC).
    pub fn chars_last_seen(&self) -> Vec<(u64, chrono::NaiveDateTime)> {
        self.tracker.last_seen()
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut s = self.tracker.snapshot(tracker::now_utc());
        s.today = self.today_stats();
        // лут последнего забега и подсказки про копии трюма
        for c in s.chars.iter_mut() {
            if let Some(lr) = c.last_run.as_mut() {
                // из базы: группа, доля и т.п. проставляются после записи забега
                if let Some(fresh) = self.store.run_by_id(&lr.id) {
                    *lr = fresh;
                }
                self.store.attach_loot(std::slice::from_mut(lr));
            }
            let end = c.last_run.as_ref().map(cargo::run_end);
            c.cargo = Some(self.store.cargo_status(c.char_id, c.run.is_some(), end.as_deref(), &s.now));
            if c.run.is_none() {
                c.ready = Some(self.readiness(c.char_id, c.last_run.as_ref()));
            }
        }
        s.logs_dir = self.logs_dir.as_ref().map(|p| p.display().to_string());
        s.logs_ok = self.source.as_ref().map(|x| x.ok()).unwrap_or(false);
        // вопросы после забега (30 мин): делить ли лут группы, сколько человек делили лут
        let since = chrono::NaiveDateTime::parse_from_str(&s.now, "%Y-%m-%dT%H:%M:%S")
            .map(|t| (t - chrono::Duration::minutes(ASK_WINDOW_MIN)).format("%Y-%m-%dT%H:%M:%S").to_string())
            .unwrap_or_default();
        let live: Vec<(String, Option<String>)> =
            s.chars.iter().filter_map(|c| c.run.as_ref().map(|r| (r.started_at.clone(), r.entry_system.clone()))).collect();
        s.asks = self.store.asks(&since, &live);
        s
    }

    /// Лут группы своих окон: `split` — делить поровну, `own` — у каждого свой; `remember` — для связки персонажей.
    pub fn set_group_split(&mut self, group_id: &str, mode: Option<&str>, remember: bool) -> Result<bool, String> {
        let ok = self.store.set_group_split(group_id, mode, remember)?;
        self.invalidate_today();
        Ok(ok)
    }

    /// Сколько человек делили лут забега (вместе с пользователем); `None` — сбросить.
    pub fn set_run_share(&mut self, run_id: &str, size: Option<u32>) -> Result<bool, String> {
        let ok = self.store.set_run_share(run_id, size)?;
        self.invalidate_today();
        Ok(ok)
    }

    /// ESI: персонаж во флоте во время забега — идущему в память, завершённому — в базу.
    pub fn set_run_fleet(&mut self, char_id: u64, run_id: &str, role: Option<String>, size: Option<u32>) -> Result<(), String> {
        if !self.tracker.set_fleet(char_id, run_id, role.clone(), size) {
            self.store.set_run_fleet(run_id, role, size)?;
        }
        Ok(())
    }

    pub fn runs(&self, limit: u32, offset: u32, char_id: Option<u64>) -> Vec<RunSummary> {
        self.runs_tier(limit, offset, char_id, None)
    }

    /// Забеги с фильтром по тиру.
    pub fn runs_tier(&self, limit: u32, offset: u32, char_id: Option<u64>, tier: Option<u8>) -> Vec<RunSummary> {
        let mut v = self.store.runs_tier(limit, offset, char_id, tier);
        self.store.attach_loot(&mut v);
        v
    }

    pub fn stats(&self, char_id: Option<u64>, days: Option<u32>) -> Stats {
        self.store.stats(char_id, days)
    }

    /// Статистика с фильтром по тиру.
    pub fn stats_tier(&self, char_id: Option<u64>, days: Option<u32>, tier: Option<u8>) -> Stats {
        self.store.stats_tier(char_id, days, tier)
    }

    /// «Сейчас жгу» (из настроек). Применяется к забегам, начавшимся после `since`.
    pub fn set_current_filament(&mut self, cf: Option<&CurrentFilament>) {
        self.tracker.set_current_filament(cf);
    }

    /// Закрепить филамент за идущим забегом персонажа (`Some`) или всех (`None`); `fil = None` — снять.
    pub fn pin_filament(&mut self, char_id: Option<u64>, fil: Option<(u8, String)>) {
        self.tracker.pin_filament(char_id, fil);
    }

    /// Ручной тир прошлого забега; `tier = None` — вернуть автоматический.
    pub fn set_run_tier(&mut self, run_id: &str, tier: Option<u8>, weather: Option<&str>) -> Result<bool, String> {
        let ok = self.store.set_run_tier(run_id, tier, weather)?;
        if ok {
            // тир поменялся (ручной или подтверждённый трюмом — у всей группы): уже отправленные окна — заново,
            // даже если отправлены давно
            let ids: Vec<String> = match self.store.run_by_id(run_id).and_then(|r| r.group_id) {
                Some(g) => self.store.group_members(&g).into_iter().map(|m| m.id).collect(),
                None => vec![run_id.to_string()],
            };
            self.store.share_touch(&ids, chrono::Utc::now().timestamp())?;
        }
        self.tracker.load_history(&self.store.all_runs(None));
        Ok(ok)
    }

    /// Филаменты из последнего снимка ассетов (ESI) — раз в минуту.
    fn refresh_asset_filaments(&mut self) {
        if self.assets_at.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        self.assets_at = Some(std::time::Instant::now());
        let ids: Vec<u64> = self.store.snapshot_chars();
        for id in ids {
            let list = self.store.asset_filaments(id);
            self.tracker.set_asset_filaments(id, list);
        }
    }

    /// Профит по учёту лута (ESI): режим «Заработано» / «Деньги», период, тир.
    pub fn profit(&self, char_id: Option<u64>, q: ProfitQuery) -> ProfitReport {
        self.store.profit_report(char_id, q)
    }

    /// Корабль забега (из ESI): активному — в память, уже завершённому — в базу.
    pub fn set_run_ship(&mut self, char_id: u64, run_id: &str, ship_type_id: i32, ship_name: String) -> Result<(), String> {
        let ship = (ship_type_id, ship_name);
        if !self.tracker.set_ship(char_id, run_id, ship.clone()) {
            self.store.set_run_ship(run_id, ship)?;
        }
        Ok(())
    }

    /// Фит забега (из ESI): активному — в память, уже завершённому — в базу.
    pub fn set_run_fit(&mut self, char_id: u64, run_id: &str, fit: RunFit) -> Result<(), String> {
        if !self.tracker.set_fit(char_id, run_id, fit.clone()) {
            self.store.set_run_fit(run_id, &fit)?;
        }
        Ok(())
    }

    /// Сохранённый фит по хэшу.
    pub fn fit(&self, hash: &str) -> Option<Fit> {
        self.store.fit(hash)
    }

    /// Чей трюм в буфере обмена: персонаж в абиссе (`in_run = true`), иначе — у кого был последний забег.
    /// (char_id, имя, в абиссе).
    pub fn cargo_char(&self) -> Option<(u64, String, bool)> {
        let s = self.tracker.snapshot(tracker::now_utc());
        if let Some(c) = s.chars.iter().filter(|c| c.run.is_some()).max_by_key(|c| c.run.as_ref().map(|r| r.started_at.clone())) {
            return Some((c.char_id, c.name.clone(), true));
        }
        let r = self.store.runs_tier(1, 0, None, None).into_iter().next()?;
        Some((r.char_id, r.char_name, false))
    }

    /// Трюм конкретного персонажа (копия сделана в его окне EVE): (char_id, имя, в абиссе).
    /// `None` — такого персонажа в логах нет.
    pub fn cargo_char_of(&self, char_id: u64) -> Option<(u64, String, bool)> {
        let s = self.tracker.snapshot(tracker::now_utc());
        s.chars.iter().find(|c| c.char_id == char_id).map(|c| (c.char_id, c.name.clone(), c.run.is_some()))
    }

    /// Ручная поправка: персонаж перешёл в следующую комнату.
    pub fn next_room(&mut self, char_id: u64) {
        self.tracker.force_next_room(char_id, tracker::now_utc());
    }

    /// База (обмен результатами: очередь `share_queue`, пакеты — см. `share.rs`).
    pub fn store(&self) -> &store::Store {
        &self.store
    }

    /// «Поделиться забегом?» — забеги, закончившиеся ≤ `max_age_s` назад, без решения по ним.
    pub fn share_ask(&self, snap: &Snapshot, max_age_s: i64) -> Option<ShareAsk> {
        share::ask_of(&self.store, snap, max_age_s)
    }

    /// Все забеги в JSON — для «поделиться» / резервной копии.
    pub fn export_runs(&self) -> String {
        let mut v = self.store.all_runs(None);
        self.store.attach_loot(&mut v);
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }
}
