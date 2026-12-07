//! Справочник тиров абисса: филаменты и Овермайнды. Правится здесь, одной таблицей.
//!
//! Тир забега (0–6) берётся из трёх источников, по приоритету:
//! 1. `manual` — пользователь выбрал «сейчас жгу: T5 Electrical» или поправил забег вручную;
//! 2. `esi` — за окно между снимками ассетов сожжены филаменты одного вида;
//! 3. `overmind` — в комнате был Овермайнд (своя версия на каждом тире).
//!
//! Число в имени объекта погоды (`electric_storm_weather_3`) — сила погоды, а не тир.

/// Тиры филаментов: слово в названии предмета → тир.
pub const FILAMENT_TIERS: &[(&str, u8)] = &[
    ("Tranquil", 0),
    ("Calm", 1),
    ("Agitated", 2),
    ("Fierce", 3),
    ("Raging", 4),
    ("Chaotic", 5),
    ("Cataclysmic", 6),
];

/// Типы погоды — слово в названии филамента («Chaotic Electrical Filament»).
pub const WEATHERS: &[&str] = &["Electrical", "Dark", "Exotic", "Firestorm", "Gamma"];

/// Овермайнд (босс роевых дронов) по тирам: (первое слово имени, тир, type_id).
/// Урон: Photic ~108, Twilit ~274, Bathyic ~387, Benthic ~595 HP/s. Endobenthic — с T6, type_id не сверен.
pub const OVERMINDS: &[(&str, u8, Option<i32>)] = &[
    ("Photic", 1, Some(47876)),
    ("Twilit", 2, Some(47877)),
    ("Bathyic", 3, Some(47878)),
    ("Hadal", 4, Some(47879)),
    ("Benthic", 5, Some(47880)),
    ("Endobenthic", 6, None),
];

pub const SOURCE_MANUAL: &str = "manual";
pub const SOURCE_ESI: &str = "esi";
pub const SOURCE_OVERMIND: &str = "overmind";
/// Только для живого забега: тир последнего забега персонажа за 2 часа («вероятно»).
pub const SOURCE_RECENT: &str = "recent";

/// Приоритет источника: больше — важнее.
pub fn source_rank(s: Option<&str>) -> u8 {
    match s {
        Some(SOURCE_MANUAL) => 3,
        Some(SOURCE_ESI) => 2,
        Some(SOURCE_OVERMIND) => 1,
        _ => 0,
    }
}

/// Филамент, разобранный из названия предмета.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filament {
    /// `None` — спец-филамент (Proving, ивентовые).
    pub tier: Option<u8>,
    pub weather: Option<String>,
}

/// «Chaotic Electrical Filament» → тир 5, Electrical. `None` — это не филамент.
pub fn parse_filament(name: &str) -> Option<Filament> {
    if !name.contains("Filament") {
        return None;
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let has = |w: &str| words.iter().any(|x| x.eq_ignore_ascii_case(w));
    let special = has("Proving");
    let tier = if special { None } else { FILAMENT_TIERS.iter().find(|(w, _)| has(w)).map(|x| x.1) };
    let weather = WEATHERS.iter().find(|w| has(w)).map(|w| w.to_string());
    Some(Filament { tier, weather })
}

/// Слово тира: 5 → «Chaotic».
pub fn tier_word(tier: u8) -> Option<&'static str> {
    FILAMENT_TIERS.iter().find(|x| x.1 == tier).map(|x| x.0)
}

/// Название филамента без слова Filament: (5, Electrical) → «Chaotic Electrical».
pub fn filament_label(tier: u8, weather: Option<&str>) -> String {
    let w = tier_word(tier).map(str::to_string).unwrap_or_else(|| format!("T{tier}"));
    match weather {
        Some(x) => format!("{w} {x}"),
        None => w,
    }
}

/// Тир Овермайнда по имени врага: «Benthic Abyssal Overmind» → 5.
pub fn overmind_tier(enemy: &str) -> Option<u8> {
    if !enemy.contains("Overmind") {
        return None;
    }
    let first = enemy.split_whitespace().next()?;
    OVERMINDS.iter().find(|(w, _, _)| first.eq_ignore_ascii_case(w)).map(|x| x.1)
}

/// Тир Овермайнда по type_id.
pub fn overmind_tier_by_type(type_id: i32) -> Option<u8> {
    OVERMINDS.iter().find(|x| x.2 == Some(type_id)).map(|x| x.1)
}

/// Тир по Овермайнду среди имён врагов (если встретилось несколько — старший).
pub fn overmind_tier_of<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<u8> {
    names.into_iter().filter_map(overmind_tier).max()
}

/// Тир по Овермайнду в комнатах сохранённого забега.
pub fn overmind_tier_of_run(r: &crate::model::RunSummary) -> Option<u8> {
    overmind_tier_of(r.rooms.iter().flat_map(|x| x.enemies.iter().map(String::as_str)))
}

/// Нормализовать тип погоды, выбранный пользователем («electrical» → «Electrical»).
pub fn norm_weather(w: &str) -> Option<String> {
    WEATHERS.iter().find(|x| x.eq_ignore_ascii_case(w.trim())).map(|x| x.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filaments() {
        assert_eq!(parse_filament("Chaotic Electrical Filament"), Some(Filament { tier: Some(5), weather: Some("Electrical".into()) }));
        assert_eq!(parse_filament("Calm Dark Filament").unwrap().tier, Some(1));
        assert_eq!(parse_filament("Tranquil Gamma Filament").unwrap().tier, Some(0));
        assert_eq!(parse_filament("Cataclysmic Firestorm Filament").unwrap().tier, Some(6));
        let p = parse_filament("Calm Exotic Proving Filament").unwrap();
        assert_eq!(p.tier, None);
        assert_eq!(parse_filament("Triglavian Survey Database"), None);
        assert_eq!(filament_label(5, Some("Electrical")), "Chaotic Electrical");
        assert_eq!(norm_weather("dark"), Some("Dark".into()));
    }

    #[test]
    fn overminds() {
        assert_eq!(overmind_tier("Photic Abyssal Overmind"), Some(1));
        assert_eq!(overmind_tier("Twilit Abyssal Overmind"), Some(2));
        assert_eq!(overmind_tier("Bathyic Abyssal Overmind"), Some(3));
        assert_eq!(overmind_tier("Hadal Abyssal Overmind"), Some(4));
        assert_eq!(overmind_tier("Benthic Abyssal Overmind"), Some(5));
        assert_eq!(overmind_tier("Endobenthic Abyssal Overmind"), Some(6));
        assert_eq!(overmind_tier("Strikeneedle Tessella"), None);
        assert_eq!(overmind_tier_by_type(47880), Some(5));
        assert_eq!(overmind_tier_of(["Lucid Warden", "Benthic Abyssal Overmind"]), Some(5));
    }

    #[test]
    fn ranks() {
        assert!(source_rank(Some(SOURCE_MANUAL)) > source_rank(Some(SOURCE_ESI)));
        assert!(source_rank(Some(SOURCE_ESI)) > source_rank(Some(SOURCE_OVERMIND)));
        assert_eq!(source_rank(Some(SOURCE_RECENT)), 0);
    }
}
