//! Свои звуки уведомлений: файл WAV/MP3/OGG до 2 МБ копируется в `<app_data>/sounds/<id>`.
//!
//! JS не получает ни прав `dialog`, ни доступа к файловой системе, ни asset protocol: файл выбирает Rust
//! (`pick_sound_file`), проверяет размер, расширение и сигнатуру, копирует под случайным именем и
//! возвращает id; байты отдаёт `read_sound(id)` (сырой ответ IPC → `ArrayBuffer`), а играет их Web Audio.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Предел размера своего звука.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const EXTS: [&str; 3] = ["wav", "mp3", "ogg"];

/// Свой звук: id = имя файла в папке звуков, name — исходное имя (для списка).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Imported {
    pub id: String,
    pub name: String,
}

/// Ошибки — короткие коды: интерфейс показывает их на своём языке.
pub const E_TOO_BIG: &str = "too_big";
pub const E_BAD_TYPE: &str = "bad_type";
pub const E_BAD_ID: &str = "bad_id";

/// id: 32 hex + `.` + разрешённое расширение. Ничего похожего на путь (`..`, `/`, `\`) не пройдёт.
pub fn valid_id(id: &str) -> bool {
    let Some((stem, ext)) = id.split_once('.') else { return false };
    stem.len() == 32
        && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && EXTS.contains(&ext)
}

fn ext_of(path: &Path) -> Option<&'static str> {
    let e = path.extension()?.to_str()?.to_ascii_lowercase();
    EXTS.iter().copied().find(|x| *x == e)
}

/// Сигнатура файла соответствует расширению: RIFF…WAVE, OggS, MP3 (ID3-тег или кадр 0xFFEx).
pub fn sniff_ok(ext: &str, head: &[u8]) -> bool {
    match ext {
        "wav" => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE",
        "ogg" => head.starts_with(b"OggS"),
        "mp3" => head.starts_with(b"ID3") || (head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0),
        _ => false,
    }
}

fn new_id(ext: &str) -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!("{hex}.{ext}"))
}

/// Проверить и скопировать файл в папку звуков.
pub fn import(src: &Path, dir: &Path) -> Result<Imported, String> {
    let ext = ext_of(src).ok_or(E_BAD_TYPE)?;
    let meta = fs::metadata(src).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(E_BAD_TYPE.into());
    }
    if meta.len() > MAX_BYTES {
        return Err(E_TOO_BIG.into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    // читаем не больше предела + 1 байт: файл мог вырасти между проверкой и чтением
    fs::File::open(src)
        .map_err(|e| e.to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(E_TOO_BIG.into());
    }
    if bytes.is_empty() || !sniff_ok(ext, &bytes[..bytes.len().min(16)]) {
        return Err(E_BAD_TYPE.into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let id = new_id(ext)?;
    fs::write(dir.join(&id), &bytes).map_err(|e| e.to_string())?;
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| id.clone());
    Ok(Imported { id, name })
}

fn path_of(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if valid_id(id) { Ok(dir.join(id)) } else { Err(E_BAD_ID.into()) }
}

pub fn read(dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    let p = path_of(dir, id)?;
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    if meta.len() > MAX_BYTES {
        return Err(E_TOO_BIG.into());
    }
    fs::read(p).map_err(|e| e.to_string())
}

/// Удалить свой звук; нет файла — не ошибка.
pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    match fs::remove_file(path_of(dir, id)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("abyss-sounds-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn wav(samples: usize) -> Vec<u8> {
        let data = (samples * 2) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&[1, 0, 1, 0]);
        v.extend_from_slice(&8000u32.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&[2, 0, 16, 0]);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.resize(v.len() + samples * 2, 0);
        v
    }

    #[test]
    fn ids_are_strict() {
        assert!(valid_id("0123456789abcdef0123456789abcdef.wav"));
        assert!(valid_id("0123456789abcdef0123456789abcdef.ogg"));
        assert!(!valid_id("0123456789ABCDEF0123456789abcdef.wav"));
        assert!(!valid_id("0123456789abcdef0123456789abcdef.exe"));
        assert!(!valid_id("../0123456789abcdef0123456789abcd.wav"));
        assert!(!valid_id("..\\settings.json"));
        assert!(!valid_id("0123456789abcdef0123456789abcdef.wav.wav"));
        assert!(!valid_id(""));
    }

    #[test]
    fn import_read_delete() {
        let src = tmp("src");
        let dir = tmp("dst");
        let f = src.join("Кэп, валим!.WAV");
        fs::write(&f, wav(800)).unwrap();
        let got = import(&f, &dir).unwrap();
        assert!(valid_id(&got.id), "{}", got.id);
        assert!(got.id.ends_with(".wav"));
        assert_eq!(got.name, "Кэп, валим!.WAV");
        assert_eq!(read(&dir, &got.id).unwrap(), wav(800));
        delete(&dir, &got.id).unwrap();
        assert!(read(&dir, &got.id).is_err());
        delete(&dir, &got.id).unwrap(); // повторно — не ошибка
        assert_eq!(read(&dir, "../x.wav").unwrap_err(), E_BAD_ID);
        assert_eq!(delete(&dir, "..").unwrap_err(), E_BAD_ID);
    }

    #[test]
    fn rejects_big_wrong_and_fake() {
        let src = tmp("bad");
        let dir = tmp("bad-dst");
        let big = src.join("big.wav");
        fs::write(&big, wav((MAX_BYTES as usize) / 2 + 10)).unwrap();
        assert_eq!(import(&big, &dir).unwrap_err(), E_TOO_BIG);
        let txt = src.join("notes.txt");
        fs::write(&txt, b"hello").unwrap();
        assert_eq!(import(&txt, &dir).unwrap_err(), E_BAD_TYPE);
        let fake = src.join("fake.mp3");
        fs::write(&fake, b"MZ\x90\x00 not an mp3").unwrap();
        assert_eq!(import(&fake, &dir).unwrap_err(), E_BAD_TYPE);
        let ogg = src.join("ok.ogg");
        fs::write(&ogg, b"OggS\x00\x02rest").unwrap();
        assert!(import(&ogg, &dir).is_ok());
        let mp3 = src.join("ok.mp3");
        fs::write(&mp3, b"ID3\x04\x00rest").unwrap();
        assert!(import(&mp3, &dir).is_ok());
        assert!(sniff_ok("mp3", &[0xFF, 0xFB, 0x90]));
        assert!(!sniff_ok("wav", b"RIFF\0\0\0\0AVI "));
    }
}
