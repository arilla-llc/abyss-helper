//! Справочник способностей NPC абисса — то, что EVE в журнал боя не пишет (сетки, пейнтеры, дампы,
//! дизрапторы наведения, ремонт друг друга), плюс нейт/скрам, чтобы предупредить до первого цикла.
//!
//! Источники (сверены между собой, в таблицу — только то, что есть в таблицах способностей):
//! - [SC] Signal Cartel wiki «Abyssal Enemies» (копия: https://mov-edx-aex.github.io/sc-wiki-clone/Abyssal_Enemies.html,
//!   оригинал — wiki.signalcartel.space, ред. 21.11.2023) — таблицы по фракциям;
//! - [EU] EVE University «Possible rooms in Abyssal Deadspace»
//!   (https://wiki.eveuniversity.org/Possible_rooms_in_Abyssal_Deadspace) — столбец EWAR в таблицах комнат.
//!
//! Нет в таблице — уверенных данных нет (или способностей нет): Lucid Escort/Aegis/Watchman, Ephialtes Lancer,
//! Karybdis Tyrannos, Tessella-«needle/lance», Tessera, Overmind T1–T4, Kikimora/Damavik/Drekavac «Striking»,
//! Harrowing Vedmak, Vila Swarmer, Devoted Hunter, Disparu Skybreaker/Stormbringer/Thunderchild/Attacker/Assault.
//! **Scylla Tyrannos** — сознательно без способностей: у неё три варианта с одним именем в журнале
//! (Entanglement — сетки, Nullcharge — нейты, Nullwarp — скрам [SC]); нейт/скрам видны в журнале как факт.
//! ECM ни у одного NPC абисса в источниках нет — вид `ecm` поддержан на будущее.

/// Вид угрозы (как в `RoomThreat::kind`).
pub const NEUT: &str = "neut";
pub const SCRAM: &str = "scram";
pub const WEB: &str = "web";
pub const PAINT: &str = "paint";
pub const ECM: &str = "ecm";
pub const DAMP: &str = "damp";
/// Дизраптор наведения / ракет (tracking / guidance disruptor).
pub const TD: &str = "td";
/// Ремонт друг друга (remote armor / shield).
pub const REP: &str = "rep";
/// Урон по нам (только из журнала).
pub const DPS: &str = "dps";

/// Приоритет вывода: скрам > сетка > нейт > ECM/дампы/дизрапторы > пейнтер > лечат друг друга > урон.
pub const PRIORITY: &[&str] = &[SCRAM, WEB, NEUT, ECM, DAMP, TD, PAINT, REP, DPS];

pub fn priority(kind: &str) -> usize {
    PRIORITY.iter().position(|k| *k == kind).unwrap_or(PRIORITY.len())
}

/// Имя NPC (точно, как в журнале) → способности.
pub const NPC_ABILITIES: &[(&str, &[&str])] = &[
    // ── Drifters: Lucid (Sleeper-подобные) — [SC] Sleepers, [EU]
    ("Lucid Firewatcher", &[NEUT]),
    ("Lucid Sentinel", &[NEUT]),
    ("Lucid Warden", &[WEB]),
    ("Lucid Upholder", &[WEB]),
    ("Lucid Deepwatcher", &[PAINT]),
    ("Lucid Preserver", &[REP]), // [SC] remote armor reps
    // ── Drifters: Ephialtes — [SC], [EU]
    ("Ephialtes Spearfisher", &[SCRAM]),
    ("Ephialtes Dissipator", &[NEUT]),
    ("Ephialtes Entangler", &[WEB]),
    ("Ephialtes Illuminator", &[PAINT]),
    ("Ephialtes Obfuscator", &[DAMP]),
    ("Ephialtes Confuser", &[TD]),
    // ── Rogue drones — [SC], [EU]
    ("Snarecaster Tessella", &[WEB]),
    ("Spotlighter Tessella", &[PAINT]),
    ("Gazedimmer Tessella", &[DAMP]),
    ("Fogcaster Tessella", &[TD]),
    ("Fieldweaver Tessella", &[REP]), // remote shield reps
    ("Plateforger Tessella", &[REP]), // remote armor reps
    ("Benthic Abyssal Overmind", &[WEB]), // сетка до 15 км
    ("Endobenthic Abyssal Overmind", &[WEB]),
    // ── Triglavian — [SC], [EU]
    ("Anchoring Damavik", &[SCRAM]),
    ("Anchoring Vila Damavik", &[SCRAM]),
    ("Tangling Damavik", &[WEB]),
    ("Tangling Vila Damavik", &[WEB]),
    ("Tangling Kikimora", &[WEB]),
    ("Starving Damavik", &[NEUT]),
    ("Starving Vedmak", &[NEUT]),
    ("Ghosting Damavik", &[TD]),
    ("Ghosting Vila Damavik", &[TD]),
    ("Ghosting Kikimora", &[TD]),
    ("Shining Drekavac", &[PAINT]),
    ("Shining Vila Damavik", &[PAINT]),
    ("Blinding Vila Damavik", &[DAMP]),
    ("Renewing Rodiva", &[REP]),
    ("Renewing Leshak", &[REP]),
    ("Striking Leshak", &[REP]),
    ("Blinding Leshak", &[DAMP, REP]),
    ("Starving Leshak", &[NEUT, REP]),
    ("Tangling Leshak", &[WEB, REP]),
    // ── Angel (Lucifer) — [SC], [EU]
    ("Lucifer Echo", &[SCRAM, WEB]),
    ("Lucifer Cynabal", &[WEB, NEUT]),
    ("Elite Lucifer Cynabal", &[WEB, NEUT]),
    ("Elite Lucifer Dramiel", &[WEB]), // [SC]
    ("Lucifer Fury", &[NEUT]),
    ("Lucifer Ixion", &[PAINT, TD]), // TP + guidance disruptor
    ("Lucifer Medusa", &[DAMP]),
    ("Lucifer Swordspine", &[PAINT]),
    ("Lucifer Burst", &[REP]), // remote shield reps [SC]
    // ── Sansha (Devoted) — [SC]; Knight — также [EU]
    ("Devoted Trapper", &[SCRAM]),
    ("Devoted Knight", &[WEB, NEUT]),
    ("Devoted Fisher", &[WEB]),
    ("Devoted Smith", &[NEUT]),
    ("Devoted Lookout", &[DAMP]),
    ("Devoted Herald", &[TD]),
    ("Devoted Torchbearer", &[PAINT]),
    ("Devoted Priest", &[REP]), // remote shield boosts
    // ── EDENCOM (Disparu Troop) — [SC]; Drainer Enforcer, Arrester Marshal — также [EU]
    ("Arrester Pacifier Disparu Troop", &[WEB]),
    ("Arrester Marshal Disparu Troop", &[WEB]),
    ("Drainer Pacifier Disparu Troop", &[NEUT]),
    ("Drainer Enforcer Disparu Troop", &[NEUT]),
    ("Drainer Marshal Disparu Troop", &[NEUT]),
    ("Marker Pacifier Disparu Troop", &[PAINT]),
    ("Marker Enforcer Disparu Troop", &[PAINT]),
];

/// Способности NPC по справочнику; неизвестный — пусто.
pub fn abilities(name: &str) -> &'static [&'static str] {
    NPC_ABILITIES.iter().find(|(n, _)| *n == name).map(|x| x.1).unwrap_or(&[])
}

/// Короткая подпись способности для UI/отладки.
pub fn label(kind: &str) -> &'static str {
    match kind {
        NEUT => "нейт",
        SCRAM => "скрам",
        WEB => "сетка",
        PAINT => "пейнтер",
        ECM => "ECM",
        DAMP => "дамп",
        TD => "дизраптор",
        REP => "ремонт своих",
        DPS => "урон",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        assert_eq!(abilities("Ephialtes Spearfisher"), &[SCRAM]);
        assert_eq!(abilities("Elite Lucifer Cynabal"), &[WEB, NEUT]);
        assert!(abilities("Scylla Tyrannos").is_empty(), "варианты с одним именем — без справочника");
        assert!(abilities("Vila Swarmer").is_empty());
        // без повторов имён
        let mut names: Vec<&str> = NPC_ABILITIES.iter().map(|x| x.0).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n);
        assert!(priority(SCRAM) < priority(WEB) && priority(WEB) < priority(NEUT) && priority(NEUT) < priority(PAINT));
    }
}
