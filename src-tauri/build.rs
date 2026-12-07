//! Встроенные значения ESI для сборки (Client ID приложения EVE SSO и контакт для User-Agent).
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

fn main() {
    embed("EVE_CLIENT_ID", "esi_client_id.txt", "EMBED_ESI_CLIENT_ID", "");
    embed("EVE_CONTACT", "esi_contact.txt", "EMBED_ESI_CONTACT", "");
    tauri_build::build()
}
