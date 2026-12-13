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
