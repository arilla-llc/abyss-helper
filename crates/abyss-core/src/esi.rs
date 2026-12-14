//! Клиент EVE ESI поверх абстрактного HTTP.
//!
//! Сеть спрятана за трейтом [`Http`]: в приложении это reqwest (src-tauri), в тестах — фикстуры JSON.
//! Клиент сам разбирает коды ответа: 420/429 → [`EsiError::RateLimited`] с паузой из заголовков,
//! 5xx → [`EsiError::Server`]. Повтор по расписанию делает вызывающий (поток синхронизации).

use chrono::{DateTime, NaiveDateTime};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

pub const ESI_BASE: &str = "https://esi.evetech.net/latest";
/// The Forge.
pub const THE_FORGE: u32 = 10000002;
/// Jita IV - Moon 4 - Caldari Navy Assembly Plant.
pub const JITA_44: u64 = 60003760;

pub const SCOPE_ASSETS: &str = "esi-assets.read_assets.v1";
pub const SCOPE_WALLET: &str = "esi-wallet.read_character_wallet.v1";
pub const SCOPE_KILLMAILS: &str = "esi-killmails.read_killmails.v1";
pub const SCOPE_SHIP: &str = "esi-location.read_ship_type.v1";
/// Флот персонажа (признак группы); список участников — только командиру флота.
/// Право нужно добавить в приложение на developers.eveonline.com.
pub const SCOPE_FLEET: &str = "esi-fleets.read_fleet.v1";
/// Все запрашиваемые при входе права. Только чтение; описание для игрока («что читаем и зачем») —
/// ui/src/main/EsiScopes.tsx, README «Privacy», SPEC «EVE ESI». Сохранённые фиты (`esi-fittings.read_fittings.v1`)
/// и местоположение (`esi-location.read_location.v1`) не запрашиваются: программе они не нужны.
pub const SCOPES: &[&str] = &[SCOPE_ASSETS, SCOPE_WALLET, SCOPE_KILLMAILS, SCOPE_SHIP, SCOPE_FLEET];
/// Открыть окно в клиенте игры («Поддержать ISK» → информация о персонаже донатов). Опциональное: не входит
/// в основной вход, запрашивается отдельным (инкрементальным) входом при первом нажатии «Открыть в игре».
pub const SCOPE_UI_OPEN: &str = "esi-ui.open_window.v1";
/// Поставить точку маршрута в клиенте игры («Системы» → «Маршрут в игре»). Единственное право «на запись», и
/// оно умеет только это: ничего не двигает, не тратит и не читает. Опциональное: запрашивается отдельным
/// (инкрементальным) входом при первом нажатии «Маршрут в игре».
pub const SCOPE_UI_WAYPOINT: &str = "esi-ui.write_waypoint.v1";
/// Опциональные права (запрашиваются только по действию пользователя).
pub const OPTIONAL_SCOPES: &[&str] = &[SCOPE_UI_OPEN, SCOPE_UI_WAYPOINT];

/// Адрес запроса «проложить маршрут до системы»: прежние точки маршрута сбрасываются, новая — в конец.
pub fn waypoint_url(base: &str, system_id: u32) -> String {
    format!("{base}/ui/autopilot/waypoint/?destination_id={system_id}&clear_other_waypoints=true&add_to_beginning=false")
}

/// Проложить маршрут в клиенте EVE персонажа, чей `token` (право [`SCOPE_UI_WAYPOINT`]): ровно один запрос
/// `POST /ui/autopilot/waypoint/`, без повторов. Ошибки (коды для интерфейса): `need_scope` — токен без права
/// (401/403), `bad_system` — ESI не принял систему (400/404/422), `rate_limited` — лимит ESI (420/429),
/// `not_in_game: HTTP N` — клиент игры не ответил (персонаж не в игре), `network: …` — нет связи.
pub fn set_waypoint(http: &dyn Http, base: &str, token: &str, system_id: u32) -> Result<(), String> {
    let r = http.post_json(&waypoint_url(base, system_id), "", Some(token)).map_err(|e| format!("network: {e}"))?;
    match r.status {
        200..=299 => Ok(()),
        401 | 403 => Err("need_scope".into()),
        400 | 404 | 422 => Err(format!("bad_system: HTTP {}", r.status)),
        420 | 429 => Err("rate_limited".into()),
        s => Err(format!("not_in_game: HTTP {s}")),
    }
}

/// Кому ставить маршрут по умолчанию из подключённых персонажей `connected` (в порядке списка): запомненный
/// выбор → персонаж активного (последнего активного) окна EVE → тот, чей клиент последним писал логи → первый.
pub fn pick_route_char(connected: &[u64], saved: Option<u64>, active_window: Option<u64>, last_seen: &[(u64, chrono::NaiveDateTime)]) -> Option<u64> {
    let ok = |id: &u64| connected.contains(id);
    saved
        .filter(ok)
        .or(active_window.filter(ok))
        .or_else(|| last_seen.iter().filter(|(id, _)| ok(id)).max_by_key(|(_, t)| *t).map(|(id, _)| *id))
        .or(connected.first().copied())
}

/// Ответ HTTP. Имена заголовков — в нижнем регистре.
#[derive(Debug, Clone, Default)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub headers: HashMap<String, String>,
}

pub trait Http: Send + Sync {
    /// GET; `bearer` — access-токен для закрытых маршрутов. `Err` — только сетевые ошибки.
    fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String>;
    /// POST с телом JSON (ESI `/universe/names/`).
    fn post_json(&self, url: &str, body: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        let _ = (url, body, bearer);
        Err("POST не поддерживается".into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EsiError {
    /// 420 (лимит ошибок) / 429 (лимит запросов): подождать столько секунд.
    RateLimited(u64),
    /// 5xx — сервер ESI недоступен.
    Server(u16),
    /// 401/403 — токен отозван или нет прав.
    Auth(String),
    NotFound,
    Network(String),
    Parse(String),
}

impl EsiError {
    /// Через сколько секунд имеет смысл повторить.
    pub fn retry_after_s(&self) -> u64 {
        match self {
            EsiError::RateLimited(s) => (*s).max(5),
            EsiError::Server(_) => 120,
            EsiError::Network(_) => 300,
            EsiError::Auth(_) | EsiError::NotFound | EsiError::Parse(_) => 3600,
        }
    }
}

impl fmt::Display for EsiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EsiError::RateLimited(s) => write!(f, "ESI просит подождать ({s} с)"),
            EsiError::Server(c) => write!(f, "ESI недоступен (HTTP {c})"),
            EsiError::Auth(m) => write!(f, "Нет доступа: {m}"),
            EsiError::NotFound => write!(f, "Не найдено"),
            EsiError::Network(m) => write!(f, "Сеть: {m}"),
            EsiError::Parse(m) => write!(f, "Неожиданный ответ ESI: {m}"),
        }
    }
}

/// Данные + время кэша ESI.
#[derive(Debug, Clone)]
pub struct Fetched<T> {
    pub data: T,
    /// Заголовок `Expires` — раньше этого времени ESI отдаст тот же ответ.
    pub expires: Option<NaiveDateTime>,
    /// Заголовок `Last-Modified` — момент, на который сняты данные.
    pub last_modified: Option<NaiveDateTime>,
}

/// HTTP-дата (`Sat, 05 Dec 2026 10:00:00 GMT`) → UTC.
pub fn parse_http_date(s: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc2822(s.trim()).ok().map(|d| d.naive_utc())
}

/// Время ESI (`2026-12-05T10:00:00Z`) → UTC.
pub fn parse_esi_time(s: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.naive_utc())
}

// ---------------------------------------------------------------- данные ESI

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub item_id: u64,
    pub type_id: i32,
    pub quantity: i64,
    #[serde(default)]
    pub is_singleton: bool,
    /// Где лежит: станция, контейнер или корабль (item_id корабля).
    #[serde(default)]
    pub location_id: u64,
    /// `Hangar`, `Cargo`, `HiSlot0`, `DroneBay`, …
    #[serde(default)]
    pub location_flag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletTx {
    pub transaction_id: u64,
    pub date: String,
    pub type_id: i32,
    pub quantity: i64,
    pub unit_price: f64,
    pub is_buy: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TypeInfo {
    pub type_id: i32,
    pub name: String,
    pub group_id: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupInfo {
    pub group_id: i32,
    pub name: String,
    pub category_id: i32,
}

/// Ответ `/universe/names/`.
#[derive(Debug, Clone, Deserialize)]
pub struct IdName {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarketPrice {
    pub type_id: i32,
    pub average_price: Option<f64>,
    pub adjusted_price: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarketOrder {
    pub type_id: i32,
    pub location_id: u64,
    pub price: f64,
    pub is_buy_order: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KillmailRef {
    pub killmail_id: u64,
    pub killmail_hash: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Victim {
    pub character_id: Option<u64>,
    pub ship_type_id: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Killmail {
    pub killmail_id: u64,
    pub killmail_time: String,
    pub victim: Victim,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CharShip {
    pub ship_type_id: i32,
    /// item_id корабля — по нему содержимое (фит) ищется в ассетах.
    #[serde(default)]
    pub ship_item_id: Option<u64>,
}

/// Ответ `/characters/{id}/fleet/` (404 — не во флоте).
#[derive(Debug, Clone, Deserialize)]
pub struct CharFleet {
    pub fleet_id: u64,
    /// `fleet_commander` / `wing_commander` / `squad_commander` / `squad_member`.
    #[serde(default)]
    pub role: String,
}

/// Участник флота (`/fleets/{id}/members/`, только командиру).
#[derive(Debug, Clone, Deserialize)]
pub struct FleetMember {
    pub character_id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DogmaAttr {
    pub attribute_id: i32,
    pub value: f64,
}

/// Ответ `/dogma/dynamic/items/{type_id}/{item_id}/` — мутированный модуль. Неизменен для item_id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DynamicItem {
    pub source_type_id: i32,
    pub mutator_type_id: i32,
    #[serde(default)]
    pub dogma_attributes: Vec<DogmaAttr>,
}

/// Ответ `/universe/system_jumps/` (без авторизации): прыжки кораблей через систему за последний час.
/// Системы без прыжков в ответ не попадают.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SystemJumps {
    pub system_id: u32,
    #[serde(default)]
    pub ship_jumps: u32,
}

/// Ответ `/universe/system_kills/` (без авторизации): уничтожено за последний час — корабли игроков,
/// капсулы и NPC (пираты и полиция). Системы без убийств в ответ не попадают.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SystemKills {
    pub system_id: u32,
    #[serde(default)]
    pub ship_kills: u32,
    #[serde(default)]
    pub pod_kills: u32,
    #[serde(default)]
    pub npc_kills: u32,
}

// ---------------------------------------------------------------- клиент

/// Сколько ID за один запрос `/universe/names/` (лимит ESI — 1000).
pub const NAMES_CHUNK: usize = 1000;
/// Предел страниц одного постраничного маршрута: `X-Pages` приходит из сети и не должен
/// превращаться в бесконечную серию запросов.
const MAX_PAGES: u32 = 500;
/// Если в окне лимита ошибок ESI осталось столько или меньше — новые запросы не отправляем.
const ERROR_LIMIT_FLOOR: i64 = 10;

pub struct Esi<'a> {
    http: &'a dyn Http,
    base: String,
    /// Отправлено HTTP-запросов (ESI и внешние источники цен) — для счётчика в настройках.
    requests: AtomicUsize,
    /// Последние `X-ESI-Error-Limit-Remain` / `-Reset` (−1 — не было).
    err_remain: AtomicI64,
    err_reset: AtomicI64,
}

impl<'a> Esi<'a> {
    pub fn new(http: &'a dyn Http) -> Self {
        Self { http, base: ESI_BASE.into(), requests: AtomicUsize::new(0), err_remain: AtomicI64::new(-1), err_reset: AtomicI64::new(60) }
    }

    /// Сколько HTTP-запросов отправлено этим клиентом.
    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }

    /// Лимит ошибок ESI почти исчерпан — подождать столько секунд, прежде чем слать ещё.
    pub fn error_limit_wait(&self) -> Option<u64> {
        let r = self.err_remain.load(Ordering::Relaxed);
        (r >= 0 && r <= ERROR_LIMIT_FLOOR).then(|| self.err_reset.load(Ordering::Relaxed).max(1) as u64)
    }

    /// GET на сторонний адрес (не ESI): учитывается в счётчике запросов, коды ответа не разбираются.
    pub fn get_external(&self, url: &str) -> Result<HttpResponse, EsiError> {
        self.requests.fetch_add(1, Ordering::Relaxed);
        self.http.get(url, None).map_err(EsiError::Network)
    }

    fn url(&self, path: &str) -> String {
        let sep = if path.contains('?') { '&' } else { '?' };
        format!("{}{}{}datasource=tranquility", self.base, path, sep)
    }

    fn raw(&self, url: &str, token: Option<&str>) -> Result<HttpResponse, EsiError> {
        self.requests.fetch_add(1, Ordering::Relaxed);
        let r = self.http.get(url, token).map_err(EsiError::Network)?;
        self.check(r)
    }

    fn check(&self, r: HttpResponse) -> Result<HttpResponse, EsiError> {
        let num = |name: &str| r.headers.get(name).and_then(|v| v.trim().parse::<i64>().ok());
        if let Some(x) = num("x-esi-error-limit-remain") {
            self.err_remain.store(x, Ordering::Relaxed);
        }
        if let Some(x) = num("x-esi-error-limit-reset") {
            self.err_reset.store(x, Ordering::Relaxed);
        }
        let header_secs = |name: &str| r.headers.get(name).and_then(|v| v.trim().parse::<u64>().ok());
        match r.status {
            200..=299 => Ok(r),
            420 => Err(EsiError::RateLimited(header_secs("x-esi-error-limit-reset").unwrap_or(60))),
            429 => Err(EsiError::RateLimited(header_secs("retry-after").unwrap_or(60))),
            401 | 403 => Err(EsiError::Auth(error_text(&r.body).unwrap_or_else(|| format!("HTTP {}", r.status)))),
            404 => Err(EsiError::NotFound),
            500..=599 => Err(EsiError::Server(r.status)),
            s => Err(EsiError::Network(format!("HTTP {s}"))),
        }
    }

    fn get<T: DeserializeOwned>(&self, path: &str, token: Option<&str>) -> Result<Fetched<T>, EsiError> {
        let r = self.raw(&self.url(path), token)?;
        let data = serde_json::from_str(&r.body).map_err(|e| EsiError::Parse(format!("{path}: {e}")))?;
        Ok(Fetched {
            data,
            expires: r.headers.get("expires").and_then(|v| parse_http_date(v)),
            last_modified: r.headers.get("last-modified").and_then(|v| parse_http_date(v)),
        })
    }

    /// Постраничный маршрут (`X-Pages`).
    fn get_paged<T: DeserializeOwned>(&self, path: &str, token: Option<&str>) -> Result<Fetched<Vec<T>>, EsiError> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let first = self.raw(&self.url(&format!("{path}{sep}page=1")), token)?;
        let pages = first.headers.get("x-pages").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(1).min(MAX_PAGES);
        let parse = |r: &HttpResponse| -> Result<Vec<T>, EsiError> {
            serde_json::from_str(&r.body).map_err(|e| EsiError::Parse(format!("{path}: {e}")))
        };
        let mut data = parse(&first)?;
        for p in 2..=pages {
            data.extend(parse(&self.raw(&self.url(&format!("{path}{sep}page={p}")), token)?)?);
        }
        Ok(Fetched {
            data,
            expires: first.headers.get("expires").and_then(|v| parse_http_date(v)),
            last_modified: first.headers.get("last-modified").and_then(|v| parse_http_date(v)),
        })
    }

    pub fn assets(&self, char_id: u64, token: &str) -> Result<Fetched<Vec<Asset>>, EsiError> {
        self.get_paged(&format!("/characters/{char_id}/assets/"), Some(token))
    }

    pub fn wallet_transactions(&self, char_id: u64, token: &str) -> Result<Fetched<Vec<WalletTx>>, EsiError> {
        self.wallet_transactions_from(char_id, token, None)
    }

    /// Сделки не новее `from_id` (включительно); `None` — самые свежие. ESI отдаёт до 2500 за раз.
    pub fn wallet_transactions_from(&self, char_id: u64, token: &str, from_id: Option<u64>) -> Result<Fetched<Vec<WalletTx>>, EsiError> {
        match from_id {
            Some(id) => self.get(&format!("/characters/{char_id}/wallet/transactions/?from_id={id}"), Some(token)),
            None => self.get(&format!("/characters/{char_id}/wallet/transactions/"), Some(token)),
        }
    }

    /// Имена по ID одним запросом (до [`NAMES_CHUNK`]). Любой неизвестный ID — 404 на весь запрос.
    pub fn names(&self, ids: &[i64]) -> Result<Vec<IdName>, EsiError> {
        self.requests.fetch_add(1, Ordering::Relaxed);
        let body = serde_json::to_string(ids).map_err(|e| EsiError::Parse(e.to_string()))?;
        let r = self.http.post_json(&self.url("/universe/names/"), &body, None).map_err(EsiError::Network)?;
        let r = self.check(r)?;
        serde_json::from_str(&r.body).map_err(|e| EsiError::Parse(format!("/universe/names/: {e}")))
    }

    /// ID типов по точным названиям (`/universe/ids/`, до 500 имён): `language` — `en` или `ru`
    /// (копия инвентаря из русского клиента). Неизвестные имена просто не попадают в ответ.
    pub fn type_ids(&self, names: &[String], language: &str) -> Result<Vec<IdName>, EsiError> {
        #[derive(Deserialize, Default)]
        struct Ids {
            #[serde(default)]
            inventory_types: Vec<IdName>,
        }
        self.requests.fetch_add(1, Ordering::Relaxed);
        let body = serde_json::to_string(names).map_err(|e| EsiError::Parse(e.to_string()))?;
        let url = self.url(&format!("/universe/ids/?language={language}"));
        let r = self.http.post_json(&url, &body, None).map_err(EsiError::Network)?;
        let r = self.check(r)?;
        let v: Ids = serde_json::from_str(&r.body).map_err(|e| EsiError::Parse(format!("/universe/ids/: {e}")))?;
        Ok(v.inventory_types)
    }

    pub fn type_info(&self, type_id: i32) -> Result<TypeInfo, EsiError> {
        Ok(self.get(&format!("/universe/types/{type_id}/?language=en"), None)?.data)
    }

    pub fn group_info(&self, group_id: i32) -> Result<GroupInfo, EsiError> {
        Ok(self.get(&format!("/universe/groups/{group_id}/?language=en"), None)?.data)
    }

    pub fn market_prices(&self) -> Result<Vec<MarketPrice>, EsiError> {
        Ok(self.get("/markets/prices/", None)?.data)
    }

    pub fn buy_orders(&self, region_id: u32, type_id: i32) -> Result<Vec<MarketOrder>, EsiError> {
        Ok(self.get_paged(&format!("/markets/{region_id}/orders/?order_type=buy&type_id={type_id}"), None)?.data)
    }

    pub fn recent_killmails(&self, char_id: u64, token: &str) -> Result<Vec<KillmailRef>, EsiError> {
        Ok(self.get(&format!("/characters/{char_id}/killmails/recent/"), Some(token))?.data)
    }

    pub fn killmail(&self, id: u64, hash: &str) -> Result<Killmail, EsiError> {
        Ok(self.get(&format!("/killmails/{id}/{hash}/"), None)?.data)
    }

    pub fn ship(&self, char_id: u64, token: &str) -> Result<CharShip, EsiError> {
        Ok(self.get(&format!("/characters/{char_id}/ship/"), Some(token))?.data)
    }

    /// Мутированный модуль (без авторизации): разобранный ответ и сам JSON (для кэша по item_id).
    pub fn dynamic_item(&self, type_id: i32, item_id: u64) -> Result<(DynamicItem, String), EsiError> {
        let path = format!("/dogma/dynamic/items/{type_id}/{item_id}/");
        let r = self.raw(&self.url(&path), None)?;
        let d = serde_json::from_str(&r.body).map_err(|e| EsiError::Parse(format!("{path}: {e}")))?;
        Ok((d, r.body))
    }

    /// Прыжки по всем системам за последний час — один запрос, кэш ESI 1 ч (`Expires`/`Last-Modified`).
    pub fn system_jumps(&self) -> Result<Fetched<Vec<SystemJumps>>, EsiError> {
        self.get("/universe/system_jumps/", None)
    }

    /// Уничтожения по всем системам за последний час — один запрос, кэш ESI 1 ч.
    pub fn system_kills(&self) -> Result<Fetched<Vec<SystemKills>>, EsiError> {
        self.get("/universe/system_kills/", None)
    }

    /// Флот персонажа; `Ok(None)` — не во флоте (404).
    pub fn char_fleet(&self, char_id: u64, token: &str) -> Result<Option<CharFleet>, EsiError> {
        match self.get(&format!("/characters/{char_id}/fleet/"), Some(token)) {
            Ok(f) => Ok(Some(f.data)),
            Err(EsiError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Участники флота (только командиру флота, иначе 403/404).
    pub fn fleet_members(&self, fleet_id: u64, token: &str) -> Result<Vec<FleetMember>, EsiError> {
        Ok(self.get(&format!("/fleets/{fleet_id}/members/"), Some(token))?.data)
    }
}

fn error_text(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("error").and_then(|e| e.as_str()).map(str::to_string)
}
