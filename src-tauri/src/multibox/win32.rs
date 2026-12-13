//! Win32 для мультибокса (только Windows): поиск окон клиента EVE, смена активного окна, DWM-миниатюры.
//!
//! **ЖЁСТКОЕ ПРАВИЛО (бан от CCP за автоматизацию ввода).** Этот модуль НИКОГДА не отправляет в окна EVE
//! клавиши, клики или движение курсора: никаких `SendInput`, `keybd_event`, `mouse_event`, `PostMessage`/
//! `SendMessage` с сообщениями ввода (WM_KEY*, WM_CHAR, WM_*BUTTON*, WM_MOUSE*), никаких «трюков» с нажатием
//! Alt для обхода запрета на смену фокуса, никакого повтора действий в нескольких окнах. Разрешено только:
//! - читать заголовок/класс/процесс/размер окна;
//! - рисовать живую миниатюру окна средствами DWM (`DwmRegisterThumbnail` — это только картинка);
//! - по нажатию пользователя (его горячая клавиша или клик по миниатюре) сделать ОДНО окно активным
//!   (`ShowWindow(SW_RESTORE)` для свёрнутого и `SetForegroundWindow`) — это смена фокуса окна, а не ввод в игру.
//!
//! Без типов Tauri — модуль проверяется отдельно (см. README: «Проверка Win32-кода»).

use abyss_core::multibox::{parse_title, RawWindow, Rect};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES,
    DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
#[cfg(not(target_pointer_width = "64"))]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowTextLengthW,
    GetWindow, GetWindowRect, GetWindowTextW, GW_OWNER, GWLP_HWNDPARENT, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow,
    SetWindowPos, ShowWindow, ShowWindowAsync, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE,
};

/// Класс окна клиента EVE.
const EVE_CLASS: &str = "trinityWindow";
/// Процесс клиента EVE.
const EVE_EXE: &str = "exefile.exe";

fn hwnd(id: u64) -> HWND {
    id as usize as *mut c_void
}

fn wide_to_string(buf: &[u16]) -> String {
    String::from_utf16_lossy(buf)
}

fn window_title(h: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        wide_to_string(&buf[..n.max(0) as usize])
    }
}

fn window_class(h: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32);
        wide_to_string(&buf[..n.max(0) as usize])
    }
}

fn window_pid(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

/// Имя exe процесса (`exefile.exe`); `None` — нет доступа.
fn process_exe(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size);
        CloseHandle(p);
        if ok == 0 {
            return None;
        }
        let path = wide_to_string(&buf[..size as usize]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_lowercase())
    }
}

/// Окно клиента EVE: заголовок «EVE - Имя» / «EVE» и (класс `trinityWindow` или процесс `exefile.exe`).
/// Окно браузера/лаунчера с похожим заголовком не подходит.
fn is_eve_hwnd(h: HWND) -> Option<RawWindow> {
    unsafe {
        if IsWindow(h) == 0 || IsWindowVisible(h) == 0 {
            return None;
        }
    }
    let title = window_title(h);
    parse_title(&title)?;
    let ok = window_class(h) == EVE_CLASS || process_exe(window_pid(h)).as_deref() == Some(EVE_EXE);
    if !ok {
        return None;
    }
    Some(RawWindow { id: h as usize as u64, title, minimized: unsafe { IsIconic(h) != 0 } })
}

unsafe extern "system" fn enum_cb(h: HWND, lp: LPARAM) -> BOOL {
    let out = &mut *(lp as *mut Vec<RawWindow>);
    if let Some(w) = is_eve_hwnd(h) {
        out.push(w);
    }
    1
}

pub fn supported() -> bool {
    true
}

/// Окна клиентов EVE (верхнего уровня, видимые, в т.ч. свёрнутые) — в порядке Z (сверху вниз).
pub fn eve_windows() -> Vec<RawWindow> {
    let mut out: Vec<RawWindow> = Vec::new();
    unsafe {
        EnumWindows(Some(enum_cb), &mut out as *mut Vec<RawWindow> as LPARAM);
    }
    out
}

/// Окно на переднем плане (0 — нет).
pub fn foreground() -> u64 {
    unsafe { GetForegroundWindow() as usize as u64 }
}

/// Окно принадлежит этому процессу (Abyss Helper: оверлей, главное окно, миниатюры).
pub fn is_own(id: u64) -> bool {
    id != 0 && window_pid(hwnd(id)) == unsafe { GetCurrentProcessId() }
}

/// Это (всё ещё) окно клиента EVE — проверка перед активацией по id из интерфейса.
pub fn is_eve(id: u64) -> bool {
    id != 0 && is_eve_hwnd(hwnd(id)).is_some()
}

/// Сделать окно EVE активным — ТОЛЬКО смена фокуса окна (по одному нажатию пользователя — одно окно).
/// Свёрнутое — развернуть (`SW_RESTORE`). Никакого ввода в окно (см. правило в начале файла).
/// Windows разрешает смену переднего окна процессу, который получил последний ввод пользователя (наш
/// глобальный хоткей / клик по нашей миниатюре) — обходных трюков с имитацией нажатий нет и не будет.
pub fn activate(id: u64) -> Result<(), String> {
    let h = hwnd(id);
    unsafe {
        if IsWindow(h) == 0 {
            return Err("window_gone".into());
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        if SetForegroundWindow(h) != 0 {
            return Ok(());
        }
        BringWindowToTop(h);
        if SetForegroundWindow(h) != 0 {
            return Ok(());
        }
    }
    Err("foreground_denied".into())
}

/// Размер клиентской области окна (для пропорций миниатюры).
pub fn client_size(id: u64) -> Option<(i32, i32)> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        if GetClientRect(hwnd(id), &mut r) == 0 {
            return None;
        }
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    (w > 0 && h > 0).then_some((w, h))
}

// ---- окна-хосты миниатюр (НАШИ окна, не EVE). После создания ими управляет только этот код: сеттеры tao
// (set_position/set_size/set_always_on_top/set_resizable/show/hide) не вызываются — tao считает окно скрытым
// (видимость наша) и при любом из них прячет его (ShowWindow(SW_HIDE) в apply_diff): из-за этого в 0.4.0 миниатюры
// пропадали/«улетали» при смене «Всегда поверх»/«Закрепить». Всё асинхронно (не ждём главный поток).

/// Показать окно-миниатюру без активации (не отбирать фокус у EVE) / скрыть.
pub fn show_no_activate(id: u64, show: bool) {
    unsafe {
        ShowWindowAsync(hwnd(id), if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Место и размер окна-миниатюры (физ. px экрана), без смены порядка окон и фокуса.
pub fn set_rect(id: u64, r: Rect) {
    unsafe {
        SetWindowPos(
            hwnd(id),
            std::ptr::null_mut(),
            r.x,
            r.y,
            r.w.max(80),
            r.h.max(60),
            SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// «Всегда поверх» окна-миниатюры — только порядок окон, место и размер не трогаются.
pub fn set_topmost(id: u64, on: bool) {
    unsafe {
        SetWindowPos(
            hwnd(id),
            if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Класс окна (для «системное ли это окно» — трей, меню, Alt+Tab).
pub fn class_of(id: u64) -> String {
    if id == 0 {
        return String::new();
    }
    window_class(hwnd(id))
}

/// Окно-хост миниатюры не должно иметь владельца: окно с владельцем уходит в z-порядке вместе с ним (свернули/
/// спрятали главное окно — миниатюры назад). Tauri владельца не ставит; на всякий случай — снять.
pub fn detach_owner(id: u64) {
    unsafe {
        let h = hwnd(id);
        if !GetWindow(h, GW_OWNER).is_null() {
            #[cfg(target_pointer_width = "64")]
            SetWindowLongPtrW(h, GWLP_HWNDPARENT, 0);
            #[cfg(not(target_pointer_width = "64"))]
            SetWindowLongW(h, GWLP_HWNDPARENT, 0);
        }
    }
}

/// Место и размер окна (физ. px экрана — процесс DPI-aware per-monitor, как и `multibox_layout.json`).
pub fn window_rect(id: u64) -> Option<Rect> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        if GetWindowRect(hwnd(id), &mut r) == 0 {
            return None;
        }
    }
    Some(Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
}

/// Зарегистрировать DWM-миниатюру: картинка окна `src` рисуется в окне `dest` (только изображение,
/// ввод в `src` не передаётся).
pub fn thumb_register(dest: u64, src: u64) -> Result<isize, String> {
    let mut h: isize = 0;
    let hr = unsafe { DwmRegisterThumbnail(hwnd(dest), hwnd(src), &mut h) };
    if hr < 0 {
        return Err(format!("DwmRegisterThumbnail: 0x{:08X}", hr as u32));
    }
    Ok(h)
}

/// Где рисовать миниатюру (клиентские координаты окна-хоста), непрозрачность 0..255, видимость.
pub fn thumb_update(h: isize, dest: Rect, opacity: u8, visible: bool) -> Result<(), String> {
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT { left: dest.x, top: dest.y, right: dest.x + dest.w, bottom: dest.y + dest.h },
        rcSource: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        opacity,
        fVisible: visible as BOOL,
        fSourceClientAreaOnly: 1,
    };
    let hr = unsafe { DwmUpdateThumbnailProperties(h, &props) };
    if hr < 0 {
        return Err(format!("DwmUpdateThumbnailProperties: 0x{:08X}", hr as u32));
    }
    Ok(())
}

pub fn thumb_unregister(h: isize) {
    unsafe {
        DwmUnregisterThumbnail(h);
    }
}
