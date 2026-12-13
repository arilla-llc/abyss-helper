//! Разбор строк логов EVE: локальный чат (UTF-16) и игровой журнал (UTF-8).
//! Поддерживаются русский и английский клиенты.

use chrono::NaiveDateTime;
use once_cell::sync::Lazy;
use regex::Regex;

#[derive(Debug, Clone, PartialEq)]
pub enum Combat {
    /// Наш урон по цели (`weapon` — чем: оружие или дроны; для мультибокса — «сколько секунд по одной цели»).
    Out { target: String, dmg: u32, weapon: String },
    /// Урон по нам.
    In { source: String, dmg: u32 },
    /// Промах по нам.
    MissIn { source: String },
    /// Нейтрализация нашего конденсатора.
    Neut { source: String, amount: u32 },
    /// Попытка варп-глушения (скрам/дизраптор) по нам.
    Scram { source: String },
    /// Признак группы: ремонт/перекачка с участием другого пилота-игрока или скрам по нему —
    /// «Корабль [ТИКЕР] [Пилот]». Свои дроны («Praetor II* [CORP] [Praetor II*]») сюда не попадают:
    /// у них во вторых скобках локализованное название типа со звёздочкой, а не имя пилота.
    Friendly { pilot: String },
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventKind {
    /// Смена системы в Local. `None` — неизвестная система (абисс).
    System(Option<String>),
    Combat(Combat),
    /// Подбор груза / подход к контейнеру — признак лута кэша.
    Loot,
    /// Чат флота: имя написавшего (пусто — канал флота открыт, шапка файла).
    Fleet(String),
    Notify(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub t: NaiveDateTime,
    pub char_id: u64,
    pub kind: EventKind,
}

impl Event {
    /// Порядок внутри одной секунды: сначала смена системы.
    pub fn order_key(&self) -> (NaiveDateTime, u8) {
        let p = match self.kind {
            EventKind::System(_) => 0,
            _ => 1,
        };
        (self.t, p)
    }
}

static TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
static TS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[ (\d{4}\.\d\d\.\d\d \d\d:\d\d:\d\d) \] (.*)$").unwrap());
static LOCAL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?:Система EVE|EVE System) > (?:Канал изменен на Локальный|Channel changed to Local)\s*:\s*(.+)$").unwrap()
});
static GAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\((\w+)\) (.*)$").unwrap());
static OUT: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+) (?:на|to) (.+?)\*? - (.+?)\*? - \S+").unwrap());
static IN: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+) (?:из|from) (.+?)\*?(?:\[.*?\])?(?:\(.*?\))?(?: - .+?)? - \S+$").unwrap());
static MISS_IN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(.+?)\*?: (?:промах мимо вашего корабля|misses you completely)").unwrap()
});
static NEUT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(\d+) (?:ГДж энергии нейтрализовано|GJ energy neutralized) (.+?)\*? - ").unwrap()
});
/// «Попытка варп-глушения: источник Ephialtes Spearfisher*, цель вы!» /
/// «Warp scramble attempt from Ephialtes Spearfisher* to you!» (англ. клиент; запятая и «!» необязательны).
/// По другим целям (флот) — не наше, пропускаем.
static SCRAM: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:Попытка варп-глушения:\s*источник|Warp (?:scramble|disruption|scrambling) attempt (?:from|by))\s+(.+?)\s*(?:,\s*цель|,?\s+to|,?\s+on)\s+(?:вы|you)\s*!?\s*$").unwrap()
});
static LOOT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:Груз слишком далеко|Cargo too far|You are too far away from the cargo)").unwrap()
});

/// Ремонт/перекачка (рус./англ. клиент): «63 единиц запаса прочности брони отремонтировано …»,
/// «… remote armor repaired to/by …», «… energy transferred …».
static REP: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\d+\s.*(?:отремонтировано|восстановлено|передано|перекачано|repaired|boosted|transferred|restored)").unwrap()
});
/// «Корабль* [ТИКЕР]  [Пилот] -» — участник с корпорацией.
static PILOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[([^\[\]]{1,6})\]\s*\[([^\[\]]+)\]").unwrap());
/// Скрам по другому кораблю: «… цель <кто>» / «… to <кто>».
static SCRAM_OTHER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:Попытка варп-глушения|Warp (?:scramble|disruption|scrambling) attempt).*?(?:цель|\bto|\bon)\s+(.+)$").unwrap()
});
/// Строка чата: «Пилот > текст».
static CHAT: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*(.+?) > ").unwrap());
static SESSION: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:Сеанс начат|Session started):\s*(\d{4}\.\d\d\.\d\d \d\d:\d\d:\d\d)").unwrap());

/// Имя пилота-игрока из «Корабль* [ТИКЕР] [Пилот]»; локализованное название со «*» (дрон, свой
/// корабль без пилота) — не пилот.
fn pilot_of(s: &str) -> Option<String> {
    let c = PILOT.captures(s)?;
    let p = c[2].trim().trim_end_matches('-').trim();
    if p.is_empty() || p.ends_with('*') {
        return None;
    }
    Some(p.to_string())
}

pub const UNKNOWN_SYSTEMS: &[&str] = &["Неизвестно", "Unknown"];

pub fn parse_ts(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y.%m.%d %H:%M:%S").ok()
}

fn clean(s: &str) -> String {
    TAG.replace_all(s, "").trim().to_string()
}

fn name(s: &str) -> String {
    s.trim().trim_end_matches('*').trim().to_string()
}

/// Строка из лога Local.
pub fn parse_local_line(line: &str, char_id: u64) -> Option<Event> {
    let line = line.trim_start_matches('\u{feff}').trim();
    let c = TS.captures(line)?;
    let t = parse_ts(&c[1])?;
    let m = LOCAL.captures(&c[2])?;
    let sys = name(&m[1]);
    let sys = if UNKNOWN_SYSTEMS.contains(&sys.as_str()) { None } else { Some(sys) };
    Some(Event { t, char_id, kind: EventKind::System(sys) })
}

pub fn classify_combat(text: &str) -> Combat {
    if let Some(m) = OUT.captures(text) {
        return Combat::Out { target: name(&m[2]), dmg: m[1].parse().unwrap_or(0), weapon: name(&m[3]) };
    }
    if let Some(m) = NEUT.captures(text) {
        return Combat::Neut { source: name(&m[2]), amount: m[1].parse().unwrap_or(0) };
    }
    if let Some(m) = IN.captures(text) {
        return Combat::In { source: name(&m[2]), dmg: m[1].parse().unwrap_or(0) };
    }
    if let Some(m) = MISS_IN.captures(text) {
        return Combat::MissIn { source: name(&m[1]) };
    }
    if let Some(m) = SCRAM.captures(text) {
        return Combat::Scram { source: scram_source(&m[1]) };
    }
    if REP.is_match(text) {
        if let Some(p) = pilot_of(text) {
            return Combat::Friendly { pilot: p };
        }
    } else if let Some(m) = SCRAM_OTHER.captures(text) {
        if let Some(p) = pilot_of(&m[1]) {
            return Combat::Friendly { pilot: p };
        }
    }
    Combat::Other
}

/// Источник скрама: NPC — «Ephialtes Spearfisher*»; игрок — «Catalyst* [-TEST]  [Hostile Pilot] -» → имя пилота.
fn scram_source(s: &str) -> String {
    let s = s.trim().trim_end_matches('-').trim();
    if s.ends_with(']') {
        if let Some(i) = s.rfind('[') {
            return name(&s[i + 1..s.len() - 1]);
        }
    }
    name(s)
}

/// Строка из игрового журнала.
pub fn parse_game_line(line: &str, char_id: u64) -> Option<Event> {
    let line = line.trim_start_matches('\u{feff}').trim_end();
    let c = TS.captures(line)?;
    let t = parse_ts(&c[1])?;
    let g = GAME.captures(&c[2])?;
    let text = clean(&g[2]);
    let kind = match &g[1] {
        "combat" => EventKind::Combat(classify_combat(&text)),
        _ if LOOT.is_match(&text) => EventKind::Loot,
        _ => EventKind::Notify(text),
    };
    Some(Event { t, char_id, kind })
}

/// ID персонажа из имени файла: `..._90000001.txt`. Файлы без ID (экран входа) пропускаем.
pub fn char_id_from_filename(fname: &str) -> Option<u64> {
    let stem = fname.strip_suffix(".txt")?;
    let mut parts = stem.rsplit('_');
    let id = parts.next()?;
    let time = parts.next()?;
    let date = parts.next()?;
    if date.len() == 8 && time.len() == 6 && id.chars().all(|c| c.is_ascii_digit()) {
        id.parse().ok()
    } else {
        None
    }
}

/// Файл чата флота: «Флот_…» (рус.) / «Fleet_…» (англ.) — пишется, если в клиенте включено логирование чатов.
pub fn is_fleet_chat_file(fname: &str) -> bool {
    fname.starts_with("Флот_") || fname.starts_with("Fleet_")
}

/// Строка/шапка чата флота: кто написал (системные сообщения пропускаем); шапка «Сеанс начат» — канал открыт.
pub fn parse_fleet_line(line: &str, char_id: u64) -> Option<Event> {
    let line = line.trim_start_matches('\u{feff}').trim();
    if let Some(c) = SESSION.captures(line) {
        return Some(Event { t: parse_ts(&c[1])?, char_id, kind: EventKind::Fleet(String::new()) });
    }
    let c = TS.captures(line)?;
    let t = parse_ts(&c[1])?;
    let who = CHAT.captures(&c[2])?[1].trim().to_string();
    if who == "EVE System" || who == "Система EVE" || who.is_empty() {
        return None;
    }
    Some(Event { t, char_id, kind: EventKind::Fleet(who) })
}

pub fn is_local_chat_file(fname: &str) -> bool {
    fname.starts_with("Локальный_") || fname.starts_with("Local_")
}

/// Имя персонажа из шапки лога (Listener / Слушатель).
pub fn listener_from_header(text: &str) -> Option<String> {
    for l in text.lines().take(15) {
        let l = l.trim();
        for p in ["Listener:", "Слушатель:"] {
            if let Some(r) = l.strip_prefix(p) {
                return Some(r.trim().to_string());
            }
        }
    }
    None
}

/// Объект погоды: `electric_storm_weather_3` → ("Electrical", 3).
pub fn weather_of(target: &str) -> Option<(String, u8)> {
    static W: Lazy<Regex> = Lazy::new(|| Regex::new(r"^([a-z_]+?)_weather_(\d)$").unwrap());
    let m = W.captures(target)?;
    let raw = &m[1];
    let kind = if raw.contains("electric") {
        "Electrical"
    } else if raw.contains("dark") {
        "Dark"
    } else if raw.contains("exotic") {
        "Exotic"
    } else if raw.contains("fire") || raw.contains("infern") {
        "Firestorm"
    } else if raw.contains("gamma") || raw.contains("caustic") {
        "Gamma"
    } else {
        raw
    };
    Some((kind.to_string(), m[2].parse().unwrap_or(0)))
}

/// Объекты, которые не являются кораблями врагов.
pub fn is_nonship(n: &str) -> bool {
    static R: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?i)weather|Abyssal Depths|Cache|Подавитель|Extraction (?:Sub)?Node|Ударный «Домовой»").unwrap()
    });
    R.is_match(n)
}

/// Семейство врага для группировки спавнов.
pub fn family_of(n: &str) -> String {
    const FAM: &[&str] = &[
        "Leshak", "Overmind", "Tessella", "Lucid", "Ephialtes", "Lucifer", "Kikimora", "Damavik",
        "Vedmak", "Drekavac", "Rodiva", "Tyrannos", "Drifter", "Vila", "Hydra", "Rogue",
        "Disparu", "Devoted", "Tessera",
    ];
    for f in FAM {
        if n.contains(f) {
            return f.to_string();
        }
    }
    n.split_whitespace().last().unwrap_or(n).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local() {
        let e = parse_local_line("\u{feff}[ 2026.12.04 20:00:19 ] Система EVE > Канал изменен на Локальный: Неизвестно", 1).unwrap();
        assert_eq!(e.kind, EventKind::System(None));
        let e = parse_local_line("[ 2026.12.04 20:15:47 ] Система EVE > Канал изменен на Локальный: Tuuriainas*", 1).unwrap();
        assert_eq!(e.kind, EventKind::System(Some("Tuuriainas".into())));
    }

    #[test]
    fn combat() {
        let out = "<color=0xff00ffff><b>1508</b> <color=0x77ffffff><font size=10>на</font> <b><color=0xffffffff><localized hint=\"Ephialtes Spearfisher\">Ephialtes Spearfisher*</b><font size=10><color=0x77ffffff> - <localized hint=\"Medium Vorton Projector II\">Medium Vorton Projector II*</localized> - Попал";
        assert_eq!(classify_combat(&clean(out)), Combat::Out { target: "Ephialtes Spearfisher".into(), dmg: 1508, weapon: "Medium Vorton Projector II".into() });
        assert_eq!(classify_combat("Scylla Tyrannos*: промах мимо вашего корабля"), Combat::MissIn { source: "Scylla Tyrannos".into() });
        assert_eq!(classify_combat("355 из Vila Swarmer* - Пробил"), Combat::In { source: "Vila Swarmer".into(), dmg: 355 });
        assert_eq!(classify_combat("146 из Ephialtes Dissipator* - Praedormitan Missile* - Попал"), Combat::In { source: "Ephialtes Dissipator".into(), dmg: 146 });
        assert_eq!(classify_combat("355 из Hostile Pilot[-TEST](Catalyst*) - Light Neutron Blaster II* - Попал"), Combat::In { source: "Hostile Pilot".into(), dmg: 355 });
        assert_eq!(classify_combat("109 ГДж энергии нейтрализовано Ephialtes Dissipator* - Ephialtes Dissipator*"), Combat::Neut { source: "Ephialtes Dissipator".into(), amount: 109 });
    }

    #[test]
    fn neut_and_scram_ru_en() {
        // реальные строки журнала пользователя (русский клиент)
        let neut = "<color=0xffe57f7f><b>73 ГДж</b><color=0x77ffffff><font size=10> энергии нейтрализовано </font><b><color=0xffffffff><localized hint=\"Elite Lucifer Cynabal\">Elite Lucifer Cynabal*</b><color=0x77ffffff><font size=10> - <localized hint=\"Elite Lucifer Cynabal\">Elite Lucifer Cynabal*</font>";
        assert_eq!(classify_combat(&clean(neut)), Combat::Neut { source: "Elite Lucifer Cynabal".into(), amount: 73 });
        assert_eq!(classify_combat("40 GJ energy neutralized Lucid Firewatcher* - Lucid Firewatcher*"), Combat::Neut { source: "Lucid Firewatcher".into(), amount: 40 });
        let scram = "<color=0xffffffff><b>Попытка варп-глушения:</b> <color=0x77ffffff><font size=10>источник</font> <color=0xffffffff><b><localized hint=\"Ephialtes Spearfisher\">Ephialtes Spearfisher*,</b> <color=0x77ffffff><font size=10>цель <b><color=0xffffffff></font>вы!";
        assert_eq!(classify_combat(&clean(scram)), Combat::Scram { source: "Ephialtes Spearfisher".into() });
        assert_eq!(classify_combat("Warp scramble attempt from Ephialtes Spearfisher* to you!"), Combat::Scram { source: "Ephialtes Spearfisher".into() });
        assert_eq!(classify_combat("Warp disruption attempt from Scylla Tyrannos* to you!"), Combat::Scram { source: "Scylla Tyrannos".into() });
        assert_eq!(classify_combat("Попытка варп-глушения: источник  Catalyst* [-TEST]  [Hostile Pilot] -, цель вы!"), Combat::Scram { source: "Hostile Pilot".into() });
        // скрам по другому кораблю флота — не наш
        assert_eq!(classify_combat("Попытка варп-глушения: источник Scylla Tyrannos*, цель  Imperial Navy Infiltrator* [CORP]  [Imperial Navy Infiltrator*] -"), Combat::Other);
    }

    #[test]
    fn friendly_pilots() {
        // реальные строки пользователя: свои дроны с ремонтом (во вторых скобках — тип со «*») — не группа
        let own_drone = "<color=0xffccff66><b>63</b><color=0x77ffffff><font size=10> единиц запаса прочности брони отремонтировано </font><b><color=0xffffffff><font size=12><color=0xFFFFB300> <u><b><localized hint=\"Imperial Navy Infiltrator\">Imperial Navy Infiltrator*</b></u></color></font> [<b>CORP</b>]  [<localized hint=\"Imperial Navy Infiltrator\">Imperial Navy Infiltrator*]<color=0xFFFFFFFF><b> -</b><color=0x77ffffff><font size=10> - <localized hint=\"Small Remote Armor Repairer II\">Small Remote Armor Repairer II*</font>";
        assert_eq!(classify_combat(&clean(own_drone)), Combat::Other);
        let scram_drone = "Попытка варп-глушения: источник Scylla Tyrannos*, цель  Imperial Navy Infiltrator* [CORP]  [Imperial Navy Infiltrator*] -";
        assert_eq!(classify_combat(scram_drone), Combat::Other);
        // сопартиец-игрок
        assert_eq!(
            classify_combat("63 единиц запаса прочности брони отремонтировано  Vexor* [CORP]  [Alt Pilot] - - Medium Remote Armor Repairer II*"),
            Combat::Friendly { pilot: "Alt Pilot".into() }
        );
        assert_eq!(
            classify_combat("312 remote shield boosted by Kestrel* [TICK]  [Other Pilot] - - Small Remote Shield Booster II*"),
            Combat::Friendly { pilot: "Other Pilot".into() }
        );
        assert_eq!(
            classify_combat("Попытка варп-глушения: источник Scylla Tyrannos*, цель  Ishtar* [ABC]  [Some Pilot] -"),
            Combat::Friendly { pilot: "Some Pilot".into() }
        );
        // чат флота
        let e = parse_fleet_line("[ 2026.12.04 20:01:00 ] Some Pilot > го", 1).unwrap();
        assert_eq!(e.kind, EventKind::Fleet("Some Pilot".into()));
        assert!(parse_fleet_line("[ 2026.12.04 20:01:00 ] Система EVE > MOTD", 1).is_none());
        let e = parse_fleet_line("  Сеанс начат: 2026.12.04 19:58:00", 1).unwrap();
        assert_eq!(e.kind, EventKind::Fleet(String::new()));
        assert!(is_fleet_chat_file("Флот_20261204_195800_90000001.txt"));
    }

    #[test]
    fn misc() {
        assert_eq!(char_id_from_filename("Локальный_20261204_195724_90000001.txt"), Some(90000001));
        assert_eq!(char_id_from_filename("20261204_195724_90000001.txt"), Some(90000001));
        assert_eq!(char_id_from_filename("20261204_195711.txt"), None);
        assert_eq!(weather_of("electric_storm_weather_3"), Some(("Electrical".into(), 3)));
        assert_eq!(family_of("Benthic Abyssal Overmind"), "Overmind");
    }
}
