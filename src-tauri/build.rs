//! Встроенные значения для сборки: Client ID приложения EVE SSO, контакт для User-Agent, адрес сервера
//! общей базы (обмен результатами, `SHARE_SERVER_URL` / `share_server_url.txt`).
//! Источник: переменная окружения при сборке (`EVE_CLIENT_ID` / `EVE_CONTACT`), иначе файл
//! рядом (`esi_client_id.txt` / `esi_contact.txt`), иначе пусто.
//! Client ID для PKCE — не секрет; секрет приложения не используется вообще.

fn embed(env: &str, file: &str, out: &str, fallback: &str) {
    println!("cargo:rerun-if-env-changed={env}");
    println!("cargo:rerun-if-changed={file}");
    let from_env = std::env::var(env).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let from_file = || {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|s| s.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string))
    };
    let v = from_env.or_else(from_file).unwrap_or_else(|| fallback.to_string());
    println!("cargo:rustc-env={out}={v}");
}

fn embed_env(env: &str, out: &str) {
    println!("cargo:rerun-if-env-changed={env}");
    let v = std::env::var(env).ok().map(|v| v.trim().to_string()).unwrap_or_default();
    println!("cargo:rustc-env={out}={v}");
}

fn main() {
    embed("EVE_CLIENT_ID", "esi_client_id.txt", "EMBED_ESI_CLIENT_ID", "");
    embed("EVE_CONTACT", "esi_contact.txt", "EMBED_ESI_CONTACT", "");
    // «Поддержать ISK»: персонаж для донатов (пусто — кнопка скрыта, если имени нет и на сервере /v1/site),
    // ссылки Boosty / GitHub Sponsors — только переменные окружения сборки
    embed("DONATION_CHARACTER_NAME", "donation_character.txt", "EMBED_DONATION_CHARACTER_NAME", "");
    embed_env("BOOSTY_URL", "EMBED_BOOSTY_URL");
    embed_env("GITHUB_SPONSORS_URL", "EMBED_GITHUB_SPONSORS_URL");
    // сервер общей базы (обмен результатами); пусто — адрес задаётся в «Настройках → Обмен → Дополнительно»
    embed("SHARE_SERVER_URL", "share_server_url.txt", "EMBED_SHARE_SERVER_URL", "");
    tauri_build::build()
}
