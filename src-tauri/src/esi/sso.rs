//! EVE SSO v2: OAuth2 Authorization Code + PKCE (без секрета приложения).
//!
//! Вход: одноразовый HTTP-сервер на 127.0.0.1:8765 (и [::1]:8765, если есть IPv6 — браузер может
//! разрешить `localhost` в любой из них), браузер с адресом авторизации, ожидание `/callback`
//! до 5 минут, проверка `state`, обмен `code` на токены.

use super::http::ReqwestHttp;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub const CALLBACK_PORT: u16 = 8765;
pub const REDIRECT_URI: &str = "http://localhost:8765/callback";
const AUTHORIZE_URL: &str = "https://login.eveonline.com/v2/oauth/authorize/";
const TOKEN_URL: &str = "https://login.eveonline.com/v2/oauth/token";
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

fn random_b64(n: usize) -> Result<String, String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl Pkce {
    pub fn new() -> Result<Self, String> {
        let verifier = random_b64(32)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Ok(Self {
            verifier,
            challenge,
            state: random_b64(16)?,
        })
    }
}

pub fn authorize_url(client_id: &str, scopes: &[&str], p: &Pkce) -> String {
    let scope = scopes.join(" ");
    url::Url::parse_with_params(
        AUTHORIZE_URL,
        &[
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("scope", scope.as_str()),
            ("code_challenge", p.challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", p.state.as_str()),
        ],
    )
    .expect("постоянный адрес")
    .to_string()
}

/// Слушатели callback-а. Создаются до открытия браузера; порт занят — вход уже идёт.
pub struct CallbackServer {
    listeners: Vec<TcpListener>,
}

impl CallbackServer {
    pub fn bind() -> Result<Self, String> {
        let v4 = TcpListener::bind(("127.0.0.1", CALLBACK_PORT)).map_err(|e| {
            format!("порт {CALLBACK_PORT} занят ({e}) — вход уже выполняется или порт занят другой программой")
        })?;
        let mut listeners = vec![v4];
        if let Ok(v6) = TcpListener::bind(("::1", CALLBACK_PORT)) {
            listeners.push(v6);
        }
        for l in &listeners {
            l.set_nonblocking(true).map_err(|e| e.to_string())?;
        }
        Ok(Self { listeners })
    }

    /// Ждать `/callback?code=…&state=…`. Возвращает `code`.
    pub fn wait_code(&self, state: &str, timeout: Duration) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let mut got = None;
            for l in &self.listeners {
                if let Ok((s, _)) = l.accept() {
                    got = Some(s);
                    break;
                }
            }
            let Some(stream) = got else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            if let Some(result) = handle_conn(stream, state) {
                return result;
            }
        }
        Err("Время ожидания входа истекло (5 мин)".into())
    }
}

const PAGE_OK: &str = "Готово! Персонаж подключён к Abyss Helper — вкладку можно закрыть.";

fn page(text: &str) -> String {
    format!(
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\"><title>Abyss Helper</title>\
         <style>body{{font:16px system-ui,sans-serif;display:grid;place-items:center;height:90vh;margin:0;\
         background:#14151c;color:#e8e8f0}}div{{padding:28px 34px;border-radius:14px;background:#1f2030;max-width:520px}}</style>\
         </head><body><div>{text}</div></body></html>"
    )
}

fn respond(mut s: TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = s.write_all(resp.as_bytes());
    let _ = s.flush();
}

/// Сколько всего ждём запрос от одного подключения.
const CONN_BUDGET: Duration = Duration::from_secs(5);

/// `None` — посторонний запрос (favicon и т.п.), ждём дальше.
fn handle_conn(s: TcpStream, state: &str) -> Option<Result<String, String>> {
    handle_conn_within(s, state, CONN_BUDGET)
}

/// Запрос читается не дольше `budget` в сумме. Таймаут только на отдельное чтение не годится: подключение,
/// присылающее по байту раз в несколько секунд, держало бы единственный поток ожидания часами — вход
/// не завершался бы и не истекал (срок 5 минут проверяется между подключениями).
fn handle_conn_within(mut s: TcpStream, state: &str, budget: Duration) -> Option<Result<String, String>> {
    let _ = s.set_nonblocking(false);
    let deadline = Instant::now() + budget;
    let mut buf = [0u8; 8192];
    let mut req = Vec::new();
    while !req.windows(4).any(|w| w == b"\r\n\r\n") && req.len() < buf.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = s.set_read_timeout(Some(left));
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => req.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&req);
    let target = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    let Ok(url) = url::Url::parse(&format!("http://localhost{target}")) else {
        respond(s, "400 Bad Request", &page("Неверный запрос"));
        return None;
    };
    if url.path() != "/callback" {
        respond(s, "404 Not Found", &page("Не найдено"));
        return None;
    }
    let q: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    // state проверяем первым — и для ошибки тоже: иначе любая страница в браузере могла бы
    // оборвать вход запросом на /callback?error=…
    if q.get("state").map(String::as_str) != Some(state) {
        respond(
            s,
            "400 Bad Request",
            &page("Неверный параметр state — начните вход заново из приложения."),
        );
        return None;
    }
    if let Some(err) = q.get("error") {
        let msg = q
            .get("error_description")
            .cloned()
            .unwrap_or_else(|| err.clone());
        // право, не добавленное в приложение на developers.eveonline.com (например, новое — флот)
        let msg = if msg.to_lowercase().contains("scope") {
            format!("{msg}. Проверьте права приложения на developers.eveonline.com (нужны все из списка, в т.ч. esi-fleets.read_fleet.v1)")
        } else {
            msg
        };
        respond(
            s,
            "200 OK",
            &page(&format!("Вход отменён: {}", html_escape(&msg))),
        );
        return Some(Err(format!("Вход отменён: {}", truncate_chars(&msg, 200))));
    }
    match q.get("code") {
        Some(code) => {
            respond(s, "200 OK", &page(PAGE_OK));
            Some(Ok(code.clone()))
        }
        None => {
            respond(s, "400 Bad Request", &page("Нет кода авторизации"));
            None
        }
    }
}

fn html_escape(s: &str) -> String {
    truncate_chars(s, 200)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Не больше `n` символов (не байт: текст может быть не ASCII).
fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

// ---------------------------------------------------------------- токены

#[derive(Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
}

fn token_request(http: &ReqwestHttp, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let r = http.post_form(TOKEN_URL, form)?;
    if r.status != 200 {
        // в теле ошибки SSO токенов нет — только код и описание
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap_or_default();
        let msg = v
            .get("error_description")
            .or_else(|| v.get("error"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("HTTP {}", r.status));
        return Err(if r.status == 400 || r.status == 401 {
            format!("SSO отказал: {msg}")
        } else {
            format!("SSO: {msg}")
        });
    }
    serde_json::from_str(&r.body).map_err(|_| "SSO: неожиданный ответ".to_string())
}

pub fn exchange_code(
    http: &ReqwestHttp,
    client_id: &str,
    code: &str,
    verifier: &str,
) -> Result<TokenResponse, String> {
    token_request(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", client_id),
            ("code_verifier", verifier),
        ],
    )
}

/// Обновить access-токен. SSO может вернуть новый refresh-токен (ротация) — его надо сохранить.
pub fn refresh(
    http: &ReqwestHttp,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenResponse, String> {
    token_request(
        http,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ],
    )
}

/// SSO отказал в обновлении — refresh-токен отозван, нужен повторный вход.
pub fn is_revoked(err: &str) -> bool {
    err.starts_with("SSO отказал")
}

// ---------------------------------------------------------------- JWT

pub struct JwtInfo {
    pub char_id: u64,
    pub name: String,
    pub scopes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn into_vec(self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => s.split_whitespace().map(str::to_string).collect(),
            OneOrMany::Many(v) => v,
        }
    }
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    name: String,
    #[serde(default)]
    scp: Option<OneOrMany>,
    aud: OneOrMany,
    iss: String,
    exp: i64,
}

/// Достать персонажа из access-токена. Подпись не проверяем: токен получен нами напрямую
/// от login.eveonline.com по TLS; проверяем издателя, получателя и срок.
pub fn parse_jwt(access: &str, client_id: &str) -> Result<JwtInfo, String> {
    let payload = access.split('.').nth(1).ok_or("SSO: токен не JWT")?;
    let raw = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .or_else(|_| URL_SAFE.decode(payload))
        .map_err(|_| "SSO: токен не читается")?;
    let c: Claims = serde_json::from_slice(&raw).map_err(|_| "SSO: в токене нет нужных полей")?;
    if c.iss != "login.eveonline.com" && c.iss != "https://login.eveonline.com" {
        return Err("SSO: чужой издатель токена".into());
    }
    if !c.aud.into_vec().iter().any(|a| a == client_id) {
        return Err("SSO: токен выдан другому приложению".into());
    }
    if c.exp < chrono::Utc::now().timestamp() {
        return Err("SSO: токен уже истёк — проверьте часы компьютера".into());
    }
    let char_id = c
        .sub
        .strip_prefix("CHARACTER:EVE:")
        .and_then(|x| x.parse().ok())
        .ok_or("SSO: в токене нет персонажа")?;
    Ok(JwtInfo {
        char_id,
        name: c.name,
        scopes: c.scp.map(OneOrMany::into_vec).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(claims: serde_json::Value) -> String {
        format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims.to_string()))
    }

    #[test]
    fn jwt_claims() {
        let exp = chrono::Utc::now().timestamp() + 1000;
        let t = jwt(serde_json::json!({
            "sub": "CHARACTER:EVE:90000001", "name": "Test Pilot", "scp": ["esi-assets.read_assets.v1", "esi-wallet.read_character_wallet.v1"],
            "aud": ["abc", "EVE Online"], "iss": "https://login.eveonline.com", "exp": exp
        }));
        let i = parse_jwt(&t, "abc").unwrap();
        assert_eq!(
            (i.char_id, i.name.as_str(), i.scopes.len()),
            (90000001, "Test Pilot", 2)
        );
        assert!(parse_jwt(&t, "other").is_err());
        let one = jwt(
            serde_json::json!({"sub": "CHARACTER:EVE:1", "name": "X", "scp": "esi-assets.read_assets.v1",
            "aud": "abc", "iss": "login.eveonline.com", "exp": exp}),
        );
        assert_eq!(
            parse_jwt(&one, "abc").unwrap().scopes,
            vec!["esi-assets.read_assets.v1"]
        );
    }

    /// Прогнать один запрос через `handle_conn` (на случайном порту loopback).
    fn callback(target: &str, state: &str) -> (Option<Result<String, String>>, String) {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        c.write_all(format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).unwrap();
        let (srv, _) = l.accept().unwrap();
        let r = handle_conn(srv, state);
        let mut resp = String::new();
        let _ = c.read_to_string(&mut resp);
        (r, resp)
    }

    #[test]
    fn callback_checks_state_first() {
        // чужой запрос с ошибкой без верного state не обрывает вход
        assert!(callback("/callback?error=access_denied", "S").0.is_none());
        assert!(callback("/callback?code=C&state=X", "S").0.is_none());
        assert!(callback("/other?code=C&state=S", "S").0.is_none());
        assert_eq!(callback("/callback?code=C&state=S", "S").0, Some(Ok("C".into())));
        let (r, resp) = callback("/callback?state=S&error=x&error_description=%3Cscript%3E", "S");
        assert!(matches!(r, Some(Err(_))));
        assert!(!resp.contains("<script>") && resp.contains("&lt;script&gt;"));
    }

    /// Медленное подключение (по байту) не держит ожидание входа дольше отведённого времени.
    #[test]
    fn slow_connection_does_not_stall_login() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (srv, _) = l.accept().unwrap();
        let feeder = std::thread::spawn(move || {
            for b in b"GET /callback?code=C&state=S HTTP/1.1" {
                if c.write_all(&[*b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let t = Instant::now();
        let r = handle_conn_within(srv, "S", Duration::from_millis(400));
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
        assert!(r.is_none(), "недочитанный запрос — не callback");
        let _ = feeder.join();
    }

    #[test]
    fn pkce_and_url() {
        let p = Pkce::new().unwrap();
        assert_eq!(p.verifier.len(), 43);
        let u = authorize_url("cid", &["a.v1", "b.v1"], &p);
        assert!(u.contains("code_challenge_method=S256"));
        assert!(u.contains("scope=a.v1+b.v1"));
        assert!(u.contains("redirect_uri=http%3A%2F%2Flocalhost%3A8765%2Fcallback"));
    }
}
