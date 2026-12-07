//! HTTP через reqwest (blocking; Windows — системный TLS, иначе rustls+ring). Вызывать только из обычных потоков / spawn_blocking.

use abyss_core::esi::{Http, HttpResponse};
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

/// Предел тела ответа (самые большие ответы — страницы ассетов и `/markets/prices/`, единицы МБ).
const MAX_BODY: u64 = 64 * 1024 * 1024;

pub struct ReqwestHttp {
    client: reqwest::blocking::Client,
}

/// Client ID приложения EVE SSO, встроенный при сборке (`EVE_CLIENT_ID` / `esi_client_id.txt`, см. build.rs).
/// Пусто — не задан: пользователь указывает свой в настройках.
pub const DEFAULT_ESI_CLIENT_ID: &str = env!("EMBED_ESI_CLIENT_ID");
/// Контакт для User-Agent по умолчанию (`EVE_CONTACT` / `esi_contact.txt`).
pub const DEFAULT_ESI_CONTACT: &str = env!("EMBED_ESI_CONTACT");

/// Непустое значение настройки, иначе встроенное; оба пустые — `None`.
pub fn or_default(user: Option<&str>, builtin: &str) -> Option<String> {
    user.map(str::trim)
        .filter(|x| !x.is_empty())
        .or(Some(builtin.trim()).filter(|x| !x.is_empty()))
        .map(str::to_string)
}

/// User-Agent по рекомендации CCP: приложение, версия и контакт.
/// `contact` — из настроек (переопределение), пусто — встроенный.
pub fn user_agent(contact: Option<&str>) -> String {
    let contact = or_default(contact, DEFAULT_ESI_CONTACT).unwrap_or_else(|| "not set".into());
    format!("Abyss Helper/{} (contact: {contact})", env!("CARGO_PKG_VERSION"))
}

/// Текст ошибки со всей цепочкой причин: «error sending request» без причины ничего не говорит.
fn err_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        let t = c.to_string();
        if !out.contains(&t) {
            out.push_str(": ");
            out.push_str(&t);
        }
        cur = c.source();
    }
    out
}

impl ReqwestHttp {
    pub fn new(user_agent: &str) -> Result<Self, String> {
        // Процессный криптопровайдер rustls (не Windows); повторная установка — не ошибка.
        #[cfg(not(windows))]
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::blocking::Client::builder()
            .user_agent(user_agent)
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { client })
    }

    fn convert(r: reqwest::blocking::Response) -> Result<HttpResponse, String> {
        let status = r.status().as_u16();
        let headers: HashMap<String, String> = r
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|v| (k.as_str().to_ascii_lowercase(), v.to_string()))
            })
            .collect();
        // Ответ ограничен по размеру: ESI/Fuzzwork — внешние сервисы, тело не должно съесть память.
        if r.content_length().is_some_and(|n| n > MAX_BODY) {
            return Err(format!("слишком большой ответ (HTTP {status})"));
        }
        let mut raw = Vec::new();
        r.take(MAX_BODY + 1).read_to_end(&mut raw).map_err(|e| err_chain(&e))?;
        if raw.len() as u64 > MAX_BODY {
            return Err(format!("слишком большой ответ (HTTP {status})"));
        }
        let body = String::from_utf8_lossy(&raw).into_owned();
        Ok(HttpResponse {
            status,
            body,
            headers,
        })
    }

    /// POST application/x-www-form-urlencoded (SSO).
    pub fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<HttpResponse, String> {
        let r = self
            .client
            .post(url)
            .header("Host", "login.eveonline.com")
            .form(form)
            .send()
            .map_err(|e| err_chain(&e.without_url()))?;
        Self::convert(r)
    }
}

impl Http for ReqwestHttp {
    fn post_json(&self, url: &str, body: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        let mut req = self
            .client
            .post(url)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .body(body.to_string());
        if let Some(t) = bearer {
            req = req.bearer_auth(t);
        }
        let r = req.send().map_err(|e| err_chain(&e.without_url()))?;
        Self::convert(r)
    }

    fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        let mut req = self.client.get(url).header("Accept", "application/json");
        if let Some(t) = bearer {
            req = req.bearer_auth(t);
        }
        // without_url: в тексте ошибки не должно быть адресов с параметрами
        let r = req.send().map_err(|e| err_chain(&e.without_url()))?;
        Self::convert(r)
    }
}
