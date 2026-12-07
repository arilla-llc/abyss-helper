//! Текст из буфера обмена Windows — без новых зависимостей, прямыми вызовами user32/kernel32.
//! Только текст (CF_UNICODETEXT), только чтение. На других ОС буфер не читается.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const CF_UNICODETEXT: u32 = 13;
    /// Больше не читаем: копия трюма — максимум несколько тысяч строк.
    const MAX_CHARS: usize = 256 * 1024;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardSequenceNumber() -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(h: Handle) -> *mut c_void;
        fn GlobalUnlock(h: Handle) -> i32;
        fn GlobalSize(h: Handle) -> usize;
    }

    /// Номер изменения буфера: меняется при каждом копировании (дешёвая проверка без открытия буфера).
    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    pub fn text() -> Option<String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return None;
            }
            // буфер может быть открыт другой программой — несколько попыток
            let mut opened = false;
            for _ in 0..5 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            if !opened {
                return None;
            }
            let mut out = None;
            let h = GetClipboardData(CF_UNICODETEXT);
            if !h.is_null() {
                let p = GlobalLock(h) as *const u16;
                if !p.is_null() {
                    let max = (GlobalSize(h) / 2).min(MAX_CHARS);
                    let mut n = 0;
                    while n < max && *p.add(n) != 0 {
                        n += 1;
                    }
                    out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                    GlobalUnlock(h);
                }
            }
            CloseClipboard();
            out
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn sequence() -> u32 {
        0
    }
    pub fn text() -> Option<String> {
        None
    }
}

pub use imp::{sequence, text};
