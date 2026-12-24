//! EVE ESI в приложении: вход через SSO, токены, фоновая синхронизация профита, корабль забега, фиты.
//!
//! Синхронизация идёт в своём потоке и со своим соединением SQLite (та же база, WAL),
//! поэтому сетевые запросы не блокируют опрос логов.

pub mod http;
pub mod sso;
pub mod tokens;

use abyss_core::esi::{Esi, EsiError, ESI_BASE, OPTIONAL_SCOPES, SCOPES, SCOPE_FLEET, SCOPE_SHIP, SCOPE_UI_OPEN, SCOPE_UI_WAYPOINT};
use abyss_core::price::JitaPrices;
use abyss_core::{fit, profit};
use abyss_core::store::Store;
use abyss_core::{EsiCharacter, Fit, HistoryInfo, RunFit, Settings};
use chrono::{Duration as CDuration, NaiveDateTime, Utc};
use http::{or_default, user_agent, ReqwestHttp, DEFAULT_ESI_CLIENT_ID};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tokens::{Account, AccountStore};

/// Как часто поток просыпается проверить расписание.
const TICK: Duration = Duration::from_secs(60);
/// Запас после `Expires`, чтобы точно получить свежий кэш.
const SLACK_S: i64 = 30;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

#[derive(Clone, Copy)]
struct Sched {
    /// Когда фоновый поток синхронизирует сам.
    due: NaiveDateTime,
    /// Раньше этого ESI вернёт тот же кэш — «Обновить сейчас» тоже ждёт.
    cache_until: NaiveDateTime,
}

pub struct EsiService {
    http: Mutex<Arc<ReqwestHttp>>,
    contact: Mutex<Option<String>>,
    client_id: Mutex<Option<String>>,
    accounts: Mutex<AccountStore>,
    /// access-токены только в памяти: char_id → (токен, годен до)
    access: Mutex<HashMap<u64, (String, Instant)>>,
    /// Обновление токенов по одному: SSO может выдать новый refresh-токен (ротация).
    refresh_lock: Mutex<()>,
    sched: Mutex<HashMap<u64, Sched>>,
    /// История продаж, загруженная при первом подключении (копия из базы: чтобы
    /// `esi_characters` не ждал идущую синхронизацию, которая держит соединение).
    history: Mutex<HashMap<u64, HistoryInfo>>,
    /// HTTP-запросов за последнюю синхронизацию персонажа.
    requests: Mutex<HashMap<u64, u32>>,
    /// ID персонажей по имени (`/universe/ids/`) — «Поддержать ISK».
    char_ids: Mutex<HashMap<String, i64>>,
    /// Своё соединение с базой для синхронизации.
    store: Mutex<Store>,
    wake: (Mutex<bool>, Condvar),
}

impl EsiService {
    pub fn new(data_dir: &Path, db_path: &Path, settings: &Settings) -> Result<Self, String> {
        let accounts = AccountStore::load(data_dir.join("esi_accounts.json"));
        let store = Store::open(db_path)?;
        let history = accounts
            .accounts
            .iter()
            .filter_map(|a| store.history_info(a.char_id).map(|h| (a.char_id, h)))
            .collect();
        Ok(Self {
            http: Mutex::new(Arc::new(ReqwestHttp::new(&user_agent(
                settings.esi_contact.as_deref(),
            ))?)),
            contact: Mutex::new(settings.esi_contact.clone()),
            client_id: Mutex::new(or_default(settings.esi_client_id.as_deref(), DEFAULT_ESI_CLIENT_ID)),
            accounts: Mutex::new(accounts),
            access: Mutex::new(HashMap::new()),
            refresh_lock: Mutex::new(()),
            sched: Mutex::new(HashMap::new()),
            history: Mutex::new(history),
            requests: Mutex::new(HashMap::new()),
            char_ids: Mutex::new(HashMap::new()),
            store: Mutex::new(store),
            wake: (Mutex::new(false), Condvar::new()),
        })
    }

    pub fn apply_settings(&self, s: &Settings) -> Result<(), String> {
        *lock(&self.client_id) = or_default(s.esi_client_id.as_deref(), DEFAULT_ESI_CLIENT_ID);
        let mut contact = lock(&self.contact);
        if *contact != s.esi_contact {
            *lock(&self.http) = Arc::new(ReqwestHttp::new(&user_agent(s.esi_contact.as_deref()))?);
            *contact = s.esi_contact.clone();
        }
        Ok(())
    }

    fn http(&self) -> Arc<ReqwestHttp> {
        lock(&self.http).clone()
    }

    fn client_id(&self) -> Result<String, String> {
        lock(&self.client_id)
            .clone()
            .ok_or_else(|| "Укажите Client ID приложения EVE в настройках (в этой сборке встроенного нет)".to_string())
    }

    pub fn characters(&self) -> Vec<EsiCharacter> {
        // порядок блокировок как в sync/logout: accounts → sched (иначе возможна взаимоблокировка)
        let accounts = lock(&self.accounts);
        let sched = lock(&self.sched);
        let history = lock(&self.history);
        let requests = lock(&self.requests);
        accounts
            .accounts
            .iter()
            .map(|a| EsiCharacter {
                char_id: a.char_id,
                name: a.name.clone(),
                scopes: a.scopes.clone(),
                last_sync: a.last_sync.clone(),
                next_sync: sched.get(&a.char_id).map(|s| iso(s.cache_until)),
                error: a.error.clone(),
                history: history.get(&a.char_id).cloned(),
                last_requests: requests.get(&a.char_id).copied(),
            })
            .collect()
    }

    fn has_account_scope(&self, char_id: u64, scope: &str) -> bool {
        lock(&self.accounts)
            .accounts
            .iter()
            .any(|a| a.char_id == char_id && a.has_scope(scope))
    }

    /// Встроен ли в сборку Client ID (тогда поля в настройках — только для переопределения).
    pub fn app_info(&self) -> EsiAppInfo {
        EsiAppInfo {
            builtin_client_id: !DEFAULT_ESI_CLIENT_ID.trim().is_empty(),
            default_contact: http::DEFAULT_ESI_CONTACT.trim().to_string(),
        }
    }

    pub fn wake(&self) {
        *lock(&self.wake.0) = true;
        self.wake.1.notify_all();
    }

    // ------------------------------------------------------------ вход / выход

    /// Полный вход через браузер. Блокирующий: до 5 минут ждёт callback.
    pub fn login(
        &self,
        open_browser: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<EsiCharacter, String> {
        self.login_scopes(SCOPES, open_browser)
    }

    /// Вход с набором прав (инкрементальный: основной набор + права персонажа + опциональное).
    fn login_scopes(
        &self,
        scopes: &[&str],
        open_browser: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<EsiCharacter, String> {
        let client_id = self.client_id()?;
        let pkce = sso::Pkce::new()?;
        let server = sso::CallbackServer::bind()?;
        open_browser(&sso::authorize_url(&client_id, scopes, &pkce))?;
        let code = server.wait_code(&pkce.state, sso::LOGIN_TIMEOUT)?;
        drop(server);
        let http = self.http();
        let tok = sso::exchange_code(&http, &client_id, &code, &pkce.verifier)?;
        let info = sso::parse_jwt(&tok.access_token, &client_id)?;
        let account = Account::new(info.char_id, info.name, info.scopes, &tok.refresh_token)?;
        {
            let mut accs = lock(&self.accounts);
            accs.upsert(account);
            accs.save()?;
        }
        lock(&self.access).insert(info.char_id, (tok.access_token, expiry(tok.expires_in)));
        lock(&self.sched).remove(&info.char_id);
        self.wake();
        self.characters()
            .into_iter()
            .find(|c| c.char_id == info.char_id)
            .ok_or_else(|| "персонаж не сохранён".into())
    }

    /// Есть ли у персонажа опциональное право открывать окна в игре.
    pub fn has_ui_scope(&self, char_id: u64) -> bool {
        self.has_account_scope(char_id, SCOPE_UI_OPEN)
    }

    /// Есть ли у персонажа опциональное право ставить точку маршрута в игре.
    pub fn has_waypoint_scope(&self, char_id: u64) -> bool {
        self.has_account_scope(char_id, SCOPE_UI_WAYPOINT)
    }

    /// Инкрементальный вход: текущие права персонажа + основной набор + `esi-ui.open_window.v1`.
    pub fn grant_ui_scope(&self, char_id: u64, open_browser: impl FnOnce(&str) -> Result<(), String>) -> Result<EsiCharacter, String> {
        self.grant_optional_scope(char_id, SCOPE_UI_OPEN, open_browser)
    }

    /// Инкрементальный вход: текущие права персонажа + основной набор + `esi-ui.write_waypoint.v1`.
    pub fn grant_waypoint_scope(&self, char_id: u64, open_browser: impl FnOnce(&str) -> Result<(), String>) -> Result<EsiCharacter, String> {
        self.grant_optional_scope(char_id, SCOPE_UI_WAYPOINT, open_browser)
    }

    /// Инкрементальный вход с одним опциональным правом (только из `OPTIONAL_SCOPES`): основной набор +
    /// уже выданные права персонажа + это право. Вернётся тот персонаж, которым вошли в браузере.
    fn grant_optional_scope(&self, char_id: u64, scope: &str, open_browser: impl FnOnce(&str) -> Result<(), String>) -> Result<EsiCharacter, String> {
        if !OPTIONAL_SCOPES.contains(&scope) {
            return Err("неизвестное право".into());
        }
        let mut scopes: Vec<String> = SCOPES.iter().map(|s| s.to_string()).collect();
        if let Some(a) = lock(&self.accounts).accounts.iter().find(|a| a.char_id == char_id) {
            scopes.extend(a.scopes.iter().cloned());
        }
        scopes.push(scope.into());
        scopes.sort();
        scopes.dedup();
        let refs: Vec<&str> = scopes.iter().map(String::as_str).collect();
        let c = self.login_scopes(&refs, open_browser)?;
        // новый access-токен (с правом) уже в памяти — старый кэш не мешает
        Ok(c)
    }

    /// Проложить маршрут до системы в клиенте игры персонажа `char_id` (`POST /ui/autopilot/waypoint/`, один
    /// запрос). Ошибки: `need_scope`, `not_in_game: …`, `bad_system: …`, `rate_limited`, `network: …`, `esi: …`.
    pub fn set_waypoint(&self, char_id: u64, system_id: u32) -> Result<(), String> {
        if !self.has_waypoint_scope(char_id) {
            return Err("need_scope".into());
        }
        let token = self.access_token(char_id).map_err(|e| format!("esi: {e}"))?;
        abyss_core::esi::set_waypoint(&*self.http(), ESI_BASE, &token, system_id)
    }

    /// ID персонажа по точному имени (`POST /universe/ids/`, кэш на время работы).
    pub fn character_id(&self, name: &str) -> Result<i64, String> {
        if let Some(id) = lock(&self.char_ids).get(name) {
            return Ok(*id);
        }
        let body = serde_json::to_string(&[name]).map_err(|e| e.to_string())?;
        let r = abyss_core::esi::Http::post_json(&*self.http(), &format!("{ESI_BASE}/universe/ids/"), &body, None).map_err(|e| format!("network: {e}"))?;
        if r.status != 200 {
            return Err(format!("esi: HTTP {}", r.status));
        }
        let v: serde_json::Value = serde_json::from_str(&r.body).map_err(|e| format!("esi: {e}"))?;
        let id = v["characters"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))))
            .and_then(|c| c["id"].as_i64())
            .ok_or("not_found")?;
        lock(&self.char_ids).insert(name.to_string(), id);
        Ok(id)
    }

    /// Открыть в клиенте игры окно информации о персонаже (`POST /ui/openwindow/information/`). Персонаж
    /// `char_id` должен быть в игре. Ошибки: `need_scope`, `not_in_game`, `not_found`, `network: …`, `esi: …`.
    pub fn open_info_window(&self, char_id: u64, target_name: &str) -> Result<(), String> {
        if !self.has_ui_scope(char_id) {
            return Err("need_scope".into());
        }
        let target = self.character_id(target_name)?;
        let token = self.access_token(char_id).map_err(|e| format!("esi: {e}"))?;
        let url = format!("{ESI_BASE}/ui/openwindow/information/?target_id={target}");
        let r = abyss_core::esi::Http::post_json(&*self.http(), &url, "", Some(&token)).map_err(|e| format!("network: {e}"))?;
        match r.status {
            200..=299 => Ok(()),
            401 | 403 => Err("need_scope".into()),
            // персонаж не в игре / клиент не отвечает — ESI отдаёт ошибку (404/5xx с текстом)
            _ => Err(format!("not_in_game: HTTP {}", r.status)),
        }
    }

    pub fn logout(&self, char_id: u64) -> Result<(), String> {
        let mut accs = lock(&self.accounts);
        accs.remove(char_id);
        accs.save()?;
        lock(&self.access).remove(&char_id);
        lock(&self.sched).remove(&char_id);
        Ok(())
    }

    // ------------------------------------------------------------ токены

    /// Действующий access-токен (при необходимости — обновить по refresh-токену). Наружу — только для
    /// подключения обмена результатами (один раз уходит на сервер общей базы).
    pub fn access_token(&self, char_id: u64) -> Result<String, String> {
        let fresh = |s: &Self| {
            lock(&s.access)
                .get(&char_id)
                .filter(|(_, until)| Instant::now() + Duration::from_secs(60) < *until)
                .map(|(t, _)| t.clone())
        };
        if let Some(t) = fresh(self) {
            return Ok(t);
        }
        let _guard = lock(&self.refresh_lock);
        if let Some(t) = fresh(self) {
            return Ok(t);
        }
        let client_id = self.client_id()?;
        let refresh = lock(&self.accounts)
            .accounts
            .iter()
            .find(|a| a.char_id == char_id)
            .ok_or("персонаж не подключён")?
            .refresh_token()?;
        let tok = sso::refresh(&self.http(), &client_id, &refresh)?;
        {
            let mut accs = lock(&self.accounts);
            if let Some(a) = accs.get_mut(char_id) {
                if let Ok(info) = sso::parse_jwt(&tok.access_token, &client_id) {
                    a.scopes = info.scopes;
                }
                if tok.refresh_token != refresh {
                    a.set_refresh(&tok.refresh_token)?;
                }
            }
            accs.save()?;
        }
        lock(&self.access).insert(char_id, (tok.access_token.clone(), expiry(tok.expires_in)));
        Ok(tok.access_token)
    }

    // ------------------------------------------------------------ синхронизация

    /// Плановая синхронизация: персонажи, у которых подошёл срок (`Expires` + запас, или пауза после ошибки).
    pub fn sync_due(&self) -> Vec<EsiCharacter> {
        self.sync(false)
    }

    /// Кнопка «Обновить сейчас»: без плановой паузы, но не раньше, чем истечёт кэш ESI.
    pub fn sync_now(&self) -> Vec<EsiCharacter> {
        self.sync(true)
    }

    fn sync(&self, manual: bool) -> Vec<EsiCharacter> {
        let ids: Vec<(u64, Vec<String>)> = lock(&self.accounts)
            .accounts
            .iter()
            .map(|a| (a.char_id, a.scopes.clone()))
            .collect();
        for (char_id, scopes) in ids {
            let t = now();
            if let Some(s) = lock(&self.sched).get(&char_id) {
                let gate = if manual { s.cache_until } else { s.due };
                if t < gate {
                    continue;
                }
            }
            let outcome = self.sync_one(char_id, &scopes, t);
            let mut accs = lock(&self.accounts);
            let Some(a) = accs.get_mut(char_id) else {
                continue;
            };
            let next = match outcome {
                Ok(next_due) => {
                    a.last_sync = Some(iso(now()));
                    a.error = None;
                    Sched {
                        due: next_due + CDuration::seconds(SLACK_S),
                        cache_until: next_due,
                    }
                }
                Err(SyncError::Esi(e)) => {
                    a.error = Some(e.to_string());
                    let retry = t + CDuration::seconds(e.retry_after_s() as i64);
                    let cache_until = if matches!(e, EsiError::RateLimited(_)) {
                        retry
                    } else {
                        t
                    };
                    Sched {
                        due: retry,
                        cache_until,
                    }
                }
                Err(SyncError::Token(msg)) => {
                    let revoked = sso::is_revoked(&msg);
                    a.error = Some(if revoked {
                        "Доступ отозван — войдите заново".into()
                    } else {
                        msg
                    });
                    // отозванный токен не долбим: только по кнопке или после нового входа
                    let retry = t + CDuration::seconds(if revoked { 24 * 3600 } else { 300 });
                    Sched {
                        due: retry,
                        cache_until: t,
                    }
                }
            };
            if let Err(e) = accs.save() {
                eprintln!("esi: не удалось сохранить аккаунты: {e}");
            }
            lock(&self.sched).insert(char_id, next);
        }
        self.characters()
    }

    fn sync_one(
        &self,
        char_id: u64,
        scopes: &[String],
        t: NaiveDateTime,
    ) -> Result<NaiveDateTime, SyncError> {
        let token = self.access_token(char_id).map_err(SyncError::Token)?;
        let http = self.http();
        let esi = Esi::new(&*http);
        let prices = JitaPrices::new(&esi);
        let store = lock(&self.store);
        let r = profit::sync_character(&esi, &store, &prices, char_id, &token, scopes, t);
        lock(&self.requests).insert(char_id, esi.requests() as u32);
        let r = r.map_err(SyncError::Esi)?;
        if let Some(h) = store.history_info(char_id) {
            lock(&self.history).insert(char_id, h);
        }
        Ok(r.next_due)
    }

    /// Корабль персонажа сейчас и его фит по последнему снимку ассетов (для забега при входе).
    /// `None` — ESI не подключён / нет права / ошибка.
    pub fn ship_with_fit(&self, char_id: u64) -> Option<(i32, String, RunFit)> {
        if !self.has_account_scope(char_id, SCOPE_SHIP) {
            return None;
        }
        let token = self.access_token(char_id).ok()?;
        let http = self.http();
        let esi = Esi::new(&*http);
        let store = lock(&self.store);
        let (type_id, name, item) = match profit::current_ship_item(&esi, &store, char_id, &token) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("esi ship {char_id}: {e}");
                return None;
            }
        };
        let fit = match item {
            Some(item) => fit::run_fit(&esi, &store, char_id, item, type_id, now()).unwrap_or_else(|e| {
                eprintln!("фит {char_id}: {e}");
                RunFit { ship_item_id: Some(item), fit_hash: None, fit_stale: true }
            }),
            None => RunFit::default(),
        };
        Some((type_id, name, fit))
    }

    /// Запомнить корабль и фит персонажа между забегами (по копии трюма): «Готов к заходу?» смотрит на них, а не
    /// на прошлый забег. Один запрос корабля; фит — по последнему снимку ассетов. `true` — записано.
    pub fn note_ship(&self, char_id: u64) -> bool {
        let Some((type_id, name, fit)) = self.ship_with_fit(char_id) else { return false };
        let r = lock(&self.store).set_ship_now(char_id, &iso(now()), type_id, &name, &fit);
        if let Err(e) = &r {
            eprintln!("корабль {char_id}: {e}");
        }
        r.is_ok()
    }

    /// Флот персонажа сейчас (признак группы): `(роль, участников)` — участников знает только командир.
    /// `None` — не во флоте, нет права `esi-fleets.read_fleet.v1` или ошибка (функция молча выключена).
    pub fn fleet_info(&self, char_id: u64) -> Option<(Option<String>, Option<u32>)> {
        if !self.has_account_scope(char_id, SCOPE_FLEET) {
            return None;
        }
        let token = self.access_token(char_id).ok()?;
        let http = self.http();
        let esi = Esi::new(&*http);
        let f = match esi.char_fleet(char_id, &token) {
            Ok(Some(f)) => f,
            Ok(None) => return None,
            Err(e) => {
                eprintln!("esi fleet {char_id}: {e}");
                return None;
            }
        };
        let size = if f.role == "fleet_commander" {
            esi.fleet_members(f.fleet_id, &token).ok().map(|m| m.len() as u32)
        } else {
            None
        };
        Some((Some(f.role).filter(|r| !r.is_empty()), size))
    }

    /// Фит идущего забега, снятый без свежего снимка: пересобрать по текущему снимку
    /// (после синхронизации ассетов). `None` — снимок по-прежнему не подходит.
    pub fn refresh_fit(&self, char_id: u64, ship_item_id: u64, ship_type_id: i32) -> Option<RunFit> {
        let http = self.http();
        let esi = Esi::new(&*http);
        let store = lock(&self.store);
        // снимок всё ещё старый — пересобирать незачем, ждём следующую синхронизацию
        if fit::snapshot_stale(&store, char_id, now()) {
            return None;
        }
        let rf = fit::run_fit(&esi, &store, char_id, ship_item_id, ship_type_id, now()).ok()?;
        (!rf.fit_stale).then_some(rf)
    }

    /// Текущий фит персонажа: корабль из ESI (если не ответил — последний известный по забегам) + последний снимок ассетов.
    pub fn current_fit(&self, char_id: u64) -> Result<Option<Fit>, String> {
        let http = self.http();
        let esi = Esi::new(&*http);
        let live = if self.has_account_scope(char_id, SCOPE_SHIP) {
            self.access_token(char_id)
                .ok()
                .and_then(|t| profit::current_ship_item(&esi, &lock(&self.store), char_id, &t).ok())
                .and_then(|(ty, _, item)| item.map(|i| (i, ty)))
        } else {
            None
        };
        let store = lock(&self.store);
        let ship = live.or_else(|| {
            store
                .all_runs(Some(char_id))
                .into_iter()
                .rev()
                .find_map(|r| Some((r.ship_item_id?, r.ship_type_id?)))
        });
        let Some((item, ty)) = ship else { return Ok(None) };
        fit::fit_from_snapshot(&esi, &store, char_id, item, ty).map_err(|e| e.to_string())
    }

    /// Копия трюма (Ctrl+C): типы по названиям (ru/en), цены Jita (филаменты — по последней покупке),
    /// пара копий «до входа / после выхода» → лут забега. ESI нужен только для справочника и цен —
    /// без входа персонажа (публичные маршруты).
    pub fn process_cargo(
        &self,
        char_id: u64,
        char_name: &str,
        lines: &[abyss_core::cargo::CargoLine],
        in_run: bool,
    ) -> Result<Option<abyss_core::cargo::CargoOutcome>, String> {
        let http = self.http();
        let esi = Esi::new(&*http);
        let prices = JitaPrices::new(&esi);
        let store = lock(&self.store);
        let names: Vec<String> = lines.iter().map(|l| l.name.clone()).collect();
        let mut types = profit::resolve_names(&esi, &store, &names).map_err(|e| e.to_string())?;
        if types.is_empty() {
            return Ok(None); // ни одного предмета EVE — не копия инвентаря
        }
        // расходники (заряды, паста, бустеры) узнаются по категории/группе: типам, известным пока
        // только по имени, — детали (один раз на тип, дальше из справочника; не больше 60 за копию)
        let need: std::collections::BTreeSet<i32> =
            types.values().filter(|t| t.group_id == 0).map(|t| t.type_id).take(CARGO_DETAILS_LIMIT).collect();
        if !need.is_empty() {
            match profit::resolve_types_detailed(&esi, &store, &need) {
                Ok(rows) => {
                    for t in types.values_mut() {
                        if let Some(r) = rows.get(&t.type_id) {
                            *t = r.clone();
                        }
                    }
                }
                Err(e) => eprintln!("типы расходников трюма: {e}"),
            }
        }
        let at = iso(now());
        let copy = abyss_core::cargo::CargoCopy::build(&at, lines, &types);
        let day = at[..10].to_string();
        let since = iso(now() - CDuration::days(30));
        let price = |ids: &[i32]| -> HashMap<i32, f64> {
            let buys = store.last_buy_prices(char_id, &since);
            let mut m: HashMap<i32, f64> = match store.cached_prices(&prices, &day, ids) {
                Ok(p) => p.into_iter().map(|(k, v)| (k, v.unit)).collect(),
                Err(e) => {
                    eprintln!("цены для трюма: {e}");
                    HashMap::new()
                }
            };
            for id in ids {
                if let Some(b) = buys.get(id) {
                    if copy.items.iter().any(|i| i.type_id == *id && i.class == "filament") {
                        m.insert(*id, *b);
                    }
                }
            }
            m
        };
        let out = store.process_cargo_copy(char_id, char_name, copy.clone(), in_run, &price)?;
        Ok(Some(out))
    }

    /// Фоновый поток: просыпается раз в минуту (или по `wake`) и синхронизирует, у кого подошёл срок.
    pub fn spawn(self: &Arc<Self>, on_change: impl Fn(Vec<EsiCharacter>) + Send + 'static) {
        let me = self.clone();
        std::thread::Builder::new()
            .name("esi-sync".into())
            .spawn(move || loop {
                let list = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.sync_due()));
                match list {
                    Ok(l) => on_change(l),
                    Err(_) => eprintln!("esi sync: panic"),
                }
                let mut woke = lock(&me.wake.0);
                if !*woke {
                    woke = me
                        .wake
                        .1
                        .wait_timeout(woke, TICK)
                        .map(|(g, _)| g)
                        .unwrap_or_else(|e| e.into_inner().0);
                }
                *woke = false;
            })
            .expect("не удалось запустить поток ESI");
    }
}

/// Не больше стольких запросов деталей типов за одну копию трюма (остальные — в следующих копиях).
const CARGO_DETAILS_LIMIT: usize = 60;

/// Команда `esi_app_info`.
#[derive(serde::Serialize)]
pub struct EsiAppInfo {
    pub builtin_client_id: bool,
    pub default_contact: String,
}

enum SyncError {
    Esi(EsiError),
    Token(String),
}

fn expiry(secs: u64) -> Instant {
    Instant::now() + Duration::from_secs(secs)
}
