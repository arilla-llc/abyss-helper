//! Оболочка Tauri 2 для Abyss Helper.
//!
//! Окна: `overlay` (прозрачное, поверх всех) и `main` (статистика, скрыто по умолчанию).
//! Фоновый поток раз в 700 мс вызывает `Engine::poll()` и рассылает событие `snapshot`.
//!
//! # Команды для JS (`invoke` из `@tauri-apps/api/core`)
//!
//! В Tauri 2 имена аргументов команд в JS — camelCase (Rust `char_id` → JS `charId`):
//!
//! ```ts
//! invoke<Snapshot>("get_snapshot")
//! invoke<RunSummary[]>("get_runs", { limit: 50, offset: 0, charId: null, tier: null }) // все необязательные
//! invoke<Stats>("get_stats", { charId: null, days: 30, tier: null })          // все необязательные
//! invoke<Settings>("get_settings")
//! invoke<void>("save_settings", { settings })            // применяет settings.logs_dir
//! invoke<void>("set_logs_dir", { path: "C:\\..." })     // path: string | null (null = по умолчанию)
//! invoke<string | null>("pick_logs_dir")                  // диалог выбора папки; null = отмена
//! invoke<void>("next_room", { charId: 90000001 })
//! invoke<void>("set_current_filament", { filament: { tier: 5, weather: "Electrical" } | null, charId? })
//!     // «сейчас жгу»; с charId — закрепить за идущим забегом этого персонажа, без — за всеми идущими
//! invoke<boolean>("set_run_tier", { runId, tier: 5 | null, weather: "Electrical" | null })  // null — авто
//! invoke<void>("set_overlay_visible", { visible: false })  // также шлёт событие "overlay_visible"
//! invoke<boolean>("overlay_visible")
//! invoke<void>("set_click_through", { enabled: true })    // также шлёт событие "click_through"
//! invoke<void>("open_main")
//! invoke<void>("open_overlay")
//! invoke<string>("export_runs")                           // JSON всех забегов
//! invoke<ProfitReport>("get_profit", { days: 30, charId: null, mode: "earned", tier: null }) // все необязательные; mode: "earned" | "cash"
//! invoke<EsiCharacter>("esi_login")                       // вход через EVE SSO в браузере (до 5 мин)
//! invoke<EsiCharacter[]>("esi_characters")              // .history — загруженная история продаж
//! invoke<{ builtin_client_id: boolean; default_contact: string }>("esi_app_info") // встроенный Client ID
//! invoke<void>("esi_logout", { charId })
//! invoke<EsiCharacter[]>("esi_sync_now")                  // не чаще, чем позволяет кэш ESI
//! invoke<boolean>("set_group_split", { groupId, mode: "split" | "own" | null, remember: true }) // лут группы своих окон
//! invoke<boolean>("set_run_share", { runId, size: 3 | null }) // сколько человек делили лут (доля 1/N), 1..3
//! invoke<{ id, name } | null>("pick_sound_file")          // свой звук: диалог (WAV/MP3/OGG ≤ 2 МБ) → копия в app_data/sounds; null = отмена
//!     // ошибки: "too_big" | "bad_type"; в настройки (sounds.custom) id добавляет интерфейс
//! invoke<ArrayBuffer>("read_sound", { id })               // байты своего звука (сырой ответ IPC) → decodeAudioData
//! invoke<void>("delete_sound", { id })                    // удалить файл своего звука
//! // обмен результатами (все запросы к серверу — из Rust; ошибки — коды: no_server, bad_server_url,
//! // not_connected, name_taken, name_invalid: …, unauthorized: …, forbidden, rate_limited, unavailable,
//! // quota_hour | quota_day | quota_total (квота забегов на сервере: забег не принят, повторов не будет),
//! // network: …, server: …, esi: …, not_shareable)
//! invoke<ShareInfo>("share_info")
//! invoke<ShareInfo>("share_connect", { charId, mode? })    // access-токен персонажа уходит ОДИН раз → API-ключ;
//!                                                         // mode: "off" | "ask" | "always" — режим после подключения
//! invoke<void>("share_disconnect")                        // DELETE /v1/auth/key, ключ удаляется
//! invoke<ShareInfo>("share_set_name", { name: "Nick" | null }) // PATCH /v1/me (409 → name_taken)
//! invoke<object>("share_me")                              // GET /v1/me — что хранится на сервере
//! invoke<void>("share_delete_me")                         // DELETE /v1/me — удалить мои данные на сервере
//! invoke<void>("share_answer", { runIds, answer: "all" | "noloot" | "no" | "always" }) // вопрос / «Поделиться»
//! invoke<{ packet }>("share_preview", { runId, blocks })    // что уйдёт: пакет забега с этими блоками (без сети)
//! invoke<void>("share_send", { runIds, blocks })            // ручная отправка с блоками ИМЕННО для этих забегов
//! invoke<Record<string, { status, error, sent }>>("share_statuses")
//! invoke<void>("share_open_site")                         // открыть сайт сервера в браузере
//! // «Поддержать ISK»: имя персонажа донатов — константа сборки или /v1/site сервера; ссылки — только https
//! invoke<{ character_name, boosty_url, github_sponsors_url }>("donate_info")
//! invoke<boolean>("donate_open_in_game", { charId })      // ESI /ui/openwindow/information/; без права — вход (true)
//! invoke<void>("donate_open_link", { kind: "boosty" | "github" })
//! // мультибокс (только Windows; иначе supported = false / ошибка "not_supported"). Программа НИКОГДА не
//! // отправляет в окна EVE ввод — только миниатюры и смена активного окна по нажатию пользователя.
//! invoke<MbState>("mb_state")                              // окна EVE, миниатюры, ошибки хоткеев
//! invoke<void>("mb_activate", { id })                      // «Перейти»: сделать окно EVE активным
//! invoke<void>("mb_reset_layout")                          // расставить миниатюры по умолчанию
//! // только из окон-миниатюр (mbthumb-*):
//! invoke<void>("mb_thumb_slot", { x, y, w, h })            // где рисовать DWM-миниатюру (физ. px)
//! invoke<void>("mb_thumb_click")                           // клик — активировать её окно EVE
//! invoke<void>("mb_thumb_drag")                            // перетаскивание (если не закреплено)
//! invoke<void>("mb_thumb_resize")                          // размер за угол (если не закреплено)
//! // «Системы» (0.5.0): карта вшита (SDE), активность — публичный ESI, 2 запроса в час; всё только локально
//! invoke<SystemHit[]>("systems_search", { query: "Jit" })  // автодополнение базы
//! invoke<SystemsView>("systems_view", { query: { base, radius, only_highsec, min_sec, only_station, highsec_route } })
//! invoke<SystemHours | null>("system_hours", { systemId })  // тихие часы: по часам суток UTC за 30 дней
//! invoke<RouteInfo>("systems_route_info")                   // кому ставить маршрут: персонажи ESI и выбор по умолчанию
//! invoke<RouteDone>("systems_route", { systemId, charId })  // «Маршрут в игре»: 1 запрос ESI; без права — вход (logged)
//! ```
//!
//! # События (`listen` из `@tauri-apps/api/event`)
//! - `snapshot` — `Snapshot`, каждые ~700 мс во все окна;
//! - `click_through` — `boolean`, после Ctrl+Shift+A или `set_click_through`;
//! - `overlay_visible` — `boolean`, после Ctrl+Shift+O, крестика, трея или `set_overlay_visible`;
//! - `esi_status` — `EsiCharacter[]`, после каждой фоновой синхронизации ESI;
//! - `cargo_copy` — `CargoOutcome`, после копии трюма (Ctrl+C в инвентаре EVE): трюм запомнен / лут забега;
//! - `share_changed` — без данных: очередь обмена изменилась (отправлено, ошибка, нужно переподключить);
//! - `mb_state` — `MbState` мультибокса, когда изменилось (окна EVE, активное, бой для подписей);
//! - `systems_changed` — без данных: сохранён новый почасовой снимок активности систем.

mod clipboard;
mod esi;
mod multibox;
pub mod share;
mod sounds;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use abyss_core::{
    CurrentFilament, Engine, EsiCharacter, Fit, ProfitReport, RunSummary, Settings,
    Snapshot, Stats,
};
use esi::EsiService;
use share::{ShareInfo, ShareService};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::Wry;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, ShortcutState};
use tauri_plugin_opener::OpenerExt;

const POLL_INTERVAL: Duration = Duration::from_millis(700);
const CLICK_THROUGH_SHORTCUT: &str = "ctrl+shift+a";
const OVERLAY_SHORTCUT: &str = "ctrl+shift+o";
/// Сочетания оверлея — мультибоксу их не отдаём.
const RESERVED_SHORTCUTS: [&str; 2] = [CLICK_THROUGH_SHORTCUT, OVERLAY_SHORTCUT];

// ---------------------------------------------------------------- состояние

struct AppState {
    engine: Mutex<Engine>,
    settings: Mutex<Settings>,
    data_dir: PathBuf,
    click_through: AtomicBool,
    /// Последняя позиция оверлея, ещё не записанная на диск.
    pending_overlay_pos: Mutex<Option<WinPos>>,
    /// Оверлей скрыт (крестик / трей / Ctrl+Shift+O) — запоминается в overlay.json.
    overlay_hidden: AtomicBool,
    /// Пункт трея «Показать/Скрыть оверлей» — текст меняется вместе с видимостью.
    tray_overlay_item: Mutex<Option<MenuItem<Wry>>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct WinPos {
    x: i32,
    y: i32,
}

/// `overlay.json`: позиция и видимость оверлея (старый формат — только x, y).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct OverlayFile {
    #[serde(default)]
    x: Option<i32>,
    #[serde(default)]
    y: Option<i32>,
    #[serde(default)]
    hidden: bool,
}

impl OverlayFile {
    fn pos(&self) -> Option<WinPos> {
        Some(WinPos { x: self.x?, y: self.y? })
    }
}

impl AppState {
    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }
    fn overlay_pos_path(&self) -> PathBuf {
        self.data_dir.join("overlay.json")
    }
    fn sounds_dir(&self) -> PathBuf {
        self.data_dir.join("sounds")
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    // Пишем через временный файл, чтобы не получить обрезанный JSON при падении.
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn resolve_logs_dir(settings: &Settings) -> Option<PathBuf> {
    settings
        .logs_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(Engine::default_logs_dir)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Паника в другом потоке не должна навсегда блокировать приложение.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- команды

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    let snap = lock(&state.engine).snapshot();
    // скрытый персонаж вошёл в абисс — значит, он в деле: снова показывать
    let mut settings = lock(&state.settings);
    let before = settings.hidden_chars.len();
    settings.hidden_chars.retain(|id| !snap.chars.iter().any(|c| c.char_id == *id && c.run.is_some()));
    if settings.hidden_chars.len() != before {
        if let Err(e) = write_json(&state.settings_path(), &*settings) {
            eprintln!("настройки: {e}");
        }
    }
    snap
}

#[tauri::command]
fn get_runs(
    state: State<'_, AppState>,
    limit: Option<u32>,
    offset: Option<u32>,
    char_id: Option<u64>,
    tier: Option<u8>,
) -> Vec<RunSummary> {
    lock(&state.engine).runs_tier(limit.unwrap_or(50), offset.unwrap_or(0), char_id, tier)
}

#[tauri::command]
fn get_stats(
    state: State<'_, AppState>,
    char_id: Option<u64>,
    days: Option<u32>,
    tier: Option<u8>,
) -> Stats {
    lock(&state.engine).stats_tier(char_id, days, tier)
}

#[derive(Debug, Clone, Deserialize)]
struct FilamentPick {
    tier: u8,
    weather: String,
}

/// «Сейчас жгу»: сохраняет в настройки (с моментом выбора) и закрепляет за идущими забегами —
/// одного персонажа (`char_id`) или всех. `filament: null` — сбросить.
#[tauri::command]
fn set_current_filament(
    state: State<'_, AppState>,
    filament: Option<FilamentPick>,
    char_id: Option<u64>,
) -> Result<(), String> {
    let cf = match filament {
        Some(f) => {
            if f.tier > 6 {
                return Err("тир должен быть 0–6".into());
            }
            let weather = abyss_core::tiers::norm_weather(&f.weather)
                .ok_or_else(|| format!("неизвестный тип погоды: {}", f.weather))?;
            let since = chrono::Utc::now().naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string();
            Some(CurrentFilament { tier: f.tier, weather, since: Some(since) })
        }
        None => None,
    };
    let mut settings = lock(&state.settings).clone();
    settings.current_filament = cf.clone();
    write_json(&state.settings_path(), &settings)?;
    *lock(&state.settings) = settings;
    let mut engine = lock(&state.engine);
    engine.set_current_filament(cf.as_ref());
    engine.pin_filament(char_id, cf.map(|c| (c.tier, c.weather)));
    Ok(())
}

/// Ручной тир прошлого забега (вкладка «Забеги»). `tier: null` — вернуть автоматический.
#[tauri::command]
fn set_run_tier(
    state: State<'_, AppState>,
    run_id: String,
    tier: Option<u8>,
    weather: Option<String>,
) -> Result<bool, String> {
    if tier.is_some_and(|t| t > 6) {
        return Err("тир должен быть 0–6".into());
    }
    lock(&state.engine).set_run_tier(&run_id, tier, weather.as_deref())
}

/// Лут группы своих окон: `split` — делить поровну, `own` — у каждого свой, `null` — сбросить.
/// `remember` — запомнить для этой связки персонажей (по умолчанию да).
#[tauri::command]
fn set_group_split(
    state: State<'_, AppState>,
    group_id: String,
    mode: Option<String>,
    remember: Option<bool>,
) -> Result<bool, String> {
    if mode.as_deref().is_some_and(|m| m != "split" && m != "own") {
        return Err("mode: split | own | null".into());
    }
    lock(&state.engine).set_group_split(&group_id, mode.as_deref(), remember.unwrap_or(true))
}

/// Сколько человек делили лут забега (вместе с пользователем): доля 1/N. `null` — сбросить.
/// В абисс входит максимум 3 корабля: допустимо 1–3; большее значение ядро приводит к 3 (`MAX_PARTY`).
#[tauri::command]
fn set_run_share(state: State<'_, AppState>, run_id: String, size: Option<u32>) -> Result<bool, String> {
    if size == Some(0) {
        return Err("size: 1–3".into());
    }
    lock(&state.engine).set_run_share(&run_id, size)
}

#[tauri::command]
fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    apply_overlay_visible(&app, visible)
}

#[tauri::command]
fn overlay_visible(state: State<'_, AppState>) -> bool {
    !state.overlay_hidden.load(Ordering::SeqCst)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    lock(&state.settings).clone()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    esi: State<'_, Arc<EsiService>>,
    settings: Settings,
) -> Result<(), String> {
    esi.apply_settings(&settings)?;
    let new_dir = resolve_logs_dir(&settings);
    {
        let mut engine = lock(&state.engine);
        engine.set_current_filament(settings.current_filament.as_ref());
        // «начало учёта» и оценка по истории — сразу во все отчёты
        engine.set_report_opts(abyss_core::ReportOpts::of(&settings));
        if engine.logs_dir() != new_dir {
            engine.set_logs_dir(new_dir);
        }
    }
    write_json(&state.settings_path(), &settings)?;
    if let Some(main) = app.get_webview_window("main") {
        apply_window_theme(&main, &settings);
    }
    let hotkeys_changed = {
        let old = &lock(&state.settings).multibox;
        let m = &settings.multibox;
        old.chars != m.chars || old.hotkey_next != m.hotkey_next || old.hotkey_prev != m.hotkey_prev || old.hotkey_hit != m.hotkey_hit
    };
    *lock(&state.settings) = settings;
    if hotkeys_changed {
        multibox::apply_hotkeys(&app, &RESERVED_SHORTCUTS);
    }
    Ok(())
}

/// Тема окна ОС (заголовок и рамка Windows) — из Rust, чтобы не давать JS права `set_theme`.
/// Интерфейс красит себя сам (`data-theme`); оверлей без рамки — не трогаем.
fn apply_window_theme(w: &WebviewWindow, settings: &Settings) {
    let theme = settings.window_dark().map(|dark| if dark { tauri::Theme::Dark } else { tauri::Theme::Light });
    if let Err(e) = w.set_theme(theme) {
        eprintln!("тема окна: {e}");
    }
}

#[tauri::command]
fn set_logs_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    esi: State<'_, Arc<EsiService>>,
    path: Option<String>,
) -> Result<(), String> {
    let mut settings = lock(&state.settings).clone();
    settings.logs_dir = path.filter(|p| !p.trim().is_empty());
    save_settings(app, state, esi, settings)
}

/// Диалог выбора папки логов. Только выбирает — применять через `set_logs_dir`/`save_settings`.
/// async: блокирующий диалог не должен держать главный поток.
#[tauri::command]
async fn pick_logs_dir(app: AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    let start = lock(&state.engine)
        .logs_dir()
        .or_else(Engine::default_logs_dir);
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Папка логов EVE (содержит Chatlogs и Gamelogs)");
    if let Some(dir) = start.filter(|d| d.exists()) {
        dialog = dialog.set_directory(dir);
    }
    if let Some(main) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&main);
    }
    dialog
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string())
}

/// Свой звук уведомления: диалог выбора файла (права `dialog` у JS нет), проверка и копия в `app_data/sounds`.
/// Возвращает id и имя; `None` — отмена. Ошибки — коды `too_big` / `bad_type`.
#[tauri::command]
async fn pick_sound_file(app: AppHandle) -> Result<Option<sounds::Imported>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Свой звук уведомления (WAV, MP3, OGG — до 2 МБ)")
        .add_filter("Audio (WAV, MP3, OGG)", &sounds::EXTS);
    if let Some(main) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&main);
    }
    let Some(path) = dialog.blocking_pick_file().and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let dir = app.state::<AppState>().sounds_dir();
    sounds::import(&path, &dir).map(Some)
}

/// Байты своего звука — сырым ответом IPC (в JS — `ArrayBuffer`), без asset protocol.
#[tauri::command]
fn read_sound(state: State<'_, AppState>, id: String) -> Result<tauri::ipc::Response, String> {
    sounds::read(&state.sounds_dir(), &id).map(tauri::ipc::Response::new)
}

#[tauri::command]
fn delete_sound(state: State<'_, AppState>, id: String) -> Result<(), String> {
    sounds::delete(&state.sounds_dir(), &id)
}

#[tauri::command]
fn next_room(state: State<'_, AppState>, char_id: u64) {
    lock(&state.engine).next_room(char_id);
}

#[tauri::command]
fn set_click_through(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_click_through(&app, enabled)
}

#[tauri::command]
fn open_main(app: AppHandle) -> Result<(), String> {
    show_window(&app, "main")
}

#[tauri::command]
fn open_overlay(app: AppHandle) -> Result<(), String> {
    apply_overlay_visible(&app, true)?;
    show_window(&app, "overlay")
}

#[tauri::command]
fn export_runs(state: State<'_, AppState>) -> String {
    lock(&state.engine).export_runs()
}

#[tauri::command]
fn get_profit(state: State<'_, AppState>, days: Option<u32>, char_id: Option<u64>, mode: Option<String>, tier: Option<u8>) -> ProfitReport {
    let q = abyss_core::ProfitQuery { days, mode: abyss_core::ProfitMode::parse(mode.as_deref()), tier };
    lock(&state.engine).profit(char_id, q)
}

/// Сетевые и долгие операции ESI — в пуле блокирующих задач, не в async-рантайме.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn esi_login(
    app: AppHandle,
    esi: State<'_, Arc<EsiService>>,
) -> Result<EsiCharacter, String> {
    let esi = esi.inner().clone();
    blocking(move || {
        esi.login(|url| {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|e| format!("не удалось открыть браузер: {e}"))
        })
    })
    .await
}

#[tauri::command]
fn esi_app_info(esi: State<'_, Arc<EsiService>>) -> esi::EsiAppInfo {
    esi.app_info()
}

#[tauri::command]
fn esi_characters(esi: State<'_, Arc<EsiService>>) -> Vec<EsiCharacter> {
    esi.characters()
}

#[tauri::command]
fn esi_logout(esi: State<'_, Arc<EsiService>>, char_id: u64) -> Result<(), String> {
    esi.logout(char_id)
}

#[tauri::command]
async fn esi_sync_now(esi: State<'_, Arc<EsiService>>) -> Result<Vec<EsiCharacter>, String> {
    let esi = esi.inner().clone();
    blocking(move || Ok(esi.sync_now())).await
}

/// Фит по хэшу (таблица `fits`).
#[tauri::command]
fn get_fit(state: State<'_, AppState>, fit_hash: String) -> Option<Fit> {
    lock(&state.engine).fit(&fit_hash)
}

/// Текущий фит персонажа: последний корабль (ESI) + последний снимок ассетов. `null` — нет данных.
#[tauri::command]
async fn get_current_fit(
    esi: State<'_, Arc<EsiService>>,
    char_id: u64,
) -> Result<Option<Fit>, String> {
    let esi = esi.inner().clone();
    blocking(move || esi.current_fit(char_id)).await
}

// ---------------------------------------------------------------- обмен результатами

/// Изменить настройки из Rust (обмен включён/выключен, режим «всегда», имя) и записать settings.json.
fn update_settings(state: &AppState, f: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let mut g = lock(&state.settings);
    let mut next = g.clone();
    f(&mut next);
    write_json(&state.settings_path(), &next)?;
    *g = next.clone();
    Ok(next)
}

fn share_info_of(app: &AppHandle) -> ShareInfo {
    let state = app.state::<AppState>();
    let sharing = lock(&state.settings).sharing.clone();
    let counts = lock(&state.engine).store().share_counts();
    app.state::<Arc<ShareService>>().info(&sharing, counts)
}

/// Адрес сервера и ключ для него; нет — `no_server` / `not_connected`.
fn share_key(app: &AppHandle) -> Result<(share::Client, String), String> {
    let sharing = lock(&app.state::<AppState>().settings).sharing.clone();
    let url = share::effective_url(&sharing)?.ok_or("no_server")?;
    let kf = app.state::<Arc<ShareService>>().key_for(&url).ok_or("not_connected")?;
    let key = kf.api_key()?;
    Ok((share::Client::new(&url)?, key))
}

#[tauri::command]
fn share_info(app: AppHandle) -> ShareInfo {
    share_info_of(&app)
}

/// «Включить обмен»: access-токен выбранного персонажа (ESI, при необходимости обновляется) уходит один раз
/// в `POST /v1/auth/eve`, в ответ — свой API-ключ сервера (хранится зашифрованным, как токены ESI).
#[tauri::command]
async fn share_connect(app: AppHandle, char_id: u64, mode: Option<String>) -> Result<ShareInfo, String> {
    // режим после подключения: выбранный в «Настройках» или `off` при подключении из ручной отправки —
    // чтобы подключение само по себе не включало ни вопрос, ни автоотправку
    if mode.as_deref().is_some_and(|m| !share::MODES.contains(&m)) {
        return Err("mode: off | ask | always".into());
    }
    blocking(move || {
        let state = app.state::<AppState>();
        let svc = app.state::<Arc<ShareService>>().inner().clone();
        let esi = app.state::<Arc<EsiService>>().inner().clone();
        let sharing = lock(&state.settings).sharing.clone();
        let url = share::effective_url(&sharing)?.ok_or("no_server")?;
        let name = esi.characters().into_iter().find(|c| c.char_id == char_id).ok_or("esi: not connected")?.name;
        let client = share::Client::new(&url)?;
        let out = {
            let token = esi.access_token(char_id).map_err(|e| format!("esi: {e}"))?;
            client.auth(&token).map_err(|r| r.err_code())?
        };
        let prev = svc.key_for(&url);
        svc.set_key(Some(share::KeyFile::new(&url, &out.api_key, &out, char_id, &name)?))?;
        // прежний ключ больше не нужен — отозвать (не вышло — сервер сам отзовёт лишние)
        if let Some(k) = prev.as_ref().and_then(|p| p.api_key().ok()) {
            let _ = client.delete_key(&k);
        }
        // новый аккаунт / другой персонаж — прежние отметки «отправлено» к нему не относятся
        if out.created || prev.is_some_and(|p| p.char_id != char_id) {
            lock(&state.engine).store().share_clear()?;
        }
        update_settings(&state, |s| {
            s.sharing.enabled = true;
            s.sharing.display_name = out.display_name.clone();
            if let Some(m) = &mode {
                s.sharing.mode = m.clone();
            }
        })?;
        svc.wake();
        app.emit("share_changed", ()).ok();
        Ok(share_info_of(&app))
    })
    .await
}

/// «Отключить»: отозвать ключ на сервере (`DELETE /v1/auth/key`) и забыть его. Данные на сервере остаются.
#[tauri::command]
async fn share_disconnect(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        if let Ok((client, key)) = share_key(&app) {
            let _ = client.delete_key(&key);
        }
        app.state::<Arc<ShareService>>().set_key(None)?;
        update_settings(&app.state::<AppState>(), |s| s.sharing.enabled = false)?;
        app.emit("share_changed", ()).ok();
        Ok(())
    })
    .await
}

/// Отображаемое имя (`PATCH /v1/me`); `null`/пусто — снова псевдоним. 409 — `name_taken`.
#[tauri::command]
async fn share_set_name(app: AppHandle, name: Option<String>) -> Result<ShareInfo, String> {
    blocking(move || {
        let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        let (client, key) = share_key(&app)?;
        let svc = app.state::<Arc<ShareService>>();
        match client.patch_name(&key, name.as_deref()) {
            share::Res::Ok(v) => {
                svc.update_names(&v);
                let dn = v.get("display_name").and_then(|x| x.as_str()).map(String::from);
                update_settings(&app.state::<AppState>(), |s| s.sharing.display_name = dn)?;
                Ok(share_info_of(&app))
            }
            share::Res::Api { status: 409, .. } => Err("name_taken".into()),
            share::Res::Api { status: 422, message, details, .. } => Err(format!("name_invalid: {}", if details.is_empty() { message } else { details.join("; ") })),
            r => {
                svc.note(&r);
                Err(r.err_code())
            }
        }
    })
    .await
}

/// «Что хранится»: `GET /v1/me`.
#[tauri::command]
async fn share_me(app: AppHandle) -> Result<serde_json::Value, String> {
    blocking(move || {
        let (client, key) = share_key(&app)?;
        match client.me(&key) {
            share::Res::Ok(v) => Ok(v),
            r => {
                app.state::<Arc<ShareService>>().note(&r);
                Err(r.err_code())
            }
        }
    })
    .await
}

/// «Удалить мои данные на сервере» (`DELETE /v1/me`): аккаунт, забеги, фиты, ключи. Локально — забыть ключ и отметки.
#[tauri::command]
async fn share_delete_me(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let (client, key) = share_key(&app)?;
        let svc = app.state::<Arc<ShareService>>();
        match client.delete_me(&key) {
            share::Res::Ok(_) => {
                svc.set_key(None)?;
                let state = app.state::<AppState>();
                lock(&state.engine).store().share_clear()?;
                update_settings(&state, |s| {
                    s.sharing.enabled = false;
                    s.sharing.display_name = None;
                })?;
                app.emit("share_changed", ()).ok();
                Ok(())
            }
            r => {
                svc.note(&r);
                Err(r.err_code())
            }
        }
    })
    .await
}

/// Ответ на «Поделиться забегом?» и кнопка «Поделиться» в «Забегах»: `all` — выбранные блоки, `noloot` — без
/// лута, `no` — не отправлять, `always` — отправлять всегда (режим) и этот тоже.
#[tauri::command]
fn share_answer(app: AppHandle, run_ids: Vec<String>, answer: String) -> Result<(), String> {
    if !["all", "noloot", "no", "always"].contains(&answer.as_str()) {
        return Err("answer: all | noloot | no | always".into());
    }
    let state = app.state::<AppState>();
    let svc = app.state::<Arc<ShareService>>();
    let mut sharing = lock(&state.settings).sharing.clone();
    let now = chrono::Utc::now().timestamp();
    if answer == "no" {
        let engine = lock(&state.engine);
        for id in &run_ids {
            engine.store().share_decline(id, now)?;
        }
        return Ok(());
    }
    let url = share::effective_url(&sharing)?.ok_or("no_server")?;
    if !sharing.enabled || svc.key_for(&url).is_none() {
        return Err("not_connected".into());
    }
    if answer == "always" {
        sharing = update_settings(&state, |s| s.sharing.mode = "always".into())?.sharing;
    }
    let blocks = share::blocks_for(&answer, &sharing);
    let mut ok = 0;
    {
        let engine = lock(&state.engine);
        for id in &run_ids {
            if engine.store().share_enqueue(id, &blocks, now).is_ok() {
                ok += 1;
            }
        }
    }
    svc.wake();
    app.emit("share_changed", ()).ok();
    if ok == 0 && !run_ids.is_empty() {
        return Err("not_shareable".into());
    }
    Ok(())
}

/// Предпросмотр ручной отправки: пакет забега с выбранными блоками — ровно то, что уйдёт на сервер
/// (с `client_version`). Сети не касается; подключение не нужно. `not_shareable` — забег идёт или его нет.
#[tauri::command]
fn share_preview(state: State<'_, AppState>, run_id: String, blocks: abyss_core::ShareBlocks) -> Result<serde_json::Value, String> {
    let mut packet = lock(&state.engine).store().share_packet(&run_id, &blocks).ok_or("not_shareable")?;
    packet["client_version"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
    Ok(serde_json::json!({ "packet": packet }))
}

/// Ручная отправка («Забеги» → «Поделиться…»): поставить забеги в очередь с блоками, выбранными именно для
/// них (настройки не меняются). Работает в любом режиме; сервер не подключён — `not_connected`.
/// Блоки запоминаются за забегом: при пересборке пакета (лут пришёл позже) уйдут те же.
#[tauri::command]
fn share_send(app: AppHandle, run_ids: Vec<String>, blocks: abyss_core::ShareBlocks) -> Result<(), String> {
    let state = app.state::<AppState>();
    let svc = app.state::<Arc<ShareService>>();
    let sharing = lock(&state.settings).sharing.clone();
    let url = share::effective_url(&sharing)?.ok_or("no_server")?;
    if !sharing.enabled || svc.key_for(&url).is_none() {
        return Err("not_connected".into());
    }
    let now = chrono::Utc::now().timestamp();
    let ok = {
        let engine = lock(&state.engine);
        run_ids.iter().filter(|id| engine.store().share_enqueue(id, &blocks, now).is_ok()).count()
    };
    svc.wake();
    app.emit("share_changed", ()).ok();
    if ok == 0 && !run_ids.is_empty() {
        return Err("not_shareable".into());
    }
    Ok(())
}

#[tauri::command]
fn share_statuses(state: State<'_, AppState>) -> serde_json::Map<String, serde_json::Value> {
    share::statuses(lock(&state.engine).store())
}

/// «Посмотреть общую статистику»: сайт сервера в браузере (ссылки наружу — только из Rust).
#[tauri::command]
fn share_open_site(app: AppHandle) -> Result<(), String> {
    let sharing = lock(&app.state::<AppState>().settings).sharing.clone();
    let url = share::effective_url(&sharing)?.ok_or("no_server")?;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Фоновая отправка (поток `share-sync`, своё соединение SQLite): раз в 30 с или сразу после ответа/подключения.
fn spawn_share(app: AppHandle, db_path: PathBuf) {
    std::thread::Builder::new()
        .name("share-sync".into())
        .spawn(move || {
            let svc = app.state::<Arc<ShareService>>().inner().clone();
            let mut store: Option<abyss_core::store::Store> = None;
            let mut client: Option<share::Client> = None;
            let version = env!("CARGO_PKG_VERSION");
            loop {
                svc.sleep();
                let sharing = lock(&app.state::<AppState>().settings).sharing.clone();
                if !sharing.enabled {
                    continue;
                }
                let Ok(Some(url)) = share::effective_url(&sharing) else { continue };
                if !svc.ready(&url) {
                    continue;
                }
                let Some(key) = svc.key_for(&url).and_then(|k| k.api_key().ok()) else {
                    svc.mark_reconnect();
                    app.emit("share_changed", ()).ok();
                    continue;
                };
                if store.is_none() {
                    match abyss_core::store::Store::open(&db_path) {
                        Ok(s) => store = Some(s),
                        Err(e) => {
                            eprintln!("обмен: база: {e}");
                            continue;
                        }
                    }
                }
                if client.as_ref().is_none_or(|c| c.base() != url) {
                    client = share::Client::new(&url).ok();
                }
                let (Some(st), Some(cl)) = (store.as_ref(), client.as_ref()) else { continue };
                let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    share::tick(st, cl, &key, &sharing, version, chrono::Utc::now().timestamp())
                }));
                match o {
                    Ok(o) => {
                        svc.apply_tick(&o);
                        if o.sent > 0 || o.unauthorized || o.forbidden || o.last_error.is_some() {
                            app.emit("share_changed", ()).ok();
                        }
                    }
                    Err(_) => eprintln!("обмен: panic"),
                }
            }
        })
        .expect("не удалось запустить поток обмена");
}

// ---------------------------------------------------------------- «Системы»

/// Автодополнение базы по имени (вшитая карта, без сети).
#[tauri::command]
fn systems_search(query: String) -> Vec<abyss_core::systems::SystemHit> {
    abyss_core::systems::map().search(&query, 12)
}

/// Таблица систем вокруг базы с активностью из накопленной истории.
#[tauri::command]
fn systems_view(state: State<'_, AppState>, query: abyss_core::systems::SystemsQuery) -> abyss_core::systems::SystemsView {
    let now = chrono::Utc::now().naive_utc();
    abyss_core::systems::view(lock(&state.engine).store(), &query, now)
}

/// «Тихие часы» системы: прыжки и убийства по часам суток (UTC) за 30 дней.
#[tauri::command]
fn system_hours(state: State<'_, AppState>, system_id: u32) -> Option<abyss_core::systems::SystemHours> {
    let now = chrono::Utc::now().naive_utc();
    abyss_core::systems::system_hours(lock(&state.engine).store(), system_id, now)
}

/// Персонаж, которому можно поставить маршрут.
#[derive(Debug, Clone, serde::Serialize)]
struct RouteChar {
    char_id: u64,
    name: String,
    /// Право `esi-ui.write_waypoint.v1` уже выдано (иначе первое нажатие — вход EVE с этим правом).
    granted: bool,
}

/// «Маршрут в игре»: подключённые персонажи (с действующим входом) и кому ставить по умолчанию.
#[derive(Debug, Clone, serde::Serialize)]
struct RouteInfo {
    chars: Vec<RouteChar>,
    default_id: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct RouteDone {
    /// Понадобился вход EVE (право выдано сейчас).
    logged: bool,
    char_id: u64,
    char_name: String,
    system: String,
}

/// Кому ставить маршрут: запомненный выбор → активное (последнее активное) окно EVE → последний по логам.
#[tauri::command]
fn systems_route_info(app: AppHandle, esi: State<'_, Arc<EsiService>>) -> RouteInfo {
    let chars: Vec<RouteChar> = esi
        .characters()
        .into_iter()
        .filter(|c| c.error.is_none())
        .map(|c| RouteChar { granted: c.scopes.iter().any(|s| s == abyss_core::esi::SCOPE_UI_WAYPOINT), char_id: c.char_id, name: c.name })
        .collect();
    let state = app.state::<AppState>();
    let saved = lock(&state.settings).systems.route_char;
    // движок бывает занят разбором логов — тогда без «последнего по логам»
    let seen = state.engine.try_lock().map(|e| e.chars_last_seen()).unwrap_or_default();
    let ids: Vec<u64> = chars.iter().map(|c| c.char_id).collect();
    let default_id = abyss_core::esi::pick_route_char(&ids, saved, multibox::last_eve_char(&app), &seen);
    RouteInfo { chars, default_id }
}

/// «Маршрут в игре»: проложить маршрут до системы в клиенте EVE персонажа `char_id` — один запрос ESI
/// `POST /ui/autopilot/waypoint/` (прежние точки сбрасываются). Права `esi-ui.write_waypoint.v1` нет — сначала
/// инкрементальный вход EVE SSO (текущие права + это), потом запрос. Система — только из вшитой карты.
/// Выбор персонажа запоминается. Ошибки: `bad_system`, `need_scope`, `not_in_game: …`, `rate_limited`, `network: …`.
#[tauri::command]
async fn systems_route(app: AppHandle, esi: State<'_, Arc<EsiService>>, system_id: u32, char_id: u64) -> Result<RouteDone, String> {
    let esi = esi.inner().clone();
    blocking(move || {
        let system = abyss_core::systems::map().get(system_id).ok_or("bad_system")?.name.clone();
        let mut who = char_id;
        let mut logged = false;
        if !esi.has_waypoint_scope(char_id) {
            let c = esi.grant_waypoint_scope(char_id, |url| {
                app.opener().open_url(url, None::<&str>).map_err(|e| format!("не удалось открыть браузер: {e}"))
            })?;
            who = c.char_id;
            logged = true;
            app.emit("esi_status", esi.characters()).ok();
        }
        esi.set_waypoint(who, system_id)?;
        let _ = update_settings(&app.state::<AppState>(), |s| s.systems.route_char = Some(who));
        let char_name = esi.characters().into_iter().find(|c| c.char_id == who).map(|c| c.name).unwrap_or_default();
        Ok(RouteDone { logged, char_id: who, char_name, system })
    })
    .await
}

/// Фоновый сбор активности систем (поток `systems-sync`, своё соединение SQLite): раз в минуту проверяет срок,
/// запросы — только когда истёк кэш ESI (2 запроса в час), без авторизации. Выключается в «Системах».
fn spawn_systems(app: AppHandle, db_path: PathBuf) {
    std::thread::Builder::new()
        .name("systems-sync".into())
        .spawn(move || {
            let mut store: Option<abyss_core::store::Store> = None;
            let mut http: Option<(Option<String>, esi::http::ReqwestHttp)> = None;
            loop {
                let (collect, contact) = {
                    let st = app.state::<AppState>();
                    let s = lock(&st.settings);
                    (s.systems.collect, s.esi_contact.clone())
                };
                if collect {
                    if store.is_none() {
                        store = abyss_core::store::Store::open(&db_path).map_err(|e| eprintln!("системы: база: {e}")).ok();
                    }
                    if http.as_ref().is_none_or(|(c, _)| *c != contact) {
                        http = esi::http::ReqwestHttp::new(&esi::http::user_agent(contact.as_deref())).ok().map(|h| (contact.clone(), h));
                    }
                    if let (Some(st), Some((_, h))) = (store.as_ref(), http.as_ref()) {
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            abyss_core::systems::sync(&abyss_core::esi::Esi::new(h), st, chrono::Utc::now().naive_utc())
                        }));
                        match r {
                            Ok(r) => {
                                for (k, e) in &r.errors {
                                    eprintln!("системы: {k}: {e}");
                                }
                                if !r.saved.is_empty() {
                                    app.emit("systems_changed", ()).ok();
                                }
                            }
                            Err(_) => eprintln!("системы: panic"),
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        })
        .expect("не удалось запустить поток систем");
}

// ---------------------------------------------------------------- «Поддержать ISK»

/// Встроенные в сборку значения «Поддержать ISK» (build.rs: `DONATION_CHARACTER_NAME`, `BOOSTY_URL`, `GITHUB_SPONSORS_URL`).
const DONATION_CHARACTER_NAME: &str = env!("EMBED_DONATION_CHARACTER_NAME");
const BOOSTY_URL: &str = env!("EMBED_BOOSTY_URL");
const GITHUB_SPONSORS_URL: &str = env!("EMBED_GITHUB_SPONSORS_URL");

#[derive(Debug, Clone, Serialize, Default)]
struct DonateInfo {
    /// Имя персонажа для перевода ISK; `None` — кнопка скрыта.
    character_name: Option<String>,
    boosty_url: Option<String>,
    github_sponsors_url: Option<String>,
}

/// Ответ `/v1/site` сервера общей базы (если обмен настроен) — кэш на время работы.
static SITE_INFO: Mutex<Option<DonateInfo>> = Mutex::new(None);

fn nonempty(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

/// Ссылка наружу — только https.
fn https_only(s: Option<String>) -> Option<String> {
    s.filter(|u| url::Url::parse(u).is_ok_and(|x| x.scheme() == "https"))
}

fn donate_info_of(app: &AppHandle) -> DonateInfo {
    let mut d = DonateInfo {
        character_name: nonempty(DONATION_CHARACTER_NAME),
        boosty_url: nonempty(BOOSTY_URL),
        github_sponsors_url: nonempty(GITHUB_SPONSORS_URL),
    };
    if d.character_name.is_none() || d.boosty_url.is_none() || d.github_sponsors_url.is_none() {
        // сначала отпустить замок: внутри замыкания SITE_INFO берётся снова (иначе взаимная блокировка — команда
        // зависала навсегда, и кнопка «Поддержать ISK» не появлялась)
        let cached = lock(&SITE_INFO).clone();
        let site = cached.or_else(|| {
            let sharing = lock(&app.state::<AppState>().settings).sharing.clone();
            let url = share::effective_url(&sharing).ok().flatten()?;
            let v = match share::Client::new(&url).ok()?.site() {
                share::Res::Ok(v) => v,
                _ => return None,
            };
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).and_then(nonempty);
            let d = DonateInfo { character_name: s("donation_character_name"), boosty_url: s("boosty_url"), github_sponsors_url: s("github_sponsors_url") };
            *lock(&SITE_INFO) = Some(d.clone());
            Some(d)
        });
        if let Some(x) = site {
            d.character_name = d.character_name.or(x.character_name);
            d.boosty_url = d.boosty_url.or(x.boosty_url);
            d.github_sponsors_url = d.github_sponsors_url.or(x.github_sponsors_url);
        }
    }
    // имя персонажа EVE: 3..37 символов, буквы/цифры/пробел/'-
    d.character_name = d.character_name.filter(|n| (3..=37).contains(&n.chars().count()) && n.chars().all(|c| c.is_alphanumeric() || " '-".contains(c)));
    d.boosty_url = https_only(d.boosty_url);
    d.github_sponsors_url = https_only(d.github_sponsors_url);
    d
}

#[tauri::command]
async fn donate_info(app: AppHandle) -> Result<DonateInfo, String> {
    blocking(move || Ok(donate_info_of(&app))).await
}

/// «Открыть в игре»: окно информации о персонаже донатов в клиенте EVE выбранного персонажа. Права
/// `esi-ui.open_window.v1` нет — сначала инкрементальный вход EVE SSO (текущие права + это), потом окно.
/// Возвращает `true`, если понадобился вход. Ошибки: `not_in_game: …`, `need_scope`, `not_found`, `no_name`, …
#[tauri::command]
async fn donate_open_in_game(app: AppHandle, esi: State<'_, Arc<EsiService>>, char_id: u64) -> Result<bool, String> {
    let esi = esi.inner().clone();
    blocking(move || {
        let name = donate_info_of(&app).character_name.ok_or("no_name")?;
        let mut who = char_id;
        let mut logged = false;
        if !esi.has_ui_scope(char_id) {
            let c = esi.grant_ui_scope(char_id, |url| {
                app.opener().open_url(url, None::<&str>).map_err(|e| format!("не удалось открыть браузер: {e}"))
            })?;
            who = c.char_id;
            logged = true;
            app.emit("esi_status", esi.characters()).ok();
        }
        esi.open_info_window(who, &name)?;
        Ok(logged)
    })
    .await
}

/// Boosty / GitHub Sponsors — открыть ссылку из сборки или `/v1/site` (произвольный адрес из JS не принимается).
#[tauri::command]
async fn donate_open_link(app: AppHandle, kind: String) -> Result<(), String> {
    blocking(move || {
        let d = donate_info_of(&app);
        let url = match kind.as_str() {
            "boosty" => d.boosty_url,
            "github" => d.github_sponsors_url,
            _ => None,
        }
        .ok_or("no_link")?;
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
    })
    .await
}

// ---------------------------------------------------------------- окна

fn apply_click_through(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        overlay
            .set_ignore_cursor_events(enabled)
            .map_err(|e| e.to_string())?;
    }
    app.state::<AppState>()
        .click_through
        .store(enabled, Ordering::SeqCst);
    app.emit("click_through", enabled)
        .map_err(|e| e.to_string())
}

/// Показать/скрыть оверлей: окно, пункт трея, событие для UI, overlay.json.
fn apply_overlay_visible(app: &AppHandle, visible: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    if let Some(w) = app.get_webview_window("overlay") {
        if visible {
            w.show().map_err(|e| e.to_string())?;
        } else {
            w.hide().map_err(|e| e.to_string())?;
        }
    }
    state.overlay_hidden.store(!visible, Ordering::SeqCst);
    if let Some(item) = lock(&state.tray_overlay_item).as_ref() {
        item.set_text(overlay_menu_text(visible)).ok();
    }
    save_overlay_file(app);
    app.emit("overlay_visible", visible).map_err(|e| e.to_string())
}

fn overlay_menu_text(visible: bool) -> &'static str {
    if visible {
        "Скрыть оверлей"
    } else {
        "Показать оверлей"
    }
}

fn toggle_overlay(app: &AppHandle) {
    let hidden = app.state::<AppState>().overlay_hidden.load(Ordering::SeqCst);
    if let Err(e) = apply_overlay_visible(app, hidden) {
        eprintln!("оверлей: {e}");
    }
}

fn toggle_click_through(app: &AppHandle) {
    let current = app.state::<AppState>().click_through.load(Ordering::SeqCst);
    if let Err(e) = apply_click_through(app, !current) {
        eprintln!("click-through: {e}");
    }
}

fn show_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let w = app
        .get_webview_window(label)
        .ok_or_else(|| format!("окно {label} не найдено"))?;
    w.unminimize().ok();
    w.show().map_err(|e| e.to_string())?;
    w.set_focus().map_err(|e| e.to_string())
}

fn build_overlay(app: &AppHandle, pos: Option<WinPos>, hidden: bool) -> tauri::Result<WebviewWindow> {
    let mut b = WebviewWindowBuilder::new(
        app,
        "overlay",
        WebviewUrl::App("index.html#/overlay".into()),
    )
    .title("Abyss Helper — оверлей")
    .inner_size(360.0, 260.0)
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .maximizable(false)
    .shadow(false)
    .visible(!hidden)
    .on_navigation(|u| internal_url(u))
    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    if pos.is_none() {
        b = b.position(40.0, 40.0);
    }
    let w = b.build()?;
    if let Some(p) = pos {
        if position_on_screen(&w, p) {
            w.set_position(PhysicalPosition::new(p.x, p.y)).ok();
        } else {
            w.set_position(PhysicalPosition::new(40, 40)).ok();
        }
    }
    Ok(w)
}

/// Сохранённая позиция видна хотя бы на одном мониторе (монитор могли отключить).
fn position_on_screen(w: &WebviewWindow, p: WinPos) -> bool {
    let Ok(monitors) = w.available_monitors() else {
        return true;
    };
    monitors.iter().any(|m| {
        let mp = m.position();
        let ms = m.size();
        // Верхний левый угол + 40 px должен попадать в монитор.
        let (x, y) = (p.x + 40, p.y + 20);
        x >= mp.x && y >= mp.y && x < mp.x + ms.width as i32 && y < mp.y + ms.height as i32
    })
}

fn build_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html#/main".into()))
        .title("Abyss Helper")
        .inner_size(1100.0, 720.0)
        .min_inner_size(800.0, 500.0)
        .center()
        .visible(false)
        .on_navigation(|u| internal_url(u))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
}

/// Окна показывают только свой интерфейс: переход на внешний адрес и новые окна запрещены
/// (ссылки наружу открываются только из Rust через opener — адрес входа EVE SSO).
pub(crate) fn internal_url(u: &tauri::Url) -> bool {
    match u.scheme() {
        "tauri" => u.host_str() == Some("localhost"),
        // Windows/Android отдают бандл по http(s)://tauri.localhost
        "http" | "https" => {
            u.host_str() == Some("tauri.localhost")
                || (cfg!(debug_assertions) && u.host_str() == Some("localhost") && u.port() == Some(1420))
        }
        _ => false,
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let visible = !app.state::<AppState>().overlay_hidden.load(Ordering::SeqCst);
    let show_overlay =
        MenuItem::with_id(app, "show_overlay", overlay_menu_text(visible), true, None::<&str>)?;
    *lock(&app.state::<AppState>().tray_overlay_item) = Some(show_overlay.clone());
    let stats = MenuItem::with_id(app, "stats", "Статистика", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_overlay, &stats, &sep, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main-tray")
        .tooltip("Abyss Helper")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show_overlay" => toggle_overlay(app),
            "stats" => {
                show_window(app, "main").ok();
            }
            "quit" => {
                flush_overlay_pos(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // Левый клик по иконке — открыть статистику.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle(), "main").ok();
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Записать overlay.json: позиция (последняя известная) + видимость.
fn save_overlay_file(app: &AppHandle) {
    let state = app.state::<AppState>();
    let path = state.overlay_pos_path();
    let mut f: OverlayFile = read_json(&path).unwrap_or_default();
    if let Some(p) = lock(&state.pending_overlay_pos).take() {
        f.x = Some(p.x);
        f.y = Some(p.y);
    }
    f.hidden = state.overlay_hidden.load(Ordering::SeqCst);
    if let Err(e) = write_json(&path, &f) {
        eprintln!("не удалось сохранить overlay.json: {e}");
    }
}

fn flush_overlay_pos(app: &AppHandle) {
    let state = app.state::<AppState>();
    if lock(&state.pending_overlay_pos).is_some() {
        save_overlay_file(app);
    }
}

// ---------------------------------------------------------------- фоновый опрос

/// Сколько раз и как часто спрашивать у ESI корабль идущего забега.
const SHIP_TRIES: u32 = 8;
const SHIP_RETRY: Duration = Duration::from_secs(30);
/// Забег старше этого — не идущий (хвост старого журнала): корабль уже мог смениться.
const SHIP_RUN_MAX_S: i64 = 25 * 60;

/// Идущему забегу без корабля — спросить у ESI корабль и фит; не ответил — повторить (до [`SHIP_TRIES`] раз,
/// не чаще [`SHIP_RETRY`]). Журнал фонового окна EVE пишет с задержкой, так что забег второго и третьего окна
/// может появиться позже начала — корабль в абиссе не меняется, поэтому спрашиваем в любой момент забега.
/// В отдельном потоке: сеть не должна задерживать опрос логов.
fn fetch_run_ships(app: &AppHandle, snap: &Snapshot, tries: &mut HashMap<String, (u32, Instant)>) {
    let now = chrono::NaiveDateTime::parse_from_str(&snap.now, "%Y-%m-%dT%H:%M:%S").ok();
    tries.retain(|id, _| snap.chars.iter().any(|c| c.run.as_ref().is_some_and(|r| &r.id == id)));
    for c in &snap.chars {
        let Some(run) = &c.run else { continue };
        let started =
            chrono::NaiveDateTime::parse_from_str(&run.started_at, "%Y-%m-%dT%H:%M:%S").ok();
        let live = matches!((now, started), (Some(n), Some(s)) if (n - s).num_seconds() < SHIP_RUN_MAX_S);
        if !live {
            continue;
        }
        let first = !tries.contains_key(&run.id);
        if !first && run.ship_type_id.is_some() {
            continue;
        }
        let t = tries.entry(run.id.clone()).or_insert((0, Instant::now()));
        if !first && (t.0 >= SHIP_TRIES || t.1.elapsed() < SHIP_RETRY) {
            continue;
        }
        *t = (t.0 + 1, Instant::now());
        let (app, char_id, run_id) = (app.clone(), c.char_id, run.id.clone());
        std::thread::spawn(move || {
            let esi = app.state::<Arc<EsiService>>().inner().clone();
            // флот (признак группы с другими игроками; без права — молча пропускаем) — один раз
            if first {
                if let Some((role, size)) = esi.fleet_info(char_id) {
                    let state = app.state::<AppState>();
                    let r = lock(&state.engine).set_run_fleet(char_id, &run_id, role, size);
                    if let Err(e) = r {
                        eprintln!("флот забега: {e}");
                    }
                }
            }
            // корабль и фит (по последнему снимку ассетов — без лишнего запроса ассетов)
            if let Some((type_id, name, fit)) = esi.ship_with_fit(char_id) {
                let state = app.state::<AppState>();
                let mut engine = lock(&state.engine);
                let r = engine
                    .set_run_ship(char_id, &run_id, type_id, name)
                    .and_then(|_| engine.set_run_fit(char_id, &run_id, fit));
                if let Err(e) = r {
                    eprintln!("корабль забега: {e}");
                }
            }
        });
    }
}

/// Идущим забегам, у которых фит не снят (корабля не было в снимке / снимок старый), — пересобрать
/// по текущему снимку. Вызывается из потока ESI после каждой проверки синхронизации.
fn refresh_stale_fits(app: &AppHandle, esi: &EsiService) {
    let state = app.state::<AppState>();
    let stale: Vec<(u64, String, u64, i32)> = {
        let snap = lock(&state.engine).snapshot();
        snap.chars
            .iter()
            .filter_map(|c| {
                let r = c.run.as_ref()?;
                (r.fit_stale).then_some((c.char_id, r.id.clone(), r.ship_item_id?, r.ship_type_id?))
            })
            .collect()
    };
    for (char_id, run_id, item, ty) in stale {
        if let Some(fit) = esi.refresh_fit(char_id, item, ty) {
            if let Err(e) = lock(&state.engine).set_run_fit(char_id, &run_id, fit) {
                eprintln!("фит забега: {e}");
            }
        }
    }
}

/// Последняя / ближайшая синхронизация ESI по всем персонажам. `None` — ESI не подключён.
fn esi_sync_info(app: &AppHandle) -> Option<abyss_core::EsiSyncInfo> {
    let esi = app.try_state::<Arc<EsiService>>()?;
    let list = esi.characters();
    if list.is_empty() {
        return None;
    }
    Some(abyss_core::EsiSyncInfo {
        last_sync: list.iter().filter_map(|c| c.last_sync.clone()).max(),
        next_sync: list.iter().filter_map(|c| c.next_sync.clone()).min(),
    })
}

/// Пять раз в секунду проверяет буфер обмена (только номер изменения; текст читается, лишь когда он
/// сменился). Копия инвентаря EVE → снимок трюма того персонажа, чьё окно EVE активно в момент копии
/// (с несколькими окнами каждый Ctrl+C попадает своему персонажу); окно не опознано — персонаж в абиссе /
/// с последним забегом. Частый опрос — чтобы успеть до переключения на следующее окно. Содержимое буфера
/// никуда не пишется и не сохраняется — только разобранные предметы абисса.
fn spawn_clipboard(app: AppHandle) {
    std::thread::Builder::new()
        .name("cargo-clipboard".into())
        .spawn(move || {
            // то, что лежало в буфере до запуска, не считаем копией
            let mut last = clipboard::sequence();
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let seq = clipboard::sequence();
                if seq == last {
                    continue;
                }
                last = seq;
                // чьё окно активно — сразу, пока пользователь не переключился на следующее
                let window_char = multibox::eve_char_now(&app);
                let state = app.state::<AppState>();
                if !lock(&state.settings).cargo_clipboard {
                    continue;
                }
                // буфер читаем только пока запущен клиент EVE (логи обновлялись за последние 2 ч)
                if !lock(&state.engine).eve_active(120) {
                    continue;
                }
                let Some(lines) = clipboard::text().and_then(|t| abyss_core::cargo::parse_inventory(&t)) else {
                    continue;
                };
                let who = {
                    let engine = lock(&state.engine);
                    window_char.and_then(|id| engine.cargo_char_of(id)).or_else(|| engine.cargo_char())
                };
                let Some((char_id, name, in_run)) = who else {
                    continue;
                };
                let esi = app.state::<Arc<EsiService>>().inner().clone();
                match esi.process_cargo(char_id, &name, &lines, in_run) {
                    Ok(Some(o)) => {
                        // лут забега по копии — сразу в «Сегодня» (кэш сводки 10 с сбрасываем)
                        lock(&state.engine).invalidate_today();
                        app.emit("cargo_copy", &o).ok();
                        // на чём сидит сейчас — в отдельном потоке, чтобы не пропустить копию в следующем окне
                        if !in_run {
                            let (app, esi) = (app.clone(), esi.clone());
                            std::thread::spawn(move || {
                                if esi.note_ship(char_id) {
                                    lock(&app.state::<AppState>().engine).invalidate_today();
                                }
                            });
                        }
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("копия трюма: {e}"),
                }
            }
        })
        .expect("не удалось запустить поток буфера обмена");
}

fn spawn_poller(app: AppHandle) {
    std::thread::Builder::new()
        .name("abyss-poll".into())
        .spawn(move || {
            let mut seen_runs: HashMap<String, (u32, Instant)> = HashMap::new();
            loop {
                // «Поделиться забегом?» — обмен включён, режим «спрашивать», ключ действует
                let ask_on = {
                    let sharing = lock(&app.state::<AppState>().settings).sharing.clone();
                    sharing.enabled
                        && sharing.mode == "ask"
                        && matches!(share::effective_url(&sharing), Ok(Some(u)) if app.state::<Arc<ShareService>>().ready(&u))
                };
                let snap = {
                    let state = app.state::<AppState>();
                    let mut engine = lock(&state.engine);
                    // Ошибки чтения логов не роняют поток: снимок всё равно отправляем
                    // (в нём logs_ok = false, UI покажет проблему).
                    let r =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.poll()));
                    match r {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => eprintln!("poll: {e}"),
                        Err(_) => eprintln!("poll: panic"),
                    }
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut s = engine.snapshot();
                        if ask_on {
                            s.share_ask = engine.share_ask(&s, share::ASK_WINDOW_S);
                        }
                        s
                    }))
                    .ok()
                };
                if let Some(mut snap) = snap {
                    snap.esi_sync = esi_sync_info(&app);
                    fetch_run_ships(&app, &snap, &mut seen_runs);
                    app.emit("snapshot", &snap).ok();
                }
                flush_overlay_pos(&app);
                std::thread::sleep(POLL_INTERVAL);
            }
        })
        .expect("не удалось запустить поток опроса");
}

// ---------------------------------------------------------------- запуск

pub fn run() {
    tauri::Builder::default()
        // single-instance должен регистрироваться первым.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_window(app, "main").ok();
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let pressed = event.state() == ShortcutState::Pressed;
                    // горячие клавиши мультибокса: одно нажатие — максимум одно переключение окна EVE
                    if multibox::on_hotkey(app, shortcut, pressed) || !pressed {
                        return;
                    }
                    if shortcut.matches(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyO) {
                        toggle_overlay(app);
                    } else if shortcut.matches(Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyA) {
                        toggle_click_through(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            fs::create_dir_all(&data_dir)?;

            // самый первый запуск (нет settings.json) — главное окно и блок «первый запуск» на «Сейчас»
            let settings_file = data_dir.join("settings.json");
            let first_launch = !settings_file.exists();
            let mut settings: Settings = read_json(&settings_file).unwrap_or_default();
            if first_launch {
                settings.first_run = true;
                if let Err(e) = write_json(&settings_file, &settings) {
                    eprintln!("settings.json: {e}");
                }
            }
            let show_main = first_launch || !settings.start_minimized;
            let db_path = data_dir.join("abyss.db");
            let mut engine = Engine::open(&db_path)?;
            engine.set_current_filament(settings.current_filament.as_ref());
            engine.set_report_opts(abyss_core::ReportOpts::of(&settings));
            let esi = Arc::new(EsiService::new(&data_dir, &db_path, &settings)?);
            engine.set_logs_dir(resolve_logs_dir(&settings));
            let overlay_file: OverlayFile =
                read_json(&data_dir.join("overlay.json")).unwrap_or_default();

            app.manage(AppState {
                engine: Mutex::new(engine),
                settings: Mutex::new(settings),
                data_dir,
                click_through: AtomicBool::new(false),
                pending_overlay_pos: Mutex::new(None),
                overlay_hidden: AtomicBool::new(overlay_file.hidden),
                tray_overlay_item: Mutex::new(None),
            });

            build_overlay(&handle, overlay_file.pos(), overlay_file.hidden)?;
            let main = build_main(&handle)?;
            apply_window_theme(&main, &lock(&handle.state::<AppState>().settings));
            if show_main {
                // главное окно открывается на «Сейчас» (#/main); «Запускать свёрнутым в трей» — только трей и оверлей
                if let Err(e) = show_window(&handle, "main") {
                    eprintln!("главное окно: {e}");
                }
            }
            build_tray(&handle)?;

            if let Err(e) = handle.global_shortcut().register(CLICK_THROUGH_SHORTCUT) {
                // Например, сочетание занято другой программой — приложение работает и без него.
                eprintln!("не удалось зарегистрировать {CLICK_THROUGH_SHORTCUT}: {e}");
            }
            if let Err(e) = handle.global_shortcut().register(OVERLAY_SHORTCUT) {
                eprintln!("не удалось зарегистрировать {OVERLAY_SHORTCUT}: {e}");
            }

            app.manage(esi.clone());
            app.manage(Arc::new(ShareService::new(&handle.state::<AppState>().data_dir)));
            app.manage(multibox::Multibox::new(&handle.state::<AppState>().data_dir));
            multibox::apply_hotkeys(&handle, &RESERVED_SHORTCUTS);
            multibox::spawn(handle.clone());
            let emitter = handle.clone();
            let esi2 = esi.clone();
            esi.spawn(move |list| {
                // новые события учёта — пересчитать «Сегодня» сразу
                lock(&emitter.state::<AppState>().engine).invalidate_today();
                emitter.emit("esi_status", &list).ok();
                refresh_stale_fits(&emitter, &esi2);
            });
            spawn_clipboard(handle.clone());
            spawn_share(handle.clone(), db_path.clone());
            spawn_systems(handle.clone(), db_path.clone());
            spawn_poller(handle);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // миниатюры мультибокса: закрывает и двигает их только сама программа / мышь пользователя
            WindowEvent::CloseRequested { api, .. } if window.label().starts_with(multibox::THUMB_PREFIX) => {
                api.prevent_close();
            }
            WindowEvent::Moved(_) if window.label().starts_with(multibox::THUMB_PREFIX) => {
                multibox::on_window_moved(window.app_handle(), window.label(), false);
            }
            WindowEvent::Resized(_) if window.label().starts_with(multibox::THUMB_PREFIX) => {
                multibox::on_window_moved(window.app_handle(), window.label(), true);
            }
            WindowEvent::CloseRequested { api, .. } => {
                // Окна не закрываются, а прячутся. Выход — только из трея.
                api.prevent_close();
                window.hide().ok();
            }
            WindowEvent::Moved(pos) if window.label() == "overlay" => {
                let state = window.state::<AppState>();
                *lock(&state.pending_overlay_pos) = Some(WinPos { x: pos.x, y: pos.y });
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_runs,
            get_stats,
            get_settings,
            save_settings,
            set_logs_dir,
            pick_logs_dir,
            next_room,
            set_click_through,
            open_main,
            open_overlay,
            export_runs,
            get_profit,
            esi_login,
            esi_app_info,
            esi_characters,
            esi_logout,
            esi_sync_now,
            get_fit,
            get_current_fit,
            set_current_filament,
            set_run_tier,
            set_group_split,
            set_run_share,
            set_overlay_visible,
            overlay_visible,
            pick_sound_file,
            read_sound,
            delete_sound,
            share_info,
            share_connect,
            share_disconnect,
            share_set_name,
            share_me,
            share_delete_me,
            share_answer,
            share_preview,
            share_send,
            share_statuses,
            share_open_site,
            donate_info,
            donate_open_in_game,
            donate_open_link,
            multibox::mb_state,
            multibox::mb_activate,
            multibox::mb_reset_layout,
            multibox::mb_thumb_slot,
            multibox::mb_thumb_click,
            multibox::mb_thumb_drag,
            multibox::mb_thumb_resize,
            systems_search,
            systems_view,
            system_hours,
            systems_route_info,
            systems_route,
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска Abyss Helper");
}
