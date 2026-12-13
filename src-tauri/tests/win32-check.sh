#!/bin/sh
# Проверка типов Win32-кода мультибокса (src-tauri/src/multibox/win32.rs) без Windows-таргета: windows-sys
# компилируется и на Linux (cargo check не линкует), так что ошибки типов/сигнатур видны здесь. Заодно — что у
# win32.rs и stub.rs одинаковые функции. Код, завязанный на Tauri (`WebviewWindow::hwnd()`), так не проверить.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIR=${TMPDIR:-/tmp}/abyss-win32-check
mkdir -p "$DIR/src"
cat > "$DIR/Cargo.toml" <<TOML
[package]
name = "win32check"
version = "0.0.0"
edition = "2021"
[dependencies]
abyss-core = { path = "$ROOT/crates/abyss-core" }
windows-sys = { version = "0.59", features = ["Win32_Foundation", "Win32_Graphics_Dwm", "Win32_UI_WindowsAndMessaging", "Win32_System_Threading"] }
[workspace]
TOML
cat > "$DIR/src/lib.rs" <<RS
#![deny(warnings)]
#[path = "$ROOT/src-tauri/src/multibox/win32.rs"]
pub mod win32;
#[path = "$ROOT/src-tauri/src/multibox/stub.rs"]
pub mod stub;
use abyss_core::multibox::{RawWindow, Rect};
pub fn same_api() {
    let _: [fn() -> bool; 2] = [win32::supported, stub::supported];
    let _: [fn() -> Vec<RawWindow>; 2] = [win32::eve_windows, stub::eve_windows];
    let _: [fn() -> u64; 2] = [win32::foreground, stub::foreground];
    let _: [fn(u64) -> bool; 4] = [win32::is_own, stub::is_own, win32::is_eve, stub::is_eve];
    let _: [fn(u64) -> Result<(), String>; 2] = [win32::activate, stub::activate];
    let _: [fn(u64) -> Option<(i32, i32)>; 2] = [win32::client_size, stub::client_size];
    let _: [fn(u64, bool); 4] = [win32::show_no_activate, stub::show_no_activate, win32::set_topmost, stub::set_topmost];
    let _: [fn(u64, Rect); 2] = [win32::set_rect, stub::set_rect];
    let _: [fn(u64) -> String; 2] = [win32::class_of, stub::class_of];
    let _: [fn(u64); 2] = [win32::detach_owner, stub::detach_owner];
    let _: [fn(u64) -> Option<Rect>; 2] = [win32::window_rect, stub::window_rect];
    let _: [fn(u64, u64) -> Result<isize, String>; 2] = [win32::thumb_register, stub::thumb_register];
    let _: [fn(isize, Rect, u8, bool) -> Result<(), String>; 2] = [win32::thumb_update, stub::thumb_update];
    let _: [fn(isize); 2] = [win32::thumb_unregister, stub::thumb_unregister];
}
RS
cp "$ROOT/Cargo.lock" "$DIR/Cargo.lock"
cd "$DIR" && CARGO_TARGET_DIR="$DIR/target" cargo check --offline --quiet
echo "win32.rs: типы в порядке"
