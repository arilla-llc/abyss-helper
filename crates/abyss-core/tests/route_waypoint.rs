//! «Системы» → «Маршрут в игре»: один запрос ESI на нажатие, правильный адрес, понятные коды ошибок,
//! выбор персонажа по умолчанию.

use abyss_core::esi::{pick_route_char, set_waypoint, waypoint_url, Http, HttpResponse, ESI_BASE, OPTIONAL_SCOPES, SCOPES, SCOPE_UI_WAYPOINT};
use chrono::NaiveDateTime;
use std::sync::Mutex;

/// Мок ESI: отвечает заданным статусом (или сетевой ошибкой) и записывает все запросы.
struct Mock {
    status: Option<u16>,
    log: Mutex<Vec<(String, String, String, Option<String>)>>,
}

impl Mock {
    fn new(status: Option<u16>) -> Self {
        Self { status, log: Mutex::new(vec![]) }
    }
    fn calls(&self) -> Vec<(String, String, String, Option<String>)> {
        self.log.lock().unwrap().clone()
    }
}

impl Http for Mock {
    fn get(&self, url: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(("GET".into(), url.into(), String::new(), bearer.map(String::from)));
        Err("GET не ожидался".into())
    }
    fn post_json(&self, url: &str, body: &str, bearer: Option<&str>) -> Result<HttpResponse, String> {
        self.log.lock().unwrap().push(("POST".into(), url.into(), body.into(), bearer.map(String::from)));
        match self.status {
            Some(status) => Ok(HttpResponse { status, ..Default::default() }),
            None => Err("connection refused".into()),
        }
    }
}

const JITA: u32 = 30000142;

#[test]
fn one_post_per_click_with_exact_url() {
    let m = Mock::new(Some(204));
    assert_eq!(set_waypoint(&m, ESI_BASE, "tok", JITA), Ok(()));
    let calls = m.calls();
    assert_eq!(calls.len(), 1, "бюджет: один запрос на нажатие");
    let (method, url, body, bearer) = &calls[0];
    assert_eq!(method, "POST");
    assert_eq!(url, "https://esi.evetech.net/latest/ui/autopilot/waypoint/?destination_id=30000142&clear_other_waypoints=true&add_to_beginning=false");
    assert_eq!(url, &waypoint_url(ESI_BASE, JITA));
    assert_eq!(body, "");
    assert_eq!(bearer.as_deref(), Some("tok"), "токен — только в заголовке, не в адресе");
    assert!(!url.contains("tok"));
}

#[test]
fn errors_are_codes_and_never_retried() {
    for (status, want) in [
        (Some(401), "need_scope"),
        (Some(403), "need_scope"),
        (Some(400), "bad_system: HTTP 400"),
        (Some(404), "bad_system: HTTP 404"),
        (Some(422), "bad_system: HTTP 422"),
        (Some(420), "rate_limited"),
        (Some(429), "rate_limited"),
        (Some(502), "not_in_game: HTTP 502"),
        (Some(504), "not_in_game: HTTP 504"),
        (Some(520), "not_in_game: HTTP 520"),
        (None, "network: connection refused"),
    ] {
        let m = Mock::new(status);
        assert_eq!(set_waypoint(&m, ESI_BASE, "tok", JITA), Err(want.to_string()), "{status:?}");
        assert_eq!(m.calls().len(), 1, "{status:?}: без повторов");
    }
}

#[test]
fn waypoint_scope_is_optional_only() {
    assert_eq!(SCOPE_UI_WAYPOINT, "esi-ui.write_waypoint.v1");
    assert!(OPTIONAL_SCOPES.contains(&SCOPE_UI_WAYPOINT));
    assert!(!SCOPES.contains(&SCOPE_UI_WAYPOINT), "при обычном входе право не запрашивается");
    // других прав на запись нет
    let write: Vec<&&str> = SCOPES.iter().chain(OPTIONAL_SCOPES).filter(|s| s.contains(".write_") || s.contains(".manage_") || s.contains(".respond_")).collect();
    assert_eq!(write, vec![&SCOPE_UI_WAYPOINT]);
}

#[test]
fn default_character() {
    let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap();
    let seen = [(1, t("2026-12-14T10:00:00")), (2, t("2026-12-14T10:05:00")), (9, t("2026-12-14T11:00:00"))];
    // запомненный выбор — главный
    assert_eq!(pick_route_char(&[1, 2, 3], Some(3), Some(1), &seen), Some(3));
    // запомненный больше не подключён → активное окно EVE
    assert_eq!(pick_route_char(&[1, 2], Some(3), Some(1), &seen), Some(1));
    // активное окно — не подключённый персонаж → последний по логам среди подключённых (9 не подключён)
    assert_eq!(pick_route_char(&[1, 2], None, Some(9), &seen), Some(2));
    // логов нет → первый подключённый
    assert_eq!(pick_route_char(&[5, 6], None, None, &seen), Some(5));
    assert_eq!(pick_route_char(&[], Some(1), Some(1), &seen), None);
}
