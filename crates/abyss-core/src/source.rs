//! Чтение логов «хвостом»: помним смещение в каждом файле и читаем только новое.
//! Chatlogs — UTF-16 LE, Gamelogs — UTF-8.

use crate::parse::{self, Event};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Local,
    Game,
    /// Чат флота (если клиент пишет чаты в файлы) — признак группы.
    Fleet,
}

struct FileState {
    kind: Kind,
    char_id: u64,
    offset: u64,
    pending: Vec<u8>,
}

pub struct LogSource {
    root: PathBuf,
    files: HashMap<PathBuf, FileState>,
    last_scan: Option<Instant>,
    ok: bool,
    /// Последнее изменение файлов логов по персонажу (UTC) — признак, что клиент запущен.
    presence: HashMap<u64, chrono::NaiveDateTime>,
}

const RESCAN: Duration = Duration::from_secs(3);

fn is_logs_root(p: &Path) -> bool {
    p.join("Gamelogs").is_dir() || p.join("Chatlogs").is_dir()
}

/// Папка логов по умолчанию. «Документы» берём у Windows (учитывает перенос в OneDrive
/// и русское имя папки), плюс запасные варианты.
pub fn default_logs_dir() -> Option<PathBuf> {
    let mut docs: Vec<PathBuf> = dirs::document_dir().into_iter().collect();
    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial", "USERPROFILE", "HOME"] {
        if let Ok(v) = std::env::var(var) {
            for d in ["Documents", "Документы"] {
                docs.push(Path::new(&v).join(d));
            }
        }
    }
    docs.into_iter().map(|d| d.join("EVE").join("logs")).find(|p| is_logs_root(p))
}

/// Если пользователь выбрал саму `Gamelogs`/`Chatlogs` — поднимаемся на уровень выше.
pub fn normalize_logs_dir(p: PathBuf) -> PathBuf {
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if (name == "gamelogs" || name == "chatlogs") && !is_logs_root(&p) {
        if let Some(parent) = p.parent() {
            return parent.to_path_buf();
        }
    }
    if !is_logs_root(&p) && is_logs_root(&p.join("logs")) {
        return p.join("logs");
    }
    p
}

impl LogSource {
    pub fn new(root: PathBuf) -> Self {
        let ok = is_logs_root(&root);
        Self { root, files: HashMap::new(), last_scan: None, ok, presence: HashMap::new() }
    }

    pub fn ok(&self) -> bool {
        self.ok
    }

    /// Персонажи и время последней записи в их логи.
    pub fn presence(&self) -> impl Iterator<Item = (u64, chrono::NaiveDateTime)> + '_ {
        self.presence.iter().map(|(k, v)| (*k, *v))
    }

    fn scan(&mut self) {
        let mut found = false;
        for (sub, kind) in [("Chatlogs", Kind::Local), ("Gamelogs", Kind::Game)] {
            let Ok(rd) = std::fs::read_dir(self.root.join(sub)) else { continue };
            found = true;
            for e in rd.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                let kind = if kind == Kind::Local && parse::is_fleet_chat_file(&fname) { Kind::Fleet } else { kind };
                if kind == Kind::Local && !parse::is_local_chat_file(&fname) {
                    continue;
                }
                let Some(char_id) = parse::char_id_from_filename(&fname) else { continue };
                self.files.entry(e.path()).or_insert(FileState { kind, char_id, offset: 0, pending: Vec::new() });
            }
        }
        self.ok = found;
        self.last_scan = Some(Instant::now());
    }

    /// Новые события (отсортированы по времени) и имена персонажей из шапок новых файлов.
    pub fn poll(&mut self) -> Result<(Vec<Event>, Vec<(u64, String)>), String> {
        if self.last_scan.map(|t| t.elapsed() >= RESCAN).unwrap_or(true) {
            self.scan();
        }
        let mut events = Vec::new();
        let mut names = Vec::new();
        for (path, st) in self.files.iter_mut() {
            let Ok(meta) = std::fs::metadata(path) else { continue };
            if let Ok(m) = meta.modified() {
                let t = chrono::DateTime::<chrono::Utc>::from(m).naive_utc();
                let p = self.presence.entry(st.char_id).or_insert(t);
                if t > *p {
                    *p = t;
                }
            }
            let len = meta.len();
            if len < st.offset {
                // файл пересоздан
                st.offset = 0;
                st.pending.clear();
            }
            if len == st.offset {
                continue;
            }
            let Ok(mut f) = File::open(path) else { continue };
            if f.seek(SeekFrom::Start(st.offset)).is_err() {
                continue;
            }
            let mut buf = Vec::with_capacity((len - st.offset) as usize);
            if f.take(len - st.offset).read_to_end(&mut buf).is_err() {
                continue;
            }
            let first = st.offset == 0;
            st.offset += buf.len() as u64;
            st.pending.extend_from_slice(&buf);
            let text = match st.kind {
                Kind::Local | Kind::Fleet => take_utf16(&mut st.pending),
                Kind::Game => take_utf8(&mut st.pending),
            };
            if first && st.kind != Kind::Fleet {
                if let Some(n) = parse::listener_from_header(&text) {
                    names.push((st.char_id, n));
                }
            }
            for line in text.lines() {
                let ev = match st.kind {
                    Kind::Local => parse::parse_local_line(line, st.char_id),
                    Kind::Game => parse::parse_game_line(line, st.char_id),
                    Kind::Fleet => parse::parse_fleet_line(line, st.char_id),
                };
                if let Some(ev) = ev {
                    events.push(ev);
                }
            }
        }
        events.sort_by_key(|e| e.order_key());
        Ok((events, names))
    }
}

/// Забрать из буфера полные строки UTF-16 LE, хвост оставить.
fn take_utf16(pending: &mut Vec<u8>) -> String {
    let even = pending.len() & !1;
    let units: Vec<u16> = pending[..even].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let last_nl = units.iter().rposition(|&u| u == b'\n' as u16);
    let Some(i) = last_nl else { return String::new() };
    let s = String::from_utf16_lossy(&units[..=i]);
    pending.drain(..(i + 1) * 2);
    s
}

fn take_utf8(pending: &mut Vec<u8>) -> String {
    let Some(i) = pending.iter().rposition(|&b| b == b'\n') else { return String::new() };
    let s = String::from_utf8_lossy(&pending[..=i]).to_string();
    pending.drain(..=i);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_partial() {
        let s = "строка 1\nстрока 2";
        let mut b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        b.push(0x41); // половинка символа
        let out = take_utf16(&mut b);
        assert_eq!(out, "строка 1\n");
        assert_eq!(b.len(), "строка 2".encode_utf16().count() * 2 + 1);
    }
}
