//! Обмен результатами с сервером общей базы (Abyss Helper Server, API v1).
//!
//! Все запросы — отсюда, из Rust (webview к серверу не ходит: CORS приватных маршрутов закрыт, а у JS нет
//! сетевых прав). Подключение: access-токен EVE SSO выбранного персонажа уходит **один раз** в
//! `POST /v1/auth/eve`; дальше — только свой API-ключ сервера (`Authorization: Bearer ahk_…`). Ключ хранится
//! в `share_key.json` рядом с токенами ESI, зашифрованный теми же `protect`/`unprotect` (DPAPI на Windows),
//! и действует только для того сервера, которым выдан (другой адрес в настройках — «не подключено»).
//!
//! Очередь — таблица `share_queue` (ядро, `abyss_core::share`), фоновый поток `share-sync` раз в 30 с:
//! «всегда» — ставит новые забеги, пересобирает пакеты недавних (лут пришёл позже → переотправка целиком),
//! отправляет `POST /v1/runs`: 429/5xx/сеть — повтор с бэкоффом, 422 — ошибка без повтора, 401 — «нужно
//! переподключить обмен», 403 — бан. 429 с кодом `quota_*` (квота забегов аккаунта на сервере: в час / в сутки /
//! всего) — не «подождите», а отказ этому забегу: без повторов, ошибка «превышен лимит забегов», очередь идёт дальше.

use crate::esi::tokens::{protect, unprotect};
use abyss_core::share::{QueueCounts, Q_SENT};
use abyss_core::store::Store;
use abyss_core::{SharingSettings, ShareBlocks};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Адрес сервера, встроенный при сборке (`SHARE_SERVER_URL` / `share_server_url.txt`, см. build.rs); пусто — нет.
pub const BUILTIN_SERVER_URL: &str = env!("EMBED_SHARE_SERVER_URL");
/// Режимы обмена (`SharingSettings.mode`): `off` — не делиться (только вручную), `ask` — спрашивать после
/// каждого забега, `always` — автоматически.
pub const MODES: [&str; 3] = ["off", "ask", "always"];
/// Как часто поток очереди просыпается сам.
pub const TICK: Duration = Duration::from_secs(30);
/// Вопрос «Поделиться забегом?» — столько секунд после выхода (дальше — как «Нет»).
pub const ASK_WINDOW_S: i64 = 120;
/// «Всегда»: новые забеги — закончившиеся не раньше чем столько минут назад.
const ALWAYS_WINDOW_MIN: i64 = 60;
/// Пересобирать пакеты отправленных за последние столько часов (лут по ESI приходит в течение часа-двух).
const REFRESH_HOURS: i64 = 48;
/// Пакетов за один проход.
const BATCH: u32 = 20;
const MAX_BODY: u64 = 2 * 1024 * 1024;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- адрес сервера

/// Проверить адрес: `https://…`, либо `http://` только на этот компьютер (локальный сервер для разработки) —
/// access-токен EVE и ключ не должны уходить открытым текстом. Без логина/пароля, запроса и якоря.
pub fn validate_url(s: &str) -> Result<String, String> {
    let u = url::Url::parse(s.trim()).map_err(|_| "bad_server_url".to_string())?;
    let local = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    let ok_scheme = u.scheme() == "https" || (u.scheme() == "http" && local);
    if !ok_scheme || u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return Err("bad_server_url".into());
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}

/// Адрес сервера — только встроенный в сборку; `None` — не задан. Пользователь сменить его не может:
/// серверу при подключении уходит токен входа EVE, поэтому адрес — только тот, что выбрал автор сборки.
/// `server_url` из настроек учитывается лишь в отладочной сборке (локальный сервер в тестах).
pub fn effective_url(s: &SharingSettings) -> Result<Option<String>, String> {
    let dev = if cfg!(debug_assertions) { s.server_url.trim() } else { "" };
    let v = if dev.is_empty() { BUILTIN_SERVER_URL.trim() } else { dev };
    if v.is_empty() {
        return Ok(None);
    }
    validate_url(v).map(Some)
}

// ---------------------------------------------------------------- ключ

/// `share_key.json`: API-ключ сервера (зашифрован) и что показать в «Настройках».
#[derive(Clone, Serialize, Deserialize)]
pub struct KeyFile {
    /// Сервер, выдавший ключ (нормализованный адрес).
    pub server: String,
    /// base64(DPAPI(api_key))
    key_enc: String,
    pub pseudonym: String,
    pub display_name: Option<String>,
    pub public_name: String,
    /// Персонаж, которым подключались (только локально — для показа).
    pub char_id: u64,
    pub char_name: String,
    pub connected_at: String,
}

impl KeyFile {
    pub fn new(server: &str, api_key: &str, a: &AuthOut, char_id: u64, char_name: &str) -> Result<Self, String> {
        Ok(Self {
            server: server.to_string(),
            key_enc: STANDARD.encode(protect(api_key.as_bytes())?),
            pseudonym: a.pseudonym.clone(),
            display_name: a.display_name.clone(),
            public_name: a.public_name.clone(),
            char_id,
            char_name: char_name.to_string(),
            connected_at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        })
    }

    pub fn api_key(&self) -> Result<String, String> {
        let raw = STANDARD.decode(&self.key_enc).map_err(|_| "reconnect".to_string())?;
        let plain = unprotect(&raw).map_err(|_| "reconnect".to_string())?;
        String::from_utf8(plain).map_err(|_| "reconnect".to_string())
    }

    pub fn load(path: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    /// Запись через временный файл; не Windows — сразу с правами 0600 (как `esi_accounts.json`).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        {
            use std::io::Write;
            let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------- HTTP

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthOut {
    pub api_key: String,
    pub pseudonym: String,
    pub display_name: Option<String>,
    pub public_name: String,
    #[serde(default)]
    pub created: bool,
}

/// Ответ сервера.
#[derive(Debug)]
pub enum Res {
    /// 2xx; тело (204 — `null`).
    Ok(Value),
    /// Ошибка API: статус, код (`invalid`, `rate_limited`, `quota_hour`, …), сообщение и детали, `Retry-After`.
    Api { status: u16, code: String, message: String, details: Vec<String>, retry_after: Option<i64> },
    /// Сеть / TLS / таймаут.
    Net(String),
}

impl Res {
    /// Квота забегов аккаунта на сервере исчерпана (429 `quota_hour` | `quota_day` | `quota_total`): этот забег не
    /// примут и позже — повторять отправку нельзя (в отличие от 429 `rate_limited` с `Retry-After`).
    pub fn quota(&self) -> Option<&str> {
        match self {
            Res::Api { status: 429, code, .. } if is_quota_code(code) => Some(code.as_str()),
            _ => None,
        }
    }

    /// Код ошибки для интерфейса: `unauthorized`, `forbidden`, `rate_limited`, `quota_hour` | `quota_day` | `quota_total`,
    /// `unavailable`, `network: …`, `server: …`.
    pub fn err_code(&self) -> String {
        match self {
            Res::Ok(_) => "ok".into(),
            Res::Net(e) => format!("network: {e}"),
            Res::Api { status: 401, message, .. } => format!("unauthorized: {message}"),
            Res::Api { status: 403, .. } => "forbidden".into(),
            Res::Api { status: 429, code, .. } if is_quota_code(code) => code.clone(),
            Res::Api { status: 429, .. } => "rate_limited".into(),
            Res::Api { status: 503, .. } => "unavailable".into(),
            Res::Api { status, message, details, .. } => {
                let d = if details.is_empty() { String::new() } else { format!(" ({})", details.join("; ")) };
                let mut s = format!("server: HTTP {status} {message}{d}");
                s.truncate(400);
                s
            }
        }
    }
}

/// Код квоты сервера: `quota_hour`, `quota_day`, `quota_total` (только такие — код уходит в интерфейс как есть).
pub fn is_quota_code(code: &str) -> bool {
    matches!(code, "quota_hour" | "quota_day" | "quota_total")
}

pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
}

impl Client {
    pub fn new(base: &str) -> Result<Self, String> {
        #[cfg(not(windows))]
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::blocking::Client::builder()
            .user_agent(format!("Abyss Helper/{} (sharing)", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            // ключ — только этому серверу: перенаправления не выполняем
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, base: validate_url(base)? })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn req(&self, method: reqwest::Method, path: &str, key: Option<&str>, body: Option<&Value>) -> Res {
        let mut rq = self.http.request(method, format!("{}{path}", self.base)).header("Accept", "application/json");
        if let Some(k) = key {
            rq = rq.bearer_auth(k);
        }
        if let Some(b) = body {
            rq = rq.header("Content-Type", "application/json").body(b.to_string());
        }
        // без адреса в тексте ошибки
        let r = match rq.send() {
            Ok(r) => r,
            Err(e) => return Res::Net(e.without_url().to_string()),
        };
        let status = r.status().as_u16();
        let retry_after = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<i64>().ok());
        let mut raw = Vec::new();
        if let Err(e) = r.take(MAX_BODY).read_to_end(&mut raw) {
            return Res::Net(e.to_string());
        }
        let v: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Res::Ok(v);
        }
        let message = v.get("message").and_then(Value::as_str).or_else(|| v.get("error").and_then(Value::as_str)).unwrap_or("").chars().take(200).collect();
        let details = v.get("details").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).take(10).map(String::from).collect()).unwrap_or_default();
        let code = v.get("error").and_then(Value::as_str).unwrap_or("").chars().take(40).collect();
        Res::Api { status, code, message, details, retry_after }
    }

    /// Вход: access-токен EVE (один раз) → свой API-ключ сервера.
    pub fn auth(&self, access_token: &str) -> Result<AuthOut, Res> {
        match self.req(reqwest::Method::POST, "/v1/auth/eve", None, Some(&json!({ "access_token": access_token }))) {
            Res::Ok(v) => serde_json::from_value(v).map_err(|e| Res::Net(format!("bad response: {e}"))),
            r => Err(r),
        }
    }

    pub fn post_run(&self, key: &str, packet: &Value) -> Res {
        self.req(reqwest::Method::POST, "/v1/runs", Some(key), Some(packet))
    }

    pub fn me(&self, key: &str) -> Res {
        self.req(reqwest::Method::GET, "/v1/me", Some(key), None)
    }

    pub fn patch_name(&self, key: &str, name: Option<&str>) -> Res {
        self.req(reqwest::Method::PATCH, "/v1/me", Some(key), Some(&json!({ "display_name": name })))
    }

    pub fn delete_me(&self, key: &str) -> Res {
        self.req(reqwest::Method::DELETE, "/v1/me", Some(key), None)
    }

    /// Публичное: версия, персонаж донатов, ссылки (`GET /v1/site`).
    pub fn site(&self) -> Res {
        self.req(reqwest::Method::GET, "/v1/site", None, None)
    }

    pub fn delete_key(&self, key: &str) -> Res {
        self.req(reqwest::Method::DELETE, "/v1/auth/key", Some(key), None)
    }
}

// ---------------------------------------------------------------- очередь

/// Итог прохода очереди.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TickOutcome {
    pub sent: u32,
    /// 401: ключ отозван/неверен — нужно переподключить обмен.
    pub unauthorized: bool,
    /// 403: аккаунт заблокирован на сервере.
    pub forbidden: bool,
    pub last_error: Option<String>,
}

/// Пауза перед повтором: 30 с, 1, 2, 4 … мин, не больше часа.
pub fn backoff_s(attempts: u32) -> i64 {
    (30i64 << attempts.saturating_sub(1).min(7)).min(3600)
}

/// Отправить, что подошло по сроку. Сетевая ошибка, 429 и 5xx прерывают проход (сервер недоступен/занят).
/// 429 с кодом квоты (`quota_*`) — отказ одному забегу: он помечается ошибкой без повторов, проход продолжается.
pub fn process_queue(store: &Store, client: &Client, key: &str, client_version: &str, now: i64) -> TickOutcome {
    let mut out = TickOutcome::default();
    for row in store.share_due(now, BATCH) {
        let Some(payload) = row.payload.clone() else { continue };
        let Ok(mut packet) = serde_json::from_str::<Value>(&payload) else {
            let _ = store.share_mark_error(&row.run_uuid, "bad payload", now);
            continue;
        };
        packet["client_version"] = json!(client_version);
        let r = client.post_run(key, &packet);
        let attempts = row.attempts + 1;
        match &r {
            Res::Ok(_) => {
                if store.share_mark_sent(&row.run_uuid, &payload, now).unwrap_or(false) {
                    out.sent += 1;
                }
            }
            Res::Api { status: 401, .. } => {
                out.unauthorized = true;
                out.last_error = Some(r.err_code());
                break;
            }
            Res::Api { status: 403, .. } => {
                out.forbidden = true;
                out.last_error = Some(r.err_code());
                break;
            }
            // квота забегов аккаунта: ждать бесполезно — без повтора (и без остановки очереди)
            Res::Api { status: 429, .. } if r.quota().is_some() => {
                let _ = store.share_mark_error(&row.run_uuid, &r.err_code(), now);
                out.last_error = Some(r.err_code());
            }
            Res::Api { status: 429, retry_after, .. } => {
                let wait = retry_after.unwrap_or(60).clamp(1, 3600);
                let _ = store.share_mark_retry(&row.run_uuid, attempts, now + wait, &r.err_code());
                out.last_error = Some(r.err_code());
                break;
            }
            // 422 и прочие 4xx — пакет не будет принят как есть: без повтора (пересоберётся — уйдёт снова)
            Res::Api { status: 400 | 413 | 422, .. } => {
                let _ = store.share_mark_error(&row.run_uuid, &r.err_code(), now);
                out.last_error = Some(r.err_code());
            }
            // 5xx, 404 (сервер не тот/обновляется), сеть — повтор с бэкоффом
            _ => {
                let _ = store.share_mark_retry(&row.run_uuid, attempts, now + backoff_s(attempts), &r.err_code());
                out.last_error = Some(r.err_code());
                break;
            }
        }
    }
    out
}

/// Один проход фонового потока (без Tauri — для тестов): «всегда» — поставить новые забеги, пересобрать
/// недавние (лут пришёл позже), отправить.
pub fn tick(store: &Store, client: &Client, key: &str, sharing: &SharingSettings, client_version: &str, now: i64) -> TickOutcome {
    if sharing.mode == "always" {
        let since = chrono::DateTime::from_timestamp(now - ALWAYS_WINDOW_MIN * 60, 0)
            .map(|d| d.naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string())
            .unwrap_or_default();
        for r in store.share_unasked(&since) {
            let _ = store.share_enqueue(&r.id, &sharing.blocks, now);
        }
    }
    if let Err(e) = store.share_refresh(now - REFRESH_HOURS * 3600, now) {
        eprintln!("обмен: пересборка пакетов: {e}");
    }
    process_queue(store, client, key, client_version, now)
}

// ---------------------------------------------------------------- служба

/// Что показать в «Настройках → Обмен результатами».
#[derive(Debug, Clone, Serialize, Default)]
pub struct ShareInfo {
    /// Встроенный в сборку адрес (пусто — нет).
    pub builtin_server: String,
    /// Действующий адрес (настройка или встроенный); `None` — не задан.
    pub server_url: Option<String>,
    /// Адрес в настройках неверный (не https / не локальный http).
    pub server_error: Option<String>,
    pub connected: bool,
    pub pseudonym: Option<String>,
    pub display_name: Option<String>,
    pub public_name: Option<String>,
    pub char_id: Option<u64>,
    pub char_name: Option<String>,
    pub connected_at: Option<String>,
    /// 401 — ключ больше не действует: «Включить обмен» заново.
    pub reconnect: bool,
    /// 403 — аккаунт заблокирован на сервере.
    pub forbidden: bool,
    pub counts: QueueCounts,
    pub last_error: Option<String>,
    /// UTC ISO последней успешной отправки.
    pub last_sent_at: Option<String>,
}

#[derive(Default)]
struct SvcState {
    key: Option<KeyFile>,
    reconnect: bool,
    forbidden: bool,
    last_error: Option<String>,
    last_sent_at: Option<String>,
}

pub struct ShareService {
    key_path: PathBuf,
    state: Mutex<SvcState>,
    wake: (Mutex<bool>, Condvar),
}

impl ShareService {
    pub fn new(data_dir: &Path) -> Self {
        let key_path = data_dir.join("share_key.json");
        let key = KeyFile::load(&key_path);
        Self { key_path, state: Mutex::new(SvcState { key, ..Default::default() }), wake: (Mutex::new(false), Condvar::new()) }
    }

    pub fn wake(&self) {
        *lock(&self.wake.0) = true;
        self.wake.1.notify_all();
    }

    /// Подождать `TICK` или `wake()`.
    pub fn sleep(&self) {
        let mut w = lock(&self.wake.0);
        if !*w {
            w = self.wake.1.wait_timeout(w, TICK).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
        *w = false;
    }

    /// Ключ для этого сервера (ключ другого сервера не используется).
    pub fn key_for(&self, url: &str) -> Option<KeyFile> {
        lock(&self.state).key.clone().filter(|k| k.server == url)
    }

    /// Можно отправлять: ключ этого сервера есть, переподключение не требуется.
    pub fn ready(&self, url: &str) -> bool {
        let st = lock(&self.state);
        st.key.as_ref().is_some_and(|k| k.server == url) && !st.reconnect && !st.forbidden
    }

    pub fn set_key(&self, k: Option<KeyFile>) -> Result<(), String> {
        match &k {
            Some(k) => k.save(&self.key_path)?,
            None => {
                let _ = std::fs::remove_file(&self.key_path);
            }
        }
        let mut st = lock(&self.state);
        st.key = k;
        st.reconnect = false;
        st.forbidden = false;
        st.last_error = None;
        Ok(())
    }

    /// Ключ не расшифровался (другой пользователь Windows / повреждён) — переподключить.
    pub fn mark_reconnect(&self) {
        lock(&self.state).reconnect = true;
    }

    /// Ответ сервера на запрос с ключом: 401/403 — запомнить.
    pub fn note(&self, r: &Res) {
        let mut st = lock(&self.state);
        match r {
            Res::Api { status: 401, .. } => st.reconnect = true,
            Res::Api { status: 403, .. } => st.forbidden = true,
            _ => {}
        }
    }

    pub fn apply_tick(&self, o: &TickOutcome) {
        let mut st = lock(&self.state);
        st.reconnect |= o.unauthorized;
        st.forbidden |= o.forbidden;
        if o.sent > 0 {
            st.last_sent_at = Some(chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
        }
        if o.last_error.is_some() || o.sent > 0 {
            st.last_error = o.last_error.clone();
        }
    }

    pub fn update_names(&self, v: &Value) {
        let mut st = lock(&self.state);
        if let Some(k) = st.key.as_mut() {
            k.display_name = v.get("display_name").and_then(Value::as_str).map(String::from);
            if let Some(p) = v.get("public_name").and_then(Value::as_str) {
                k.public_name = p.to_string();
            }
            let _ = k.save(&self.key_path);
        }
    }

    pub fn info(&self, sharing: &SharingSettings, counts: QueueCounts) -> ShareInfo {
        let (url, server_error) = match effective_url(sharing) {
            Ok(u) => (u, None),
            Err(e) => (None, Some(e)),
        };
        let st = lock(&self.state);
        let key = st.key.as_ref().filter(|k| url.as_deref() == Some(k.server.as_str()));
        ShareInfo {
            builtin_server: BUILTIN_SERVER_URL.trim().to_string(),
            server_url: url.clone(),
            server_error,
            connected: key.is_some(),
            pseudonym: key.map(|k| k.pseudonym.clone()),
            display_name: key.and_then(|k| k.display_name.clone()),
            public_name: key.map(|k| k.public_name.clone()),
            char_id: key.map(|k| k.char_id),
            char_name: key.map(|k| k.char_name.clone()),
            connected_at: key.map(|k| k.connected_at.clone()),
            reconnect: st.reconnect,
            forbidden: st.forbidden,
            counts,
            last_error: st.last_error.clone(),
            last_sent_at: st.last_sent_at.clone(),
        }
    }
}

/// Блоки для ответа: «Всё» — из настроек, «Без лута» — без лута.
pub fn blocks_for(answer: &str, s: &SharingSettings) -> ShareBlocks {
    let mut b = s.blocks;
    if answer == "noloot" {
        b.loot = false;
    }
    b
}

/// Статусы для «Забегов»: id забега → `sent` | `queued` | `error` | `declined` (+ текст ошибки).
pub fn statuses(store: &Store) -> serde_json::Map<String, Value> {
    store
        .share_rows()
        .into_iter()
        .map(|r| {
            let v = json!({ "status": r.status, "error": r.last_error, "sent": r.status == Q_SENT || r.sent_at.is_some() });
            (r.run_uuid, v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// Маленький HTTP-сервер для теста очереди: на каждый `POST /v1/runs` отвечает следующим ответом из списка
    /// (статус, заголовки, тело) и считает запросы.
    fn fake_server(replies: Vec<(u16, &'static str, &'static str)>) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let h = hits.clone();
        std::thread::spawn(move || {
            for stream in l.incoming() {
                let Ok(mut s) = stream else { break };
                let mut rd = BufReader::new(s.try_clone().unwrap());
                let mut len = 0usize;
                loop {
                    let mut line = String::new();
                    if rd.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; len];
                let _ = std::io::Read::read_exact(&mut rd, &mut body);
                let n = h.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let (status, headers, text) = replies[n.min(replies.len() - 1)];
                let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
            }
        });
        (url, hits)
    }

    /// База клиента с `n` завершёнными забегами в очереди отправки (`run-0` поставлен первым).
    fn queue_store(n: u32) -> Store {
        let s = Store::memory().unwrap();
        for i in 0..n {
            let run: abyss_core::RunSummary = serde_json::from_value(json!({
                "id": format!("run-{i}"), "char_id": 1, "char_name": "Main", "started_at": format!("2026-12-01T1{i}:00:00"), "ended_at": format!("2026-12-01T1{i}:15:00"),
                "duration_s": 900, "status": "completed", "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null,
                "ship_type_id": 17715, "ship_name": "Gila", "tier": 5,
            }))
            .unwrap();
            s.upsert_run(&run, false).unwrap();
            s.share_enqueue(&run.id, &ShareBlocks::default(), i as i64).unwrap();
        }
        s
    }

    /// Квота забегов на сервере (429 `quota_*`): забег помечается ошибкой «превышен лимит» без повторов, очередь
    /// не останавливается и не ждёт — следующие забеги уходят в том же проходе.
    #[test]
    fn quota_429_is_an_error_without_retry_and_does_not_block_the_queue() {
        const QUOTA: &str = r#"{"error":"quota_hour","code":"quota_hour","retry":false,"message":"run quota exceeded: at most 15 runs per start hour (started_hour) per account — do not retry"}"#;
        let (url, hits) = fake_server(vec![(429, "", QUOTA), (200, "", r#"{"ok":true}"#)]);
        let store = queue_store(3);
        let client = Client::new(&url).unwrap();
        let o = process_queue(&store, &client, "ahk_x", "0.6.1", 100);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 3, "после отказа по квоте проход продолжается");
        assert_eq!(o.sent, 2);
        assert_eq!(o.last_error.as_deref(), Some("quota_hour"));
        let row = store.share_row("run-0").unwrap();
        assert_eq!((row.status.as_str(), row.last_error.as_deref()), ("error", Some("quota_hour")));
        assert_eq!(store.share_row("run-1").unwrap().status, "sent");
        assert_eq!(store.share_row("run-2").unwrap().status, "sent");
        // отказанный забег больше не отправляется: ни сразу, ни через час
        assert!(store.share_due(100, 20).is_empty() && store.share_due(100 + 7200, 20).is_empty());
        let o = process_queue(&store, &client, "ahk_x", "0.6.1", 100 + 7200);
        assert_eq!((o.sent, hits.load(std::sync::atomic::Ordering::SeqCst)), (0, 3));
    }

    /// Обычный 429 (`rate_limited`) — как раньше: ждём `Retry-After`, проход прерывается, забег остаётся в очереди.
    #[test]
    fn plain_429_still_waits_for_retry_after() {
        let (url, hits) = fake_server(vec![(429, "Retry-After: 30\r\n", r#"{"error":"rate_limited","message":"too many requests"}"#)]);
        let store = queue_store(2);
        let client = Client::new(&url).unwrap();
        let o = process_queue(&store, &client, "ahk_x", "0.6.1", 100);
        assert_eq!((o.sent, hits.load(std::sync::atomic::Ordering::SeqCst)), (0, 1));
        assert_eq!(o.last_error.as_deref(), Some("rate_limited"));
        let row = store.share_row("run-0").unwrap();
        assert_eq!((row.status.as_str(), row.attempts), ("queued", 1));
        assert!(store.share_due(100 + 29, 20).iter().all(|r| r.run_uuid != "run-0"));
        assert!(store.share_due(100 + 30, 20).iter().any(|r| r.run_uuid == "run-0"));
    }

    #[test]
    fn quota_codes() {
        let api = |status: u16, code: &str| Res::Api { status, code: code.into(), message: String::new(), details: vec![], retry_after: None };
        for c in ["quota_hour", "quota_day", "quota_total"] {
            assert_eq!(api(429, c).quota(), Some(c));
            assert_eq!(api(429, c).err_code(), c);
        }
        assert_eq!(api(429, "rate_limited").quota(), None);
        assert_eq!(api(429, "rate_limited").err_code(), "rate_limited");
        assert_eq!(api(429, "quota_<script>").err_code(), "rate_limited", "в интерфейс уходят только известные коды");
        assert_eq!(api(422, "quota_hour").quota(), None);
    }

    #[test]
    fn urls() {
        assert_eq!(validate_url("https://abyss.example.com/").unwrap(), "https://abyss.example.com");
        assert_eq!(validate_url("http://127.0.0.1:8099").unwrap(), "http://127.0.0.1:8099");
        assert!(validate_url("http://abyss.example.com").is_err(), "токен — не открытым текстом");
        assert!(validate_url("https://u:p@abyss.example.com").is_err());
        assert!(validate_url("https://abyss.example.com/?x=1").is_err());
        assert!(validate_url("ftp://abyss.example.com").is_err());
        assert_eq!(backoff_s(1), 30);
        assert_eq!(backoff_s(3), 120);
        assert_eq!(backoff_s(20), 3600);
    }

    #[test]
    fn key_file_roundtrip_and_server_binding() {
        let dir = std::env::temp_dir().join(format!("abyss-share-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = AuthOut { api_key: "ahk_x".into(), pseudonym: "Pilot-7F3A".into(), display_name: None, public_name: "Pilot-7F3A".into(), created: true };
        let svc = ShareService::new(&dir);
        svc.set_key(Some(KeyFile::new("https://a.example", "ahk_secret", &a, 1, "Main").unwrap())).unwrap();
        let text = std::fs::read_to_string(dir.join("share_key.json")).unwrap();
        assert!(!text.contains("ahk_secret"), "ключ не лежит открытым текстом");
        let svc = ShareService::new(&dir);
        assert_eq!(svc.key_for("https://a.example").unwrap().api_key().unwrap(), "ahk_secret");
        assert!(svc.key_for("https://b.example").is_none(), "ключ — только своему серверу");
        let s = SharingSettings { server_url: "https://b.example".into(), ..Default::default() };
        assert!(!svc.info(&s, Default::default()).connected);
        svc.set_key(None).unwrap();
        assert!(!dir.join("share_key.json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
