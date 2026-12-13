//! Не Windows: мультибокс не поддерживается (DWM-миниатюры и смена окон EVE — только Windows).
//! Те же функции, что в `win32.rs`, — чтобы оболочка собиралась и тесты шли на Linux/macOS.

use abyss_core::multibox::{RawWindow, Rect};

pub fn supported() -> bool {
    false
}
pub fn eve_windows() -> Vec<RawWindow> {
    Vec::new()
}
pub fn foreground() -> u64 {
    0
}
pub fn is_own(_id: u64) -> bool {
    false
}
pub fn is_eve(_id: u64) -> bool {
    false
}
pub fn activate(_id: u64) -> Result<(), String> {
    Err("not_supported".into())
}
pub fn client_size(_id: u64) -> Option<(i32, i32)> {
    None
}
pub fn show_no_activate(_id: u64, _show: bool) {}
pub fn thumb_register(_dest: u64, _src: u64) -> Result<isize, String> {
    Err("not_supported".into())
}
pub fn thumb_update(_h: isize, _dest: Rect, _opacity: u8, _visible: bool) -> Result<(), String> {
    Err("not_supported".into())
}
pub fn thumb_unregister(_h: isize) {}
