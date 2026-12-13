// Мультибокс: страховка жёсткого правила (бан от CCP) — код оболочки НЕ использует API ввода в чужие окна.
// Abyss Helper никогда не отправляет в клиенты EVE клавиши, клики и движение курсора и не повторяет действия в
// нескольких окнах; разрешены только DWM-миниатюры и смена активного окна по нажатию пользователя.
// Тест читает исходники src-tauri (без комментариев) и Cargo.toml оболочки.

use std::path::Path;

const FORBIDDEN: &[&str] = &[
    "SendInput", "keybd_event", "mouse_event", "PostMessage", "SendMessage", "SendNotifyMessage",
    "AttachThreadInput", "SetCursorPos", "WM_KEYDOWN", "WM_KEYUP", "WM_CHAR", "WM_LBUTTON", "WM_RBUTTON",
    "WM_MOUSEMOVE", "INPUT_KEYBOARD", "INPUT_MOUSE", "enigo", "rdev", "autopilot",
];

fn code_without_comments(text: &str) -> String {
    text.lines()
        .map(|l| match l.find("//") {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn shell_never_injects_input_into_other_windows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri");
    let mut files = Vec::new();
    walk(&root.join("src"), &mut files);
    assert!(files.iter().any(|f| f.ends_with("multibox/win32.rs")), "Win32-код мультибокса на месте");
    for f in files {
        let code = code_without_comments(&std::fs::read_to_string(&f).unwrap());
        for bad in FORBIDDEN {
            assert!(!code.contains(bad), "{}: запрещённый API ввода `{bad}`", f.display());
        }
    }
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!toml.contains("KeyboardAndMouse"), "windows-sys без Win32_UI_Input_KeyboardAndMouse");
    for c in ["enigo", "rdev", "autopilot", "inputbot"] {
        assert!(!toml.contains(&format!("\n{c} =")), "зависимость имитации ввода `{c}`");
    }
}

/// Регресс 0.4.0 («миниатюры улетают/пропадают при смене „Всегда поверх“/„Закрепить“»): окнами-хостами после
/// создания управляет только Win32. Сеттеры tao прячут окно, которое tao считает скрытым (видимость наша), —
/// в `multibox/mod.rs` их быть не должно.
#[test]
fn thumb_hosts_are_not_touched_by_tao_setters() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src/multibox/mod.rs");
    let code = code_without_comments(&std::fs::read_to_string(p).unwrap());
    for bad in [
        ".set_position(", ".set_size(", ".set_always_on_top(", ".set_resizable(", ".show()", ".hide()",
        ".set_focus(", ".outer_position(", ".outer_size(",
    ] {
        assert!(!code.contains(bad), "multibox/mod.rs: `{bad}` — окно-хост двигает/показывает только Win32");
    }
}

/// Регресс 0.4.0 («миниатюры теряют „поверх“ после сворачивания главного окна, трея, Alt+Tab»): окно-хост без
/// владельца, «поверх» переустанавливается (без активации), системные окна — не «чужое окно».
#[test]
fn thumb_hosts_keep_topmost() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src/multibox");
    let m = code_without_comments(&std::fs::read_to_string(root.join("mod.rs")).unwrap());
    let w = code_without_comments(&std::fs::read_to_string(root.join("win32.rs")).unwrap());
    assert!(m.contains("platform::detach_owner(id)"), "окно-хост без владельца");
    assert!(m.contains("(reassert && *visible)") && m.contains("just_shown"), "«поверх» переустанавливается");
    assert!(m.contains("mb::foreground_kind("), "трей/меню/Alt+Tab — «shell», не «чужое окно»");
    assert!(!m.contains(".parent(") && !m.contains(".owner("), "у окна-хоста нет родителя/владельца");
    let topmost = &w[w.find("pub fn set_topmost").unwrap()..];
    let topmost = &topmost[..topmost.find("\n}").unwrap()];
    for f in ["HWND_TOPMOST", "SWP_NOACTIVATE", "SWP_NOMOVE", "SWP_NOSIZE", "SWP_NOOWNERZORDER"] {
        assert!(topmost.contains(f), "set_topmost: {f}");
    }
}
