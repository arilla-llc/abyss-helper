//! Список прав ESI в интерфейсе («что читаем и зачем», ui/src/main/EsiScopes.tsx) совпадает с тем,
//! что программа реально запрашивает (`SCOPES`, `OPTIONAL_SCOPES`).

use abyss_core::esi::{OPTIONAL_SCOPES, SCOPES};

fn ui_source() -> String {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/src/main/EsiScopes.tsx");
    std::fs::read_to_string(p).expect("ui/src/main/EsiScopes.tsx")
}

/// Права из массива `export const <name> … = [ … ];` (строки вида `['esi-…', 'key']`).
fn ui_list(src: &str, name: &str) -> Vec<String> {
    let start = src.find(&format!("export const {name}")).unwrap_or_else(|| panic!("{name} не найден"));
    let body = &src[start..];
    let end = body.find("];").unwrap();
    body[..end]
        .split('\'')
        .filter(|s| s.starts_with("esi-"))
        .map(str::to_string)
        .collect()
}

#[test]
fn ui_scope_lists_match_core() {
    let src = ui_source();
    assert_eq!(ui_list(&src, "REQUIRED_SCOPES"), SCOPES.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(ui_list(&src, "OPTIONAL_SCOPES"), OPTIONAL_SCOPES.iter().map(|s| s.to_string()).collect::<Vec<_>>());
}

#[test]
fn unused_scopes_not_requested() {
    for s in ["esi-fittings.read_fittings.v1", "esi-location.read_location.v1"] {
        assert!(!SCOPES.contains(&s) && !OPTIONAL_SCOPES.contains(&s), "{s}");
    }
}
