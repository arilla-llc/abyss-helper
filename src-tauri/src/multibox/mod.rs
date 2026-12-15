//! Мультибокс: живые миниатюры окон EVE (DWM) и переключение между окнами (аналог EVE-O Preview).
//!
//! **ЖЁСТКОЕ ПРАВИЛО (бан от CCP).** Abyss Helper НИКОГДА не отправляет в клиенты EVE клавиши, клики, движение
//! курсора, не использует SendInput/PostMessage/SendMessage с вводом в окна EVE и не повторяет действия в
//! нескольких окнах. Разрешено только:
//! - показывать живые миниатюры окон (DWM рисует картинку окна в нашем окне-хосте);
//! - по нажатию пользователя — его глобальная горячая клавиша или клик по миниатюре — сделать окно EVE
//!   активным (смена фокуса окна, не ввод в игру). **Одно нажатие пользователя — максимум одно переключение
//!   окна** (`switch_to`, плюс защита от дребезга `MIN_SWITCH_GAP`).
//! Горячие клавиши регистрируются глобально (RegisterHotKey через tauri-plugin-global-shortcut): нажатие
//! перехватывает Windows для нас, в EVE оно не попадает и мы его туда не пересылаем.
//!
//! Устройство:
//! - поток `multibox` раз в 150 мс: окна EVE (Win32), связь с персонажами логов по имени, бой «сейчас»
//!   (`Engine::combat_now`), какие миниатюры показывать; создаёт/удаляет окна-хосты (окно Tauri без рамки на
//!   миниатюру, `index.html#/thumb?label=…`), обновляет DWM-миниатюры, шлёт событие `mb_state`;
//! - DWM рисует миниатюру поверх своей области окна-хоста (её сообщает HTML: `mb_thumb_slot`), поэтому
//!   подписи (имя, цель, урон) — в полосах сверху/снизу, рамка — вокруг; мышь получает HTML: клик —
//!   `mb_thumb_click`, перетаскивание — `mb_thumb_drag`, угол — `mb_thumb_resize`;
//! - место и размер миниатюр — `multibox_layout.json` по имени персонажа, физ. px экрана (пишет только Rust, только
//!   то, что двигал пользователь); остальные — авто-слоты рядом (`mb::place`: своя миниатюра остаётся в своём слоте,
//!   новая — в первый свободный по порядку, без прыжков); смена порядка меняет миниатюры местами
//!   (`mb::reorder_layout` / `mb::reorder_slots`). Опции на место/размер не влияют;
//! - окна экрана входа / загрузки («EVE») миниатюрой по умолчанию не показываются (`show_login`); получив имя
//!   персонажа, окно сразу показывается на его сохранённом месте или в свободном слоте;
//! - после создания окном-хостом управляет только Win32 (место, «поверх», видимость) — сеттеры tao не вызываются.
//! Не Windows: `platform` = заглушка (`supported = false`), окна не ищутся, миниатюр и хоткеев нет.

#[cfg(not(windows))]
mod stub;
#[cfg(windows)]
mod win32;
#[cfg(not(windows))]
use stub as platform;
#[cfg(windows)]
use win32 as platform;

use crate::{lock, read_json, write_json, AppState};
use abyss_core::multibox::{self as mb, EveWindow, Rect, WindowTitle};
use abyss_core::MultiboxSettings;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// Метки окон-миниатюр: `mbthumb-<hwnd hex>`.
pub const THUMB_PREFIX: &str = "mbthumb-";
const TICK: Duration = Duration::from_millis(150);
/// Место/размер миниатюры пишется на диск, когда её не трогали столько времени.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// Защита от дребезга: два переключения подряд не чаще (одно нажатие — одно переключение).
const MIN_SWITCH_GAP: Duration = Duration::from_millis(120);

/// Состояние для интерфейса (событие `mb_state`, команда `mb_state`).
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct MbState {
    /// Мультибокс доступен (только Windows).
    pub supported: bool,
    /// Миниатюры включены в настройках.
    pub enabled: bool,
    /// Найденные окна EVE (с персонажем, боем и меткой окна-миниатюры).
    pub windows: Vec<EveWindow>,
    /// Что на переднем плане: `eve` / `ours` (окно Abyss Helper) / `other`; пока активно системное окно (трей,
    /// меню, Alt+Tab) — прежнее значение.
    pub foreground: String,
    /// Для HTML миниатюр: непрозрачность, подписи, закреплено ли расположение.
    pub opacity: f64,
    pub labels: bool,
    pub locked: bool,
    /// Горячие клавиши, которые не удалось зарегистрировать.
    pub hotkey_errors: Vec<HotkeyError>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HotkeyError {
    pub hotkey: String,
    /// `char:<имя>` / `next` / `prev` / `hit`.
    pub action: String,
    /// `invalid` | `reserved` | `duplicate` | `taken: …`
    pub error: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Char(String),
    Next,
    Prev,
    Hit,
}

impl Action {
    fn code(&self) -> String {
        match self {
            Action::Char(n) => format!("char:{n}"),
            Action::Next => "next".into(),
            Action::Prev => "prev".into(),
            Action::Hit => "hit".into(),
        }
    }
}

struct Thumb {
    /// Окно EVE (HWND).
    src: u64,
    /// Окно-хост (HWND), 0 — не Windows.
    dest: u64,
    name: Option<String>,
    hthumb: Option<isize>,
    /// Область миниатюры в окне-хосте (физ. px), сообщает HTML; `None` — всё окно.
    slot: Option<Rect>,
    /// Место и размер, которые программа сама поставила окну (физ. px экрана). Перемещение, после которого окно
    /// стоит ровно здесь, — наше, не пользователя (не запоминается).
    rect_set: Option<Rect>,
    /// Применённое «всегда поверх».
    topmost: Option<bool>,
    shown: bool,
    last_props: Option<(Rect, u8, bool)>,
}

#[derive(Default)]
struct Inner {
    thumbs: HashMap<String, Thumb>,
    state: MbState,
    hotkeys: HashMap<u32, (Shortcut, Action)>,
    hotkey_errors: Vec<HotkeyError>,
    /// Миниатюры, которые двигали/меняли размер: (когда, был ли ресайз).
    pending: HashMap<String, (Instant, bool)>,
    last_switch: Option<Instant>,
    /// Места миниатюр, которые двигал пользователь (по имени персонажа, физ. px); остальные — авто-раскладка.
    layout: HashMap<String, Rect>,
    /// Персонажи миниатюр в порядке круга на прошлом проходе — чтобы заметить смену порядка.
    last_names: Option<Vec<String>>,
    /// Авто-слоты миниатюр без сохранённого места (метка окна → номер слота `mb::default_rect`): миниатюра стоит в
    /// своём слоте, пока не уйдёт, — появление других окон и вход персонажа её не двигают (`mb::place`).
    slots: HashMap<String, usize>,
    /// Где стоят миниатюры персонажей сейчас (имя в нижнем регистре → место) — для обмена мест при смене порядка.
    last_rects: HashMap<String, Rect>,
    /// Персонажи логов (id, имя) — последний удачный опрос (движок бывает занят разбором логов).
    chars: Vec<(u64, String, Option<mb::CharCombat>)>,
    /// Последнее «настоящее» переднее окно (`eve`/`ours`/`other`) — пока активно системное (трей, меню, Alt+Tab).
    last_fg: Option<&'static str>,
    /// Переднее окно и его вид на прошлом проходе, счётчик проходов — когда переустанавливать «поверх».
    last_fg_id: u64,
    last_fg_kind: &'static str,
    ticks: u64,
    /// Персонаж окна EVE, которое было активно последним (сейчас или до перехода в другое окно).
    last_eve_char: Option<u64>,
}

pub struct Multibox {
    inner: Mutex<Inner>,
    layout_path: PathBuf,
}

fn label_for(id: u64) -> String {
    format!("{THUMB_PREFIX}{id:x}")
}

fn layout_key(name: &str) -> String {
    name.trim().to_lowercase()
}

impl Multibox {
    pub fn new(data_dir: &std::path::Path) -> Self {
        let layout_path = data_dir.join("multibox_layout.json");
        let layout: HashMap<String, Rect> = read_json(&layout_path).unwrap_or_default();
        Self { inner: Mutex::new(Inner { layout, ..Default::default() }), layout_path }
    }

    fn save_layout(&self, layout: &HashMap<String, Rect>) {
        if let Err(e) = write_json(&self.layout_path, layout) {
            eprintln!("мультибокс: {e}");
        }
    }
}

fn settings_of(app: &AppHandle) -> MultiboxSettings {
    lock(&app.state::<AppState>().settings).multibox.clone()
}

fn opacity_byte(o: f64) -> u8 {
    (o.clamp(0.2, 1.0) * 255.0).round() as u8
}

// ---------------------------------------------------------------- переключение окон

/// Сделать окно EVE активным. ЕДИНСТВЕННОЕ место, где программа влияет на окна EVE: только смена фокуса
/// окна (см. правило в начале файла); вызывается строго по одному нажатию пользователя — одно окно.
fn switch_to(app: &AppHandle, id: u64) -> Result<(), String> {
    let mbx = app.state::<Multibox>();
    {
        let mut g = lock(&mbx.inner);
        if g.last_switch.is_some_and(|t| t.elapsed() < MIN_SWITCH_GAP) {
            return Ok(());
        }
        g.last_switch = Some(Instant::now());
    }
    platform::activate(id)
}

/// Окна EVE с именами персонажей: (имя, HWND).
fn named_windows() -> Vec<(String, u64)> {
    platform::eve_windows()
        .into_iter()
        .filter_map(|w| match mb::parse_title(&w.title)? {
            WindowTitle::Char(n) => Some((n, w.id)),
            WindowTitle::Login => None,
        })
        .collect()
}

/// Выполнить действие горячей клавиши: найти ОДНО окно и, если оно не активно, переключиться на него.
fn perform(app: &AppHandle, action: &Action) {
    let named = named_windows();
    let fg = platform::foreground();
    let current = named.iter().find(|(_, id)| *id == fg).map(|(n, _)| n.clone());
    let s = settings_of(app);
    let find = |name: &str| named.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, id)| *id);
    let target = match action {
        Action::Char(n) => find(n),
        Action::Next | Action::Prev => {
            let names: Vec<String> = named.iter().map(|(n, _)| n.clone()).collect();
            let list = mb::cycle_list(&s.order, &names);
            mb::cycle_next(&list, current.as_deref(), *action == Action::Next).and_then(|n| find(&n))
        }
        Action::Hit => {
            let combat = lock(&app.state::<AppState>().engine).combat_now();
            let of = |n: &str| combat.iter().find(|c| c.1.eq_ignore_ascii_case(n)).and_then(|c| c.2.as_ref());
            let list: Vec<(&str, Option<&mb::CharCombat>)> = named.iter().map(|(n, _)| (n.as_str(), of(n))).collect();
            mb::most_hit(&list).and_then(find)
        }
    };
    if let Some(id) = target.filter(|id| *id != fg) {
        if let Err(e) = switch_to(app, id) {
            eprintln!("мультибокс: переключение: {e}");
        }
    }
}

// ---------------------------------------------------------------- горячие клавиши

/// Обработчик глобальных сочетаний: `true` — сочетание мультибокса (обработано).
pub fn on_hotkey(app: &AppHandle, shortcut: &Shortcut, pressed: bool) -> bool {
    let action = {
        let Some(mbx) = app.try_state::<Multibox>() else { return false };
        let g = lock(&mbx.inner);
        match g.hotkeys.get(&shortcut.id()) {
            Some((_, a)) => a.clone(),
            None => return false,
        }
    };
    if pressed {
        perform(app, &action);
    }
    true
}

/// Перерегистрировать горячие клавиши мультибокса по настройкам (запуск, сохранение настроек).
/// Только Windows; занятые/неверные — в `MbState.hotkey_errors`.
pub fn apply_hotkeys(app: &AppHandle, reserved: &[&str]) {
    let Some(mbx) = app.try_state::<Multibox>() else { return };
    let s = settings_of(app);
    let gs = app.global_shortcut();
    let old: Vec<Shortcut> = lock(&mbx.inner).hotkeys.drain().map(|(_, (sc, _))| sc).collect();
    for sc in old {
        let _ = gs.unregister(sc);
    }
    if !platform::supported() {
        lock(&mbx.inner).hotkey_errors.clear();
        return;
    }
    let mut want: Vec<(String, Action)> = Vec::new();
    for c in &s.chars {
        if let Some(h) = c.hotkey.as_ref().filter(|h| !h.trim().is_empty()) {
            want.push((h.clone(), Action::Char(c.name.clone())));
        }
    }
    for (h, a) in [(&s.hotkey_next, Action::Next), (&s.hotkey_prev, Action::Prev), (&s.hotkey_hit, Action::Hit)] {
        if let Some(h) = h.as_ref().filter(|h| !h.trim().is_empty()) {
            want.push((h.clone(), a));
        }
    }
    let reserved: Vec<u32> = reserved.iter().filter_map(|r| r.parse::<Shortcut>().ok()).map(|s| s.id()).collect();
    let mut map: HashMap<u32, (Shortcut, Action)> = HashMap::new();
    let mut errors = Vec::new();
    for (h, a) in want {
        let err = |e: &str| HotkeyError { hotkey: h.clone(), action: a.code(), error: e.to_string() };
        let Some(sc) = mb::norm_hotkey(&h).and_then(|n| n.parse::<Shortcut>().ok()) else {
            errors.push(err("invalid"));
            continue;
        };
        if reserved.contains(&sc.id()) {
            errors.push(err("reserved"));
            continue;
        }
        if map.contains_key(&sc.id()) {
            errors.push(err("duplicate"));
            continue;
        }
        match gs.register(sc) {
            Ok(()) => {
                map.insert(sc.id(), (sc, a));
            }
            Err(e) => errors.push(err(&format!("taken: {e}"))),
        }
    }
    let mut g = lock(&mbx.inner);
    g.hotkeys = map;
    g.hotkey_errors = errors;
}

// ---------------------------------------------------------------- окна-миниатюры

/// Сохранённое место видно хотя бы на одном мониторе.
fn on_screen(app: &AppHandle, r: Rect) -> bool {
    let Ok(monitors) = app.available_monitors() else { return true };
    monitors.iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        let (x, y) = (r.x + 20, r.y + 10);
        x >= p.x && y >= p.y && x < p.x + s.width as i32 && y < p.y + s.height as i32
    })
}

fn primary_rect(app: &AppHandle) -> Rect {
    match app.primary_monitor() {
        Ok(Some(m)) => {
            let wa = m.work_area();
            Rect { x: wa.position.x, y: wa.position.y, w: wa.size.width as i32, h: wa.size.height as i32 }
        }
        _ => Rect { x: 0, y: 0, w: 1920, h: 1080 },
    }
}

/// Создать окно-хост миниатюры (вызывать без блокировки `inner`: создание окна ждёт главный поток).
/// Место, размер, «поверх» и видимость дальше ставит только Win32 (`platform::set_rect` и т.д.), а не tao — см.
/// `win32.rs`: сеттеры tao прячут окно, которое tao считает скрытым.
fn create_host(app: &AppHandle, label: &str, rect: Rect, s: &MultiboxSettings) -> Option<u64> {
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html#/thumb?label={label}").into()))
        .title("Abyss Helper — миниатюра")
        .inner_size(rect.w as f64, rect.h as f64)
        .transparent(true)
        .decorations(false)
        .always_on_top(s.always_on_top)
        .skip_taskbar(true)
        // размер меняется только уголком (наша команда; «закреплено» — отказ); стиль окна после создания не меняем
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .on_navigation(|u| crate::internal_url(u))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build();
    let w = match w {
        Ok(w) => w,
        Err(e) => {
            eprintln!("мультибокс: окно миниатюры: {e}");
            return None;
        }
    };
    #[cfg(windows)]
    {
        let id = w.hwnd().ok().map(|h| h.0 as usize as u64)?;
        // без владельца: не уходить назад вместе с главным окном (свернули/спрятали в трей)
        platform::detach_owner(id);
        Some(id)
    }
    #[cfg(not(windows))]
    {
        drop(w);
        Some(0)
    }
}

/// Один проход: окна EVE → миниатюры → событие `mb_state`.
fn tick(app: &AppHandle) {
    let mbx = app.state::<Multibox>();
    let s = settings_of(app);
    let supported = platform::supported();
    let raw = platform::eve_windows();
    let fg = platform::foreground();
    let kind = mb::foreground_kind(fg, fg != 0 && raw.iter().any(|w| w.id == fg), platform::is_own(fg), &platform::class_of(fg));
    // трей, меню трея, панель задач, Alt+Tab, переход без окна — не «ушёл из EVE»: прежнее решение о видимости;
    // «поверх» переустанавливаем, когда активным стало обычное окно (сменилось / вернулись из системного) и
    // периодически (~0,6 с) — системные topmost-окна и сворачивание главного окна сбивают z-порядок
    let (fg_kind, reassert) = {
        let mbx = app.state::<Multibox>();
        let mut g = lock(&mbx.inner);
        g.ticks += 1;
        let effective = if kind == "shell" { g.last_fg.unwrap_or("eve") } else { kind };
        if kind != "shell" {
            g.last_fg = Some(kind);
        }
        let reassert = kind != "shell" && (fg != g.last_fg_id || g.last_fg_kind == "shell" || g.ticks % 4 == 0);
        g.last_fg_id = fg;
        g.last_fg_kind = kind;
        (effective, reassert)
    };
    // персонажи логов и их бой: движок бывает занят (разбор логов при запуске) — тогда прошлые данные
    let fresh = app.state::<AppState>().engine.try_lock().ok().map(|e| e.combat_now());
    let chars = {
        let mut g = lock(&mbx.inner);
        if let Some(c) = fresh {
            g.chars = c;
        }
        g.chars.clone()
    };
    let ids: Vec<(u64, String)> = chars.iter().map(|c| (c.0, c.1.clone())).collect();
    let mut windows = mb::link_windows(&raw, &ids, Some(fg));
    // порядок круга: номер на миниатюре и в списке
    let names: Vec<String> = windows.iter().filter_map(|w| w.name.clone()).collect();
    let cycle = mb::cycle_list(&s.order, &names);
    for w in windows.iter_mut() {
        w.combat = w.char_id.and_then(|id| chars.iter().find(|c| c.0 == id)).and_then(|c| c.2.clone());
        w.order = w.name.as_ref().and_then(|n| cycle.iter().position(|x| x == n)).map(|i| i as u32 + 1);
    }
    // окна в порядке круга (экран входа — в конце)
    windows.sort_by_key(|w| (w.order.unwrap_or(u32::MAX), w.id));
    // чьё окно EVE активно — запомнить («Маршрут в игре»: кому ставить по умолчанию)
    if let Some(id) = windows.iter().find(|w| w.active).and_then(|w| w.char_id) {
        lock(&mbx.inner).last_eve_char = Some(id);
    }

    // какие миниатюры нужны (в порядке круга) и видимы ли
    let want: Vec<(String, &EveWindow, bool)> = if supported && s.enabled {
        windows
            .iter()
            .filter(|w| s.shows(w.name.as_deref()))
            .map(|w| {
                let visible = mb::thumb_visible(s.hide_inactive, s.hide_active, fg_kind, w.active);
                (label_for(w.id), w, visible)
            })
            .collect()
    } else {
        Vec::new()
    };

    // убрать лишние
    let gone: Vec<(String, Thumb)> = {
        let mut g = lock(&mbx.inner);
        let keys: Vec<String> = g.thumbs.keys().filter(|k| !want.iter().any(|w| &w.0 == *k)).cloned().collect();
        keys.into_iter().filter_map(|k| g.thumbs.remove(&k).map(|t| (k, t))).collect()
    };
    for (label, t) in gone {
        if let Some(h) = t.hthumb {
            platform::thumb_unregister(h);
        }
        if let Some(w) = app.get_webview_window(&label) {
            w.destroy().ok();
        }
    }

    // смена порядка (те же окна): места переходят к новому порядку — миниатюры меняются местами
    let mon = primary_rect(app);
    let (tw, th) = (s.width as i32, s.height as i32);
    let want_names: Vec<String> = want.iter().filter_map(|w| w.1.name.clone()).collect();
    let (layout, prev_slots) = {
        let mut g = lock(&mbx.inner);
        if let Some(prev) = g.last_names.clone() {
            if let Some(next) = mb::reorder_layout(&prev, &want_names, &g.layout, &g.last_rects) {
                g.layout = next;
                let l = g.layout.clone();
                mbx.save_layout(&l);
            } else {
                // никто не двигался вручную — меняются авто-слоты
                let by_name: HashMap<String, usize> = want
                    .iter()
                    .filter_map(|w| Some((layout_key(w.1.name.as_deref()?), *g.slots.get(&w.0)?)))
                    .collect();
                if let Some(next) = mb::reorder_slots(&prev, &want_names, &by_name) {
                    for w in &want {
                        if let Some(sl) = w.1.name.as_deref().and_then(|n| next.get(&layout_key(n))) {
                            g.slots.insert(w.0.clone(), *sl);
                        }
                    }
                }
            }
        }
        if supported && s.enabled {
            g.last_names = Some(want_names);
        }
        (g.layout.clone(), g.slots.clone())
    };
    // места: сохранённое место персонажа (если монитор на месте), иначе свой авто-слот (новая — первый свободный);
    // от опций не зависят; окно экрана входа, получившее имя, переезжает только на сохранённое место персонажа
    let visible_layout: HashMap<String, Rect> = layout.into_iter().filter(|(_, r)| on_screen(app, *r)).collect();
    let items: Vec<(String, Option<String>)> = want.iter().map(|w| (w.0.clone(), w.1.name.clone())).collect();
    let (targets, slots) = mb::place(&items, &visible_layout, &prev_slots, tw, th, mon);
    {
        let mut g = lock(&mbx.inner);
        g.slots = slots;
        g.last_rects = want
            .iter()
            .zip(targets.iter())
            .filter_map(|(w, r)| Some((layout_key(w.1.name.as_deref()?), *r)))
            .collect();
    }

    // создать новые (без блокировки)
    let missing: Vec<(usize, String, u64, Option<String>)> = {
        let g = lock(&mbx.inner);
        want.iter()
            .enumerate()
            .filter(|(_, w)| !g.thumbs.contains_key(&w.0))
            .map(|(i, w)| (i, w.0.clone(), w.1.id, w.1.name.clone()))
            .collect()
    };
    for (i, label, src, name) in missing {
        let Some(dest) = create_host(app, &label, targets[i], &s) else { continue };
        let hthumb = match platform::thumb_register(dest, src) {
            Ok(h) => Some(h),
            Err(e) => {
                eprintln!("мультибокс: {e}");
                None
            }
        };
        lock(&mbx.inner).thumbs.insert(
            label,
            Thumb { src, dest, name, hthumb, slot: None, rect_set: None, topmost: None, shown: false, last_props: None },
        );
    }

    // место, «поверх», DWM-свойства и видимость — только когда изменились (Win32, асинхронно)
    {
        let mut g = lock(&mbx.inner);
        for (i, (label, w, visible)) in want.iter().enumerate() {
            let Some(t) = g.thumbs.get_mut(label) else { continue };
            t.name = w.name.clone();
            if t.rect_set != Some(targets[i]) {
                platform::set_rect(t.dest, targets[i]);
                t.rect_set = Some(targets[i]);
                t.last_props = None;
            }
            update_props(t, w.id, &s, *visible);
            let just_shown = *visible && !t.shown;
            if t.shown != *visible {
                t.shown = *visible;
                platform::show_no_activate(t.dest, *visible);
            }
            // «всегда поверх» — каждому окну-хосту, без активации; переустанавливается (см. выше) и после показа
            if s.always_on_top {
                if t.topmost != Some(true) || just_shown || (reassert && *visible) {
                    platform::set_topmost(t.dest, true);
                    t.topmost = Some(true);
                }
            } else if t.topmost != Some(false) {
                platform::set_topmost(t.dest, false);
                t.topmost = Some(false);
            }
        }
    }

    // метки миниатюр в списке окон, состояние для интерфейса
    let state = {
        let mut g = lock(&mbx.inner);
        for w in windows.iter_mut() {
            let l = label_for(w.id);
            w.thumb = g.thumbs.contains_key(&l).then_some(l);
        }
        let st = MbState {
            supported,
            enabled: s.enabled,
            windows,
            foreground: fg_kind.into(),
            opacity: s.opacity.clamp(0.2, 1.0),
            labels: s.labels,
            locked: s.locked,
            hotkey_errors: g.hotkey_errors.clone(),
        };
        if st != g.state {
            g.state = st.clone();
            Some(st)
        } else {
            None
        }
    };
    if let Some(st) = state {
        app.emit("mb_state", &st).ok();
    }

    save_pending(app, &s);
}

/// Обновить DWM-миниатюру: вписать окно EVE в область с сохранением пропорций.
fn update_props(t: &mut Thumb, src: u64, s: &MultiboxSettings, visible: bool) {
    let Some(h) = t.hthumb else { return };
    let size = t.rect_set.map(|r| (r.w, r.h)).unwrap_or((s.width as i32, s.height as i32));
    let slot = t.slot.unwrap_or(Rect { x: 0, y: 0, w: size.0, h: size.1 });
    let dest = match platform::client_size(src) {
        Some((sw, sh)) => mb::fit_rect(slot, sw, sh),
        None => slot,
    };
    let props = (dest, opacity_byte(s.opacity), visible);
    if t.last_props == Some(props) {
        return;
    }
    match platform::thumb_update(h, dest, props.1, visible) {
        Ok(()) => t.last_props = Some(props),
        Err(e) => eprintln!("мультибокс: {e}"),
    }
}

/// Миниатюры, которые двигал/менял размер пользователь и оставил в покое: запомнить место по персонажу (с
/// подгонкой высоты под пропорции окна EVE, если включено). Своё перемещение (окно стоит ровно там, куда его
/// поставила программа) не запоминается; «закреплено» — вернуть на место.
fn save_pending(app: &AppHandle, s: &MultiboxSettings) {
    let mbx = app.state::<Multibox>();
    let mut g = lock(&mbx.inner);
    let keys: Vec<(String, bool)> =
        g.pending.iter().filter(|(_, (t, _))| t.elapsed() >= SAVE_AFTER).map(|(k, (_, r))| (k.clone(), *r)).collect();
    let mut changed = false;
    for (label, resized) in keys {
        g.pending.remove(&label);
        let Some(t) = g.thumbs.get_mut(&label) else { continue };
        let Some(mut r) = platform::window_rect(t.dest) else { continue };
        if Some(r) == t.rect_set {
            continue;
        }
        let Some(set) = t.rect_set else { continue };
        if s.locked || t.name.is_none() {
            // закреплено (или экран входа — его место не запоминается): вернуть
            platform::set_rect(t.dest, set);
            continue;
        }
        if resized && s.keep_ratio {
            if let (Some(sl), Some((sw, sh))) = (t.slot, platform::client_size(t.src)) {
                let nh = mb::snap_height(r.w, r.h, sl.w, sl.h, sw, sh);
                if (nh - r.h).abs() > 2 {
                    r.h = nh;
                    platform::set_rect(t.dest, r);
                }
            }
        }
        t.rect_set = Some(r);
        t.last_props = None;
        let key = layout_key(t.name.as_deref().unwrap_or_default());
        g.layout.insert(key, r);
        changed = true;
    }
    if changed {
        let l = g.layout.clone();
        drop(g);
        mbx.save_layout(&l);
    }
}

/// Миниатюру двигают/меняют размер (событие окна) — запомнить позже, когда отпустят.
pub fn on_window_moved(app: &AppHandle, label: &str, resized: bool) {
    let Some(mbx) = app.try_state::<Multibox>() else { return };
    let mut g = lock(&mbx.inner);
    let was = g.pending.get(label).is_some_and(|p| p.1);
    g.pending.insert(label.to_string(), (Instant::now(), resized || was));
    if resized {
        if let Some(t) = g.thumbs.get_mut(label) {
            t.last_props = None;
        }
    }
}

/// Фоновый поток мультибокса (на всех ОС; не на Windows — только пустое состояние, раз в секунду).
pub fn spawn(app: AppHandle) {
    std::thread::Builder::new()
        .name("multibox".into())
        .spawn(move || loop {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tick(&app)));
            if r.is_err() {
                eprintln!("мультибокс: panic");
            }
            std::thread::sleep(if platform::supported() { TICK } else { Duration::from_secs(1) });
        })
        .expect("не удалось запустить поток мультибокса");
}

// ---------------------------------------------------------------- команды

fn thumb_of(app: &AppHandle, label: &str) -> Result<u64, String> {
    if !label.starts_with(THUMB_PREFIX) {
        return Err("not_thumb".into());
    }
    let mbx = app.state::<Multibox>();
    let g = lock(&mbx.inner);
    g.thumbs.get(label).map(|t| t.src).ok_or_else(|| "not_thumb".into())
}

/// Персонаж (из логов) окна EVE, которое активно сейчас или было активно последним; `None` — не Windows / не было.
pub fn last_eve_char(app: &AppHandle) -> Option<u64> {
    lock(&app.state::<Multibox>().inner).last_eve_char
}

/// Персонаж окна EVE, которое активно прямо сейчас (свежий опрос окон, не кэш тика); `None` — активно не окно
/// EVE, окно без имени персонажа (экран входа) или не Windows. Только чтение заголовков окон — никакого ввода.
pub fn eve_char_now(app: &AppHandle) -> Option<u64> {
    if !platform::supported() {
        return None;
    }
    let fg = platform::foreground();
    let raw = platform::eve_windows();
    if fg == 0 || !raw.iter().any(|w| w.id == fg) {
        return None;
    }
    let chars = lock(&app.state::<Multibox>().inner).chars.clone();
    let ids: Vec<(u64, String)> = chars.iter().map(|c| (c.0, c.1.clone())).collect();
    mb::link_windows(&raw, &ids, Some(fg)).into_iter().find(|w| w.active).and_then(|w| w.char_id)
}

/// Состояние мультибокса (то же, что событие `mb_state`).
#[tauri::command]
pub fn mb_state(app: AppHandle) -> MbState {
    let mbx = app.state::<Multibox>();
    let g = lock(&mbx.inner);
    let mut st = g.state.clone();
    st.supported = platform::supported();
    st
}

/// Кнопка «Перейти» в списке окон: сделать окно EVE активным (клик пользователя — одно переключение).
#[tauri::command]
pub fn mb_activate(app: AppHandle, id: u64) -> Result<(), String> {
    if !platform::supported() {
        return Err("not_supported".into());
    }
    if !platform::is_eve(id) {
        return Err("not_eve".into());
    }
    switch_to(&app, id)
}

/// «Сбросить расположение»: забыть места, которые двигал пользователь, — авто-раскладка по порядку.
#[tauri::command]
pub fn mb_reset_layout(app: AppHandle) -> Result<(), String> {
    let mbx = app.state::<Multibox>();
    let mut g = lock(&mbx.inner);
    g.layout.clear();
    g.pending.clear();
    // авто-слоты заново по порядку круга
    g.slots.clear();
    drop(g);
    mbx.save_layout(&HashMap::new());
    Ok(())
}

/// HTML миниатюры сообщает, где её область (физ. px от левого верхнего угла окна).
#[tauri::command]
pub fn mb_thumb_slot(app: AppHandle, window: tauri::Window, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    thumb_of(&app, window.label())?;
    let s = settings_of(&app);
    let mbx = app.state::<Multibox>();
    let mut g = lock(&mbx.inner);
    let Some(t) = g.thumbs.get_mut(window.label()) else { return Ok(()) };
    t.slot = Some(Rect { x: x.max(0), y: y.max(0), w: w.max(1), h: h.max(1) });
    let (src, shown) = (t.src, t.shown);
    update_props(t, src, &s, shown);
    Ok(())
}

/// Клик по миниатюре — сделать её окно EVE активным (одно переключение).
#[tauri::command]
pub fn mb_thumb_click(app: AppHandle, window: tauri::Window) -> Result<(), String> {
    let src = thumb_of(&app, window.label())?;
    if platform::foreground() == src {
        return Ok(());
    }
    switch_to(&app, src)
}

/// Перетаскивание миниатюры мышью (не закреплено).
#[tauri::command]
pub fn mb_thumb_drag(app: AppHandle, window: tauri::Window) -> Result<(), String> {
    thumb_of(&app, window.label())?;
    if settings_of(&app).locked {
        return Err("locked".into());
    }
    window.start_dragging().map_err(|e| e.to_string())
}

/// Изменение размера за угол (не закреплено).
#[tauri::command]
pub fn mb_thumb_resize(app: AppHandle, window: tauri::Window) -> Result<(), String> {
    thumb_of(&app, window.label())?;
    if settings_of(&app).locked {
        return Err("locked".into());
    }
    window.start_resize_dragging(tauri_runtime::ResizeDirection::SouthEast).map_err(|e| e.to_string())
}
