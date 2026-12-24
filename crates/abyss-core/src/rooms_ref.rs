//! Кто ещё может быть в комнате: по первым увиденным врагам — остальные NPC похожих комнат.
//!
//! Журнал EVE не знает врага, пока тот не выстрелил (или мы в него), а знать о скраме хочется сразу. Комнаты
//! абисса — типовые: по увиденным именам подбираются подходящие ([`ROOMS`] + свои прошлые комнаты), и способности
//! ещё не увиденных NPC показываются как «возможно» (`RoomThreat::source = "maybe"`). Это подсказка, а не факт: в
//! историю и в обмен она не попадает.
//!
//! Источник составов: EVE University «Possible rooms in Abyssal Deadspace»
//! (https://wiki.eveuniversity.org/Possible_rooms_in_Abyssal_Deadspace). Список там неполный, а составы даны
//! диапазонами, поэтому без точного совпадения берутся самые похожие комнаты.

use crate::npc_ref as nr;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Меньше этой доли подходящих комнат — о способности не говорим.
const MIN_SHARE: f64 = 0.25;
/// NPC на одну способность.
const MAX_MOBS: usize = 3;

/// (тир, имена через «|»). `Семейство *` — любой NPC семейства ([`WILD`]).
const ROOMS: &[(u8, &str)] = &[
    // ── T1
    (1, "Skybreaker Disparu Troop|Attacker Pacifier Disparu Troop|Marker Pacifier Disparu Troop"),
    (1, "Attacker Marshal Disparu Troop"),
    (1, "Tessella needle *|Tessella lance *|Striking Damavik"),
    (1, "Photic Abyssal Overmind|Tessella needle *"),
    (1, "Lucifer *"),
    (1, "Lucifer Cynabal|Lucifer *"),
    (1, "Lucifer Ixion|Lucifer *"),
    (1, "Lucid Escort|Lucid Aegis|Lucid Firewatcher|Lucid Warden|Ephialtes Lancer|Ephialtes Illuminator|Ephialtes Spearfisher"),
    (1, "Lucid Watchman|Lucid Upholder|Lucid Sentinel|Lucid Escort|Lucid Aegis|Lucid Firewatcher|Lucid Warden|Ephialtes Lancer|Ephialtes Illuminator|Ephialtes Spearfisher|Scylla Tyrannos"),
    (1, "Scylla Tyrannos|Ephialtes Lancer|Karybdis Tyrannos"),
    (1, "Lucid Deepwatcher"),
    (1, "Striking Kikimora|Striking Damavik"),
    (1, "Striking Damavik|Anchoring Damavik|Ghosting Damavik"),
    (1, "Striking Vila Damavik|Anchoring Vila Damavik|Shining Vila Damavik"),
    (1, "Striking Drekavac|Shining Drekavac"),
    (1, "Striking Leshak|Blinding Leshak"),
    (1, "Devoted Hunter|Devoted Trapper|Devoted Torchbearer"),
    (1, "Devoted Knight"),
    // ── T2
    (2, "Arrester Marshal Disparu Troop|Thunderchild Disparu Troop|Drainer Enforcer Disparu Troop|Stormbringer Disparu Troop|Skybreaker Disparu Troop"),
    (2, "Blastneedle Tessella|Sparkneedle Tessella|Fogcaster Tessella"),
    (2, "Embergrip Tessera|Blastgrip Tessera|Snarecaster Tessella|Fieldweaver Tessella|Plateforger Tessella"),
    (2, "Twilit Abyssal Overmind|Gazedimmer Tessella"),
    (2, "Lucifer Ixion|Lucifer Cynabal|Elite Lucifer Cynabal|Lucifer *"),
    (2, "Ephialtes Lancer|Ephialtes Dissipator"),
    (2, "Lucid Escort|Lucid Warden|Lucid Firewatcher"),
    (2, "Lucid Deepwatcher|Ephialtes Obfuscator|Lucid Escort"),
    (2, "Lucid Watchman|Lucid Sentinel|Scylla Tyrannos"),
    (2, "Karybdis Tyrannos|Ephialtes Obfuscator"),
    (2, "Ephialtes Entangler|Lucid Aegis|Lucid Preserver"),
    (2, "Shining Drekavac|Striking Damavik"),
    (2, "Striking Kikimora|Renewing Rodiva"),
    (2, "Striking Damavik|Striking Kikimora|Striking Drekavac"),
    (2, "Striking Leshak|Tangling Leshak"),
    (2, "Harrowing Vedmak|Striking Damavik|Tangling Damavik"),
    (2, "Striking Vila Damavik|Tangling Vila Damavik|Vila Swarmer"),
    (2, "Striking Damavik|Starving Damavik|Striking Kikimora"),
    // ── T3
    (3, "Attacker Marshal Disparu Troop|Thunderchild Disparu Troop|Drainer Enforcer Disparu Troop|Marker Pacifier Disparu Troop"),
    (3, "Emberlance Tessella|Strikelance Tessella|Fieldweaver Tessella|Spotlighter Tessella"),
    (3, "Bathyic Abyssal Overmind|Blastneedle Tessella|Gazedimmer Tessella|Fogcaster Tessella"),
    (3, "Emberlance Tessella|Fogcaster Tessella|Gazedimmer Tessella|Renewing Rodiva"),
    (3, "Sparkgrip Tessera|Strikegrip Tessera|Embergrip Tessera|Plateforger Tessella|Snarecaster Tessella"),
    (3, "Lucifer Ixion|Lucifer Cynabal|Elite Lucifer Cynabal|Lucifer *"),
    (3, "Lucid Deepwatcher|Ephialtes Lancer|Lucid Escort|Lucid Aegis"),
    (3, "Lucid Upholder|Lucid Firewatcher|Lucid Escort|Lucid Aegis|Lucid Warden"),
    (3, "Karybdis Tyrannos|Scylla Tyrannos|Ephialtes *"),
    (3, "Ephialtes Lancer|Scylla Tyrannos|Ephialtes Confuser|Ephialtes Illuminator"),
    (3, "Striking Damavik|Ghosting Kikimora|Renewing Rodiva|Striking Drekavac"),
    (3, "Striking Leshak|Renewing Leshak|Gazedimmer Tessella"),
    (3, "Harrowing Vedmak|Starving Vedmak|Ghosting Damavik|Striking Damavik"),
    (3, "Harrowing Vila Vedmak|Striking Vila Damavik|Anchoring Vila Damavik|Vila Swarmer"),
    (3, "Devoted Knight|Devoted *"),
    // ── T4
    (4, "Marker Pacifier Disparu Troop|Assault Enforcer Disparu Troop|Thunderchild Disparu Troop|Arrester Marshal Disparu Troop"),
    (4, "Hadal Abyssal Overmind|Spotlighter Tessella|Fogcaster Tessella|Fieldweaver Tessella|Emberneedle Tessella"),
    (4, "Blastlance Tessella|Snarecaster Tessella|Spotlighter Tessella"),
    (4, "Blastlance Tessella|Snarecaster Tessella|Renewing Rodiva"),
    (4, "Strikegrip Tessera|Sparkgrip Tessera|Embergrip Tessera|Fieldweaver Tessella|Plateforger Tessella|Snarecaster Tessella"),
    (4, "Lucifer Ixion|Lucifer Cynabal|Elite Lucifer Cynabal|Lucifer *"),
    (4, "Lucid Deepwatcher|Ephialtes Dissipator|Lucid Firewatcher|Lucid Aegis"),
    (4, "Karybdis Tyrannos|Scylla Tyrannos"),
    (4, "Lucid Watchman|Lucid Upholder|Lucid Sentinel|Scylla Tyrannos|Ephialtes *|Lucid *"),
    (4, "Harrowing Vedmak|Starving Vedmak|Anchoring Damavik"),
    (4, "Leshak *|Snarecaster Tessella"),
    (4, "Harrowing Vila Vedmak|Shining Vila Damavik|Ghosting Vila Damavik|Anchoring Vila Damavik|Vila Swarmer"),
    (4, "Striking Drekavac|Shining Drekavac|Renewing Rodiva|Kikimora *|Anchoring Damavik"),
    (4, "Devoted Knight|Devoted *"),
    // ── T5
    (5, "Marker Pacifier Disparu Troop|Assault Enforcer Disparu Troop|Thunderchild Disparu Troop|Arrester Marshal Disparu Troop|Drainer Marshal Disparu Troop"),
    (5, "Benthic Abyssal Overmind|Snarecaster Tessella|Fogcaster Tessella|Fieldweaver Tessella|Spotlighter Tessella"),
    (5, "Embergrip Tessera|Blastgrip Tessera|Sparkgrip Tessera|Plateforger Tessella|Snarecaster Tessella"),
    (5, "Emberlance Tessella|Blastlance Tessella|Spotlighter Tessella|Gazedimmer Tessella"),
    (5, "Scylla Tyrannos|Ephialtes Spearfisher|Lucid Watchman|Ephialtes Lancer|Lucid Upholder"),
    (5, "Karybdis Tyrannos|Ephialtes Dissipator|Scylla Tyrannos|Ephialtes Entangler|Ephialtes Illuminator"),
    (5, "Lucid Deepwatcher|Lucid Escort"),
    (5, "Harrowing Vedmak|Starving Vedmak|Starving Damavik|Tangling Damavik"),
    (5, "Tangling Leshak|Warding Leshak|Renewing Leshak|Plateforger Tessella|Spotlighter Tessella"),
    (5, "Harrowing Vila Vedmak|Ghosting Vila Damavik|Anchoring Vila Damavik|Striking Vila Damavik|Vila Swarmer"),
    (5, "Tangling Damavik|Striking Kikimora|Striking Drekavac"),
    // ── T6
    (6, "Spotlighter Tessella|Gazedimmer Tessella|Snarecaster Tessella|Fogcaster Tessella|Endobenthic Abyssal Overmind"),
    (6, "Lucid Escort|Lucid Aegis|Ephialtes Lancer|Lucid Deepwatcher"),
    (6, "Harrowing Vedmak|Striking Damavik|Tangling Damavik|Starving Damavik"),
];

/// «Любой из» в таблице источника.
const WILD: &[(&str, &[&str])] = &[
    ("Tessella needle *", &["Emberneedle Tessella", "Strikeneedle Tessella", "Blastneedle Tessella", "Sparkneedle Tessella"]),
    ("Tessella lance *", &["Emberlance Tessella", "Strikelance Tessella", "Blastlance Tessella", "Sparklance Tessella"]),
    ("Lucifer *", &["Lucifer Dramiel", "Elite Lucifer Dramiel", "Lucifer Echo", "Lucifer Medusa", "Lucifer Fury", "Lucifer Swordspine", "Lucifer Burst"]),
    ("Devoted *", &["Devoted Hunter", "Devoted Smith", "Devoted Herald", "Devoted Trapper", "Devoted Torchbearer", "Devoted Fisher", "Devoted Lookout", "Devoted Priest"]),
    ("Ephialtes *", &["Ephialtes Lancer", "Ephialtes Spearfisher", "Ephialtes Illuminator", "Ephialtes Dissipator", "Ephialtes Entangler", "Ephialtes Obfuscator", "Ephialtes Confuser"]),
    ("Lucid *", &["Lucid Escort", "Lucid Aegis", "Lucid Warden", "Lucid Firewatcher", "Lucid Preserver"]),
    ("Leshak *", &["Striking Leshak", "Blinding Leshak", "Starving Leshak", "Tangling Leshak", "Renewing Leshak"]),
    ("Kikimora *", &["Striking Kikimora", "Tangling Kikimora", "Ghosting Kikimora"]),
];

fn expand(room: &'static str) -> BTreeSet<&'static str> {
    room.split('|')
        .flat_map(|n| match WILD.iter().find(|w| w.0 == n) {
            Some(w) => w.1.to_vec(),
            None => vec![n],
        })
        .collect()
}

/// Комната своей истории: тир забега и имена врагов.
pub type PastRoom = (Option<u8>, BTreeSet<String>);

/// Что ещё может быть в комнате: (способность, NPC — вероятные первыми), по приоритету способностей.
/// `seen` — уже увиденные враги; их способности (и виды из `known`) не повторяются.
pub fn maybe(seen: &[&str], known: &[&str], tier: Option<u8>, past: &[PastRoom]) -> Vec<(&'static str, Vec<String>)> {
    if seen.is_empty() {
        return vec![];
    }
    let table: Vec<(Option<u8>, BTreeSet<&str>)> = ROOMS.iter().map(|(t, r)| (Some(*t), expand(r))).collect();
    let all = || table.iter().map(|(t, r)| (*t, r.clone())).chain(past.iter().map(|(t, r)| (*t, r.iter().map(String::as_str).collect::<BTreeSet<&str>>())));
    let hits = |r: &BTreeSet<&str>| seen.iter().filter(|n| r.contains(**n)).count();
    // ближе по тиру — лучше: свой тир → соседние → любой; в каждом — комнаты с наибольшим числом увиденных имён
    let far = |t: Option<u8>, d: u8| tier.is_none() || t.is_none_or(|x| x.abs_diff(tier.unwrap_or(0)) <= d);
    let mut rooms: Vec<BTreeSet<&str>> = vec![];
    for d in [0u8, 1, 9] {
        let v: Vec<BTreeSet<&str>> = all().filter(|(t, _)| far(*t, d)).map(|x| x.1).collect();
        let best = v.iter().map(&hits).max().unwrap_or(0);
        rooms = v.into_iter().filter(|r| hits(r) == best).collect();
        if best == seen.len() {
            break;
        }
        if best == 0 {
            rooms.clear();
        }
    }
    let n = rooms.len() as f64;
    let mut out = vec![];
    for kind in nr::PRIORITY.iter().filter(|k| **k != nr::DPS && !known.contains(*k)) {
        let has = |m: &str| !seen.contains(&m) && nr::abilities(m).contains(kind);
        let share = rooms.iter().filter(|r| r.iter().any(|m| has(m))).count() as f64 / n.max(1.0);
        if rooms.is_empty() || share < MIN_SHARE {
            continue;
        }
        let mut mobs: HashMap<&str, usize> = HashMap::new();
        for m in rooms.iter().flat_map(|r| r.iter().filter(|m| has(m))) {
            *mobs.entry(m).or_default() += 1;
        }
        let mobs: BTreeMap<(std::cmp::Reverse<usize>, &str), ()> = mobs.into_iter().map(|(m, c)| ((std::cmp::Reverse(c), m), ())).collect();
        out.push((*kind, mobs.into_keys().take(MAX_MOBS).map(|x| x.1.to_string()).collect()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(v: &[(&'static str, Vec<String>)]) -> Vec<&'static str> {
        v.iter().map(|x| x.0).collect()
    }

    /// Каждое имя со способностью в справочнике должно встречаться в составах, а «*» — раскрываться.
    #[test]
    fn table_is_consistent() {
        let all: BTreeSet<&str> = ROOMS.iter().flat_map(|(_, r)| expand(r)).collect();
        assert!(all.iter().all(|n| !n.contains('*')), "нераскрытое семейство");
        let missing: Vec<&str> = nr::NPC_ABILITIES.iter().map(|x| x.0).filter(|n| !all.contains(n)).collect();
        // в составах источника этих NPC нет (есть только в таблицах способностей)
        assert_eq!(missing, vec!["Blinding Vila Damavik", "Arrester Pacifier Disparu Troop", "Drainer Pacifier Disparu Troop", "Marker Enforcer Disparu Troop"]);
    }

    #[test]
    fn first_mob_tells_the_rest_without_history() {
        // T5, первым ударил Lancer: в таких комнатах скрамит Spearfisher, ставит сетку Upholder
        let v = maybe(&["Ephialtes Lancer"], &[], Some(5), &[]);
        assert_eq!(v[0], ("scram", vec!["Ephialtes Spearfisher".to_string()]));
        assert_eq!(kinds(&v), vec!["scram", "web"]);
        // увидели самого скрамера — «возможно скрам» больше не говорим
        let v = maybe(&["Ephialtes Lancer", "Ephialtes Spearfisher"], &["scram"], Some(5), &[]);
        assert_eq!(kinds(&v), vec!["web"]);
        // ничего не видели или имя незнакомо — молчим
        assert!(maybe(&[], &[], Some(5), &[]).is_empty());
        assert!(maybe(&["Unknown Thing"], &[], Some(5), &[]).is_empty());
        // тир неизвестен — по всем
        assert!(!maybe(&["Ephialtes Lancer"], &[], None, &[]).is_empty());
    }

    #[test]
    fn neighbour_tier_and_own_history() {
        // Obfuscator в составах T5 нет — берём соседние тиры и дальше
        let v = maybe(&["Drainer Enforcer Disparu Troop"], &[], Some(6), &[]);
        assert!(!v.is_empty(), "{v:?}");
        // своя история перевешивает: десять таких комнат были с нейтом
        let room: PastRoom = (Some(5), ["Ephialtes Lancer", "Ephialtes Dissipator"].iter().map(|s| s.to_string()).collect());
        let v = maybe(&["Ephialtes Lancer"], &[], Some(5), &vec![room; 10]);
        assert_eq!(kinds(&v), vec!["neut"]);
    }
}
