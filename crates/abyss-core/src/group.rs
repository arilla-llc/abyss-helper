//! Групповые забеги и доли лута.
//!
//! **Свои окна.** Несколько персонажей на одном компе вошли в абисс почти одновременно (старт в пределах
//! [`GROUP_START_S`], из одной системы — по Local перед входом) — это одна группа: `RunSummary.group_id` —
//! id забега группы, начавшегося первым. Филамент группы обычно один, лут — сумма по персонажам (копии
//! трюма / ESI каждого). После выхода всех оверлей спрашивает: лут общий — делить поровну (`split`) или у
//! каждого свой (`own`); ответ запоминается для связки персонажей (`group_prefs`). В статистике группа —
//! один забег (время от первого входа до последнего выхода).
//!
//! **Другие игроки** (их логов нет): ремонт/перекачка с пилотом «Корабль [ТИКЕР] [Пилот]» в журнале боя,
//! чат флота, ESI `/characters/{id}/fleet/` → `RunSummary.party`. Оверлей спрашивает «сколько человек
//! делили лут» → `party.size`; доля пользователя = свои окна / `size`.
//!
//! **Итог с долей**: `isk_mine` забега = (общий лут группы / окон, если `split`, иначе свой) × доля.
//! Разница с собственным итогом забега — поправка дня (`share_adjust`) в «Сегодня» и статистике.

use crate::model::*;
use crate::store::{local_day, Store};
use crate::tracker::{group_ids, same_entry, GROUP_START_S};
use chrono::{Duration, NaiveDateTime};
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, HashMap};

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "-- выбор «делить лут группы поровну / у каждого свой» для связки своих персонажей
         CREATE TABLE IF NOT EXISTS group_prefs (chars TEXT PRIMARY KEY, mode TEXT NOT NULL);
         -- обмен результатами: случайный идентификатор группового забега (key — group_id группы своих окон или
         -- id забега одиночного участника чужой группы). Ни из персонажей, ни из времени не выводится.
         CREATE TABLE IF NOT EXISTS group_uuids (key TEXT PRIMARY KEY, uuid TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// Ключ связки персонажей: char_id по возрастанию через «+».
pub fn chars_key(ids: &[u64]) -> String {
    let mut v = ids.to_vec();
    v.sort();
    v.dedup();
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("+")
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

fn shift(s: &str, secs: i64) -> String {
    parse_iso(s).map(|t| (t + Duration::seconds(secs)).format("%Y-%m-%dT%H:%M:%S").to_string()).unwrap_or_else(|| s.to_string())
}

/// Подпись доли: «1/3», «2/3».
fn frac_label(k: u32, n: u32) -> String {
    format!("{k}/{n}")
}

/// Вклад забега по копиям трюма, ещё не подтверждённый ESI.
pub(crate) struct ClipPending {
    /// UTC ISO копии «после выхода» — по ней день.
    pub at: String,
    pub items: Vec<RunLootItem>,
    pub burned: Vec<RunBurn>,
    /// Потраченные расходники: ESI их не видит — входят в итог дня всегда.
    pub supplies: Vec<crate::model::RunSupply>,
}

impl ClipPending {
    pub fn isk_in(&self) -> f64 {
        self.items.iter().filter_map(|i| i.isk).sum()
    }
    pub fn isk_out(&self) -> f64 {
        self.burned.iter().map(|b| b.isk).sum::<f64>() + self.isk_supplies()
    }
    pub fn isk_supplies(&self) -> f64 {
        self.supplies.iter().filter_map(|s| s.isk).sum()
    }
}

/// Группа своих окон: участники-забеги по времени входа.
pub(crate) fn group_of(members: &[RunSummary], loot: &HashMap<String, Option<RunLoot>>) -> RunGroup {
    let start = members.iter().map(|r| r.started_at.clone()).min().unwrap_or_default();
    let end = members.iter().map(crate::cargo::run_end).max().unwrap_or_default();
    let dur = match (parse_iso(&start), parse_iso(&end)) {
        (Some(a), Some(b)) => (b - a).num_seconds().max(0),
        _ => members.iter().map(|r| r.duration_s).max().unwrap_or(0),
    };
    let known: Vec<f64> = members
        .iter()
        .filter_map(|r| loot.get(&r.id).cloned().flatten().filter(|l| l.attribution != "pending").map(|l| l.isk_net))
        .collect();
    RunGroup {
        id: members.first().and_then(|r| r.group_id.clone()).unwrap_or_default(),
        run_ids: members.iter().map(|r| r.id.clone()).collect(),
        chars: members.iter().map(|r| r.char_name.clone()).collect(),
        started_at: start,
        duration_s: dur,
        split: members.iter().find_map(|r| r.group_split.clone()),
        isk_net: (!known.is_empty()).then(|| known.iter().sum()),
    }
}

impl Store {
    /// Забеги группы `gid` (по времени входа).
    pub fn group_members(&self, gid: &str) -> Vec<RunSummary> {
        let Some(head) = self.run_by_id(gid) else { return vec![] };
        let from = shift(&head.started_at, -2 * GROUP_START_S);
        let to = shift(&head.started_at, 2 * GROUP_START_S);
        let mut v: Vec<RunSummary> = self
            .runs_between(&from, &to)
            .into_iter()
            .filter(|r| r.group_id.as_deref() == Some(gid))
            .collect();
        v.sort_by(|a, b| a.started_at.cmp(&b.started_at).then(a.id.cmp(&b.id)));
        v
    }

    /// Забеги со стартом в `[from, to]` (UTC ISO).
    pub(crate) fn runs_between(&self, from: &str, to: &str) -> Vec<RunSummary> {
        let Ok(mut st) = self.db.prepare("SELECT json FROM runs WHERE started_at>=?1 AND started_at<=?2 ORDER BY started_at") else {
            return vec![];
        };
        st.query_map(params![from, to], |r| r.get::<_, String>(0))
            .map(|it| it.flatten().filter_map(|j| serde_json::from_str(&j).ok()).collect())
            .unwrap_or_default()
    }

    /// Объединить забег с почти одновременными забегами других своих персонажей (после записи забега).
    /// Выбор «делить/свой» для связки персонажей подставляется из `group_prefs`.
    pub fn regroup(&self, run: &RunSummary) -> Result<(), String> {
        let near: Vec<RunSummary> = self
            .runs_between(&shift(&run.started_at, -2 * GROUP_START_S), &shift(&run.started_at, 2 * GROUP_START_S))
            .into_iter()
            .filter(|r| r.id == run.id || r.char_id != run.char_id)
            .collect();
        let keys: Vec<(String, String, Option<String>)> = near.iter().map(|r| (r.id.clone(), r.started_at.clone(), r.entry_system.clone())).collect();
        let g = group_ids(&keys);
        let gid = g.get(&run.id).cloned();
        let members: Vec<&RunSummary> = match &gid {
            Some(id) => near.iter().filter(|r| g.get(&r.id) == Some(id)).collect(),
            None => near.iter().filter(|r| r.id == run.id).collect(),
        };
        // свои персонажи одной группы — разные
        let mut chars: Vec<u64> = members.iter().map(|r| r.char_id).collect();
        chars.sort();
        chars.dedup();
        let gid = if chars.len() >= 2 { gid } else { None };
        // идентификатор группы для обмена: один на все окна; состав группы изменился (окно с более ранним входом
        // записано позже → другой group_id) — идентификатор переезжает, уже отправленные окна остаются в группе
        if let Some(g) = &gid {
            if self.group_uuid_peek(g).is_none() {
                let old = members.iter().filter_map(|m| m.group_id.as_deref()).chain(members.iter().map(|m| m.id.as_str())).find_map(|k| self.group_uuid_peek(k));
                self.set_group_uuid(g, &old.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()))?;
            }
        }
        let pref = gid.as_ref().and_then(|_| self.group_pref(&chars_key(&chars)));
        let split = members.iter().find_map(|r| r.group_split.clone()).or(pref);
        for m in members {
            let mut r = m.clone();
            let new_split = if gid.is_some() { split.clone() } else { r.group_split.clone() };
            if r.group_id != gid || r.group_split != new_split {
                r.group_id = gid.clone();
                r.group_split = new_split;
                self.update_run(&r)?;
            }
        }
        // филамент сжёг один из своих персонажей — тир по нему на все окна группы
        if let Some(g) = &gid {
            self.sync_group_tier(g)?;
        }
        Ok(())
    }

    fn group_uuid_peek(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT uuid FROM group_uuids WHERE key=?1", [key], |r| r.get(0)).ok()
    }

    fn set_group_uuid(&self, key: &str, uuid: &str) -> Result<(), String> {
        self.db.execute("INSERT OR IGNORE INTO group_uuids(key, uuid) VALUES(?1, ?2)", params![key, uuid]).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Случайный идентификатор группового забега (UUID v4) для обмена результатами: `key` — `group_id` группы
    /// своих окон (один на все окна) или id забега (один участник чужой группы). Заводится при объединении
    /// забегов в группу ([`Store::regroup`]) или при первом обращении и хранится — пакет при пересборке не меняется.
    pub fn group_uuid(&self, key: &str) -> Option<String> {
        if let Some(u) = self.group_uuid_peek(key) {
            return Some(u);
        }
        self.set_group_uuid(key, &uuid::Uuid::new_v4().to_string()).ok()?;
        self.group_uuid_peek(key)
    }

    pub fn group_pref(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT mode FROM group_prefs WHERE chars=?1", [key], |r| r.get(0)).ok()
    }

    /// Лут группы своих окон: `split` — общий, делить поровну; `own` — у каждого свой; `None` — сбросить.
    /// `remember` — запомнить для этой связки персонажей.
    pub fn set_group_split(&self, gid: &str, mode: Option<&str>, remember: bool) -> Result<bool, String> {
        let members = self.group_members(gid);
        if members.is_empty() {
            return Ok(false);
        }
        for mut r in members.iter().cloned() {
            r.group_split = mode.map(str::to_string);
            self.update_run(&r)?;
        }
        if remember {
            let key = chars_key(&members.iter().map(|r| r.char_id).collect::<Vec<_>>());
            match mode {
                Some(m) => self.db.execute("INSERT OR REPLACE INTO group_prefs(chars,mode) VALUES(?1,?2)", params![key, m]),
                None => self.db.execute("DELETE FROM group_prefs WHERE chars=?1", [key]),
            }
            .map_err(|e| e.to_string())?;
        }
        Ok(true)
    }

    /// «Сколько человек делили лут» (вместе с пользователем) — забегу и всей его группе; `None` — сбросить.
    /// В абисс входит не больше [`MAX_PARTY`] кораблей — значение приводится к 1..=3.
    pub fn set_run_share(&self, run_id: &str, size: Option<u32>) -> Result<bool, String> {
        let Some(run) = self.run_by_id(run_id) else { return Ok(false) };
        let list = match &run.group_id {
            Some(g) => self.group_members(g),
            None => vec![run],
        };
        for mut r in list {
            let p = r.party.get_or_insert_with(Party::default);
            p.size = size.map(clamp_party);
            self.update_run(&r)?;
        }
        Ok(true)
    }

    /// ESI: персонаж был во флоте во время забега (уже записанного).
    pub fn set_run_fleet(&self, run_id: &str, role: Option<String>, size: Option<u32>) -> Result<bool, String> {
        let Some(mut r) = self.run_by_id(run_id) else { return Ok(false) };
        let p = r.party.get_or_insert_with(Party::default);
        p.add_source("esi_fleet");
        p.fleet_role = role;
        p.fleet_size = size;
        self.update_run(&r)?;
        Ok(true)
    }

    /// Сохранённый лут забега (без «ждём синхронизацию»).
    pub(crate) fn stored_loot(&self, run_id: &str) -> Option<RunLoot> {
        let (src, j): (String, String) =
            self.db.query_row("SELECT source, json FROM run_loot WHERE run_id=?1", [run_id], |x| Ok((x.get(0)?, x.get(1)?))).ok()?;
        let mut l: RunLoot = serde_json::from_str(&j).ok()?;
        if src == "clipboard" {
            l.attribution = "clipboard".into();
        }
        Some(l)
    }

    /// Группа и доля при выдаче: `r.group`, `loot.share`, `loot.isk_mine`, `loot.share_label`.
    pub(crate) fn attach_share(&self, r: &mut RunSummary) {
        let members = match &r.group_id {
            Some(g) => self.group_members(g),
            None => vec![],
        };
        let k = members.len().max(1) as u32;
        let mut group_net: Option<f64> = None;
        if members.len() >= 2 {
            let loot: HashMap<String, Option<RunLoot>> = members
                .iter()
                .map(|m| (m.id.clone(), if m.id == r.id { r.loot.clone() } else { self.stored_loot(&m.id) }))
                .collect();
            let g = group_of(&members, &loot);
            group_net = g.isk_net;
            r.group = Some(g);
        }
        let party_n = r.party.as_ref().and_then(|p| p.size).map(clamp_party).filter(|&n| n > k);
        let Some(l) = r.loot.as_mut() else { return };
        if l.attribution == "pending" {
            return;
        }
        let split = k > 1 && r.group_split.as_deref() == Some("split");
        let base = if split { group_net.unwrap_or(l.isk_net) / k as f64 } else { l.isk_net };
        let share = party_n.map(|n| k as f64 / n as f64).unwrap_or(1.0);
        if !split && party_n.is_none() {
            return;
        }
        l.isk_mine = Some(base * share);
        l.share = (share < 1.0).then_some(share);
        l.share_label = Some(match (party_n, split) {
            (Some(n), _) if k == 1 => frac_label(1, n),
            (Some(n), true) => format!("{} группы ({} на окно)", frac_label(k, n), frac_label(1, n)),
            (Some(n), false) => frac_label(k, n),
            (None, _) => format!("1/{k} общего лута группы"),
        });
    }

    /// Поправки итога из-за долей: (локальный день, char_id, итог с долей − свой итог) по забегам, где они есть.
    pub(crate) fn share_adjustments(&self, char_id: Option<u64>) -> Vec<(String, u64, f64)> {
        let runs: Vec<RunSummary> = self
            .all_runs(None)
            .into_iter()
            .filter(|r| r.group_id.is_some() || r.party.as_ref().is_some_and(|p| p.size.is_some_and(|n| n > 1)))
            .filter(|r| char_id.is_none_or(|c| c == r.char_id))
            .collect();
        let mut out = vec![];
        for mut r in runs {
            r.loot = self.stored_loot(&r.id);
            self.attach_share(&mut r);
            let Some(l) = &r.loot else { continue };
            if let Some(m) = l.isk_mine {
                let d = m - l.isk_net;
                if d.abs() >= 0.5 {
                    out.push((local_day(&r.started_at), r.char_id, d));
                }
            }
        }
        out
    }

    /// Лут по копиям трюма, ещё не подтверждённый ESI, и расходники забегов по копиям (ESI их не видит).
    /// Забеги до точки отсчёта ESI персонажа не берём, только если включена оценка по истории — тогда этот
    /// период покрывает она.
    pub(crate) fn clipboard_pending(&self, char_id: Option<u64>) -> Vec<ClipPending> {
        let Ok(mut st) = self.db.prepare("SELECT char_id, json FROM run_loot WHERE source='clipboard'") else { return vec![] };
        let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()).unwrap_or_default();
        let mut base: HashMap<u64, Option<String>> = HashMap::new();
        let estimate = self.opts().include_estimate;
        let mut out = vec![];
        for (c, j) in rows {
            let c = c as u64;
            if char_id.is_some_and(|x| x != c) {
                continue;
            }
            let Ok(l) = serde_json::from_str::<RunLoot>(&j) else { continue };
            if l.unconfirmed.is_empty() && l.unconfirmed_burned.is_empty() && l.supplies.is_empty() {
                continue;
            }
            let Some(at) = l.copy_after.clone() else { continue };
            if estimate {
                let b = base.entry(c).or_insert_with(|| self.history_info(c).map(|h| h.baseline_at)).clone();
                if b.is_some_and(|b| at < b) {
                    continue;
                }
            }
            out.push(ClipPending { at, items: l.unconfirmed, burned: l.unconfirmed_burned, supplies: l.supplies });
        }
        out
    }

    /// Вопросы после забега: забеги, закончившиеся не раньше `since` (UTC ISO); `live` — идущие забеги
    /// (вход, система) — группа ещё не вышла целиком, пока кто-то из неё в абиссе.
    pub fn asks(&self, since: &str, live: &[(String, Option<String>)]) -> Vec<Ask> {
        let recent: Vec<RunSummary> = self
            .runs_between(&shift(since, -3600), "9999")
            .into_iter()
            .filter(|r| crate::cargo::run_end(r).as_str() >= since)
            .collect();
        let mut seen: Vec<String> = vec![];
        let mut out = vec![];
        for r in recent.iter().rev() {
            let key = r.group_id.clone().unwrap_or_else(|| r.id.clone());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            let members = match &r.group_id {
                Some(g) => self.group_members(g),
                None => vec![r.clone()],
            };
            if members.is_empty() {
                continue;
            }
            // кто-то из группы ещё в абиссе (его забег не записан) — ждём
            let start = members[0].started_at.clone();
            let still = live.iter().any(|(s, sys)| {
                let close = match (parse_iso(&start), parse_iso(s)) {
                    (Some(a), Some(b)) => (b - a).num_seconds().abs() <= GROUP_START_S,
                    _ => false,
                };
                close && same_entry(members[0].entry_system.as_deref(), sys.as_deref())
            });
            if still {
                continue;
            }
            let ended = members.iter().map(crate::cargo::run_end).max().unwrap_or_default();
            let chars: Vec<String> = members.iter().map(|m| m.char_name.clone()).collect();
            let ids: Vec<String> = members.iter().map(|m| m.id.clone()).collect();
            let n = members.len() as u32;
            if n >= 2 && members.iter().all(|m| m.group_split.is_none()) {
                out.push(Ask { kind: "group_split".into(), key: key.clone(), run_ids: ids.clone(), chars: chars.clone(), others: vec![], n, ended_at: ended.clone() });
            }
            let mut party = Party::default();
            for m in &members {
                if let Some(p) = &m.party {
                    party.merge(p);
                }
            }
            let own: Vec<String> = chars.clone();
            party.others.retain(|x| !own.contains(x));
            if party.size.is_none() && party.likely_group(n) {
                out.push(Ask { kind: "party_size".into(), key: ids[0].clone(), run_ids: ids, chars, others: party.others.clone(), n, ended_at: ended });
            }
        }
        out
    }

    /// Группы своих окон — один забег (для статистики): вход — первый, конец — последний выход,
    /// комнаты — участника с наибольшим числом комнат, имя — «A + B».
    pub(crate) fn collapse_groups(runs: Vec<RunSummary>) -> Vec<RunSummary> {
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, r) in runs.iter().enumerate() {
            if let Some(g) = &r.group_id {
                groups.entry(g.clone()).or_default().push(i);
            }
        }
        let mut drop: Vec<bool> = vec![false; runs.len()];
        let mut merged: HashMap<usize, RunSummary> = HashMap::new();
        for idx in groups.values().filter(|v| v.len() >= 2) {
            let lead = *idx
                .iter()
                .max_by_key(|&&i| (runs[i].rooms.len(), runs[i].status == "completed", runs[i].duration_s))
                .unwrap();
            let mut r = runs[lead].clone();
            let start = idx.iter().map(|&i| runs[i].started_at.clone()).min().unwrap();
            let end = idx.iter().map(|&i| crate::cargo::run_end(&runs[i])).max().unwrap();
            if let (Some(a), Some(b)) = (parse_iso(&start), parse_iso(&end)) {
                r.duration_s = (b - a).num_seconds().max(r.duration_s);
            }
            r.started_at = start;
            r.ended_at = Some(end);
            r.char_name = idx.iter().map(|&i| runs[i].char_name.clone()).collect::<Vec<_>>().join(" + ");
            r.dmg_in = idx.iter().map(|&i| runs[i].dmg_in).sum();
            r.dmg_out = idx.iter().map(|&i| runs[i].dmg_out).sum();
            for &i in idx {
                drop[i] = true;
            }
            merged.insert(idx[0], r);
        }
        let mut out = vec![];
        for (i, r) in runs.into_iter().enumerate() {
            if let Some(m) = merged.remove(&i) {
                out.push(m);
            } else if !drop[i] {
                out.push(r);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cargo::{parse_inventory, CargoCopy};
    use crate::profit::TypeRow;

    fn run(id: &str, char_id: u64, name: &str, start: &str, end: &str, sys: Option<&str>) -> RunSummary {
        let mut r: RunSummary = serde_json::from_value(serde_json::json!({
            "id": id, "char_id": char_id, "char_name": name, "started_at": start, "ended_at": end,
            "duration_s": crate::cargo::secs_pub(start, end), "status": "completed", "weather": null, "weather_level": null,
            "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap();
        r.entry_system = sys.map(str::to_string);
        r
    }

    #[test]
    fn two_chars_together_are_group_apart_are_not() {
        let s = Store::memory().unwrap();
        let a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", Some("Otanuomi"));
        let b = run("b", 2, "Alt Pilot", "2026-12-06T10:00:40", "2026-12-06T10:15:20", Some("Otanuomi"));
        // разный старт (> 90 с) — не группа
        let c = run("c", 2, "Alt Pilot", "2026-12-06T11:00:00", "2026-12-06T11:14:00", Some("Otanuomi"));
        let d = run("d", 1, "Main Pilot", "2026-12-06T11:03:00", "2026-12-06T11:18:00", Some("Otanuomi"));
        // одновременно, но из разных систем — не группа
        let e = run("e", 1, "Main Pilot", "2026-12-06T12:00:00", "2026-12-06T12:15:00", Some("Otanuomi"));
        let f = run("f", 2, "Alt Pilot", "2026-12-06T12:00:30", "2026-12-06T12:15:00", Some("Jita"));
        for r in [&a, &b, &c, &d, &e, &f] {
            s.upsert_run(r, false).unwrap();
            s.regroup(r).unwrap();
        }
        let g = |id: &str| s.run_by_id(id).unwrap().group_id;
        assert_eq!((g("a"), g("b")), (Some("a".to_string()), Some("a".to_string())));
        assert_eq!((g("c"), g("d"), g("e"), g("f")), (None, None, None, None));
        // повторный разбор логов (upsert без group_id) группу не теряет
        s.upsert_run(&b, false).unwrap();
        assert_eq!(g("b").as_deref(), Some("a"));
        // вопрос после выхода обоих — один на группу; пока кто-то в абиссе — не спрашиваем
        let asks = s.asks("2026-12-06T10:10:00", &[]);
        assert_eq!(asks.iter().filter(|x| x.kind == "group_split").count(), 1);
        assert_eq!(asks[0].chars, vec!["Main Pilot".to_string(), "Alt Pilot".to_string()]);
        assert!(s.asks("2026-12-06T10:10:00", &[("2026-12-06T10:00:50".into(), Some("Otanuomi".into()))]).is_empty());
        // выбор запоминается для связки — следующая группа тех же персонажей получает его сама
        s.set_group_split("a", Some("split"), true).unwrap();
        assert!(s.asks("2026-12-06T10:10:00", &[]).is_empty());
        let x = run("x", 2, "Alt Pilot", "2026-12-06T13:00:00", "2026-12-06T13:12:00", None);
        let y = run("y", 1, "Main Pilot", "2026-12-06T13:00:05", "2026-12-06T13:13:00", Some("Otanuomi"));
        for r in [&x, &y] {
            s.upsert_run(r, false).unwrap();
            s.regroup(r).unwrap();
        }
        assert_eq!(s.run_by_id("y").unwrap().group_split.as_deref(), Some("split"));
        // статистика: группа — один забег, время — от первого входа до последнего выхода
        let st = s.stats(None, None);
        assert_eq!(st.total_runs, 6, "a+b и x+y — по одному забегу");
        let day = s.day_stats(&local_day("2026-12-06T10:00:00"));
        assert_eq!(day.runs, 6);
        let all = Store::collapse_groups(s.all_runs(None));
        let ab = all.iter().find(|r| r.group_id.as_deref() == Some("a")).unwrap();
        assert_eq!((ab.duration_s, ab.char_name.as_str()), (920, "Main Pilot + Alt Pilot"));
    }

    fn types() -> HashMap<String, TypeRow> {
        let t = |id, name: &str, group: &str, cat| TypeRow { type_id: id, name: name.into(), group_id: 1, group_name: group.into(), category_id: cat };
        HashMap::from([
            ("Triglavian Survey Database".into(), t(48121, "Triglavian Survey Database", "Triglavian Data", 17)),
            ("Chaotic Electrical Filament".into(), t(56133, "Chaotic Electrical Filament", "Abyssal Filaments", 17)),
        ])
    }

    #[test]
    fn group_loot_split_and_party_share() {
        let s = Store::memory().unwrap();
        let ty = types();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 20_000_000.0)]);
        let build = |at: &str, t: &str| CargoCopy::build(at, &parse_inventory(t).unwrap(), &ty);
        // два своих окна; филамент сжёг основной, лут у обоих
        let a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", Some("Otanuomi"));
        let b = run("b", 2, "Alt Pilot", "2026-12-06T10:00:20", "2026-12-06T10:15:10", Some("Otanuomi"));
        for r in [&a, &b] {
            s.upsert_run(r, false).unwrap();
            s.regroup(r).unwrap();
        }
        s.process_cargo_copy(1, "Main Pilot", build("2026-12-06T09:58:00", "Chaotic Electrical Filament\t2"), false, &price).unwrap();
        s.process_cargo_copy(1, "Main Pilot", build("2026-12-06T10:16:00", "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t300"), false, &price).unwrap();
        s.process_cargo_copy(2, "Alt Pilot", build("2026-12-06T09:59:00", "Triglavian Survey Database\t10"), false, &price).unwrap();
        s.process_cargo_copy(2, "Alt Pilot", build("2026-12-06T10:16:30", "Triglavian Survey Database\t210"), false, &price).unwrap();
        // основной: 30 млн − 20 млн = 10 млн; Alt: +20 млн; группа: 30 млн
        let mut v = s.all_runs(None);
        s.attach_loot(&mut v);
        let ra = v.iter().find(|r| r.id == "a").unwrap();
        assert_eq!(ra.group.as_ref().unwrap().isk_net, Some(30_000_000.0));
        assert_eq!(ra.loot.as_ref().unwrap().isk_mine, None, "не выбрано — у каждого свой");
        let day = local_day("2026-12-06T10:00:00");
        let total = s.day_stats(&day).isk_net.unwrap();
        assert!((total - 30_000_000.0).abs() < 1.0, "день сразу по копиям: {total}");
        // делить поровну: каждому по 15 млн; итог всех — тот же, по персонажу — половина группы
        s.set_group_split("a", Some("split"), false).unwrap();
        let mut v = s.all_runs(None);
        s.attach_loot(&mut v);
        assert_eq!(v.iter().find(|r| r.id == "b").unwrap().loot.as_ref().unwrap().isk_mine, Some(15_000_000.0));
        assert!((s.day_stats(&day).isk_net.unwrap() - 30_000_000.0).abs() < 1.0);
        let alt = s.profit_report(Some(2), crate::ProfitQuery::earned(None));
        assert!((alt.isk_net - 15_000_000.0).abs() < 1.0, "Alt — половина группы: {}", alt.isk_net);
        // в группе был ещё один игрок: делили на троих — наша доля 2/3
        s.set_run_share("a", Some(3)).unwrap();
        let mut v = s.all_runs(None);
        s.attach_loot(&mut v);
        let la = v.iter().find(|r| r.id == "a").unwrap().loot.clone().unwrap();
        assert!((la.isk_mine.unwrap() - 10_000_000.0).abs() < 1.0);
        assert!((s.day_stats(&day).isk_net.unwrap() - 20_000_000.0).abs() < 1.0);
    }

    #[test]
    fn party_size_is_capped_at_three() {
        let s = Store::memory().unwrap();
        let a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", Some("Otanuomi"));
        s.upsert_run(&a, false).unwrap();
        for (ask, want) in [(0, 1), (1, 1), (2, 2), (3, 3), (4, 3), (5, 3), (50, 3)] {
            s.set_run_share("a", Some(ask)).unwrap();
            assert_eq!(s.run_by_id("a").unwrap().party.unwrap().size, Some(want), "делили на {ask}");
        }
        s.set_run_share("a", None).unwrap();
        assert_eq!(s.run_by_id("a").unwrap().party.unwrap().size, None);
        // старые данные (0.5.x позволял 4 и 5) при чтении приводятся к 3
        let old: Party = serde_json::from_str(r#"{"others":["Other Pilot"],"sources":["rep"],"size":5}"#).unwrap();
        assert_eq!(old.size, Some(3));
        let none: Party = serde_json::from_str(r#"{"others":[],"sources":[]}"#).unwrap();
        assert_eq!(none.size, None);
        // и доля считается от 3, даже если значение попало в память мимо разбора
        let mut r = a.clone();
        r.party = Some(Party { size: Some(5), ..Default::default() });
        r.loot = Some(RunLoot { isk_net: 30_000_000.0, attribution: "exact".into(), ..Default::default() });
        s.attach_share(&mut r);
        let l = r.loot.unwrap();
        assert_eq!((l.isk_mine, l.share_label.as_deref()), (Some(10_000_000.0), Some("1/3")));
    }

    #[test]
    fn solo_run_with_other_player_share_third() {
        let s = Store::memory().unwrap();
        let ty = types();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 20_000_000.0)]);
        let build = |at: &str, t: &str| CargoCopy::build(at, &parse_inventory(t).unwrap(), &ty);
        let mut a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", Some("Otanuomi"));
        a.party = Some(Party { others: vec!["Other Pilot".into()], sources: vec!["rep".into()], ..Default::default() });
        s.upsert_run(&a, false).unwrap();
        s.regroup(&a).unwrap();
        s.process_cargo_copy(1, "Main Pilot", build("2026-12-06T09:58:00", "Chaotic Electrical Filament\t2"), false, &price).unwrap();
        s.process_cargo_copy(1, "Main Pilot", build("2026-12-06T10:16:00", "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t500"), false, &price).unwrap();
        // вопрос «сколько делили» — есть признаки (ремонт от игрока)
        let asks = s.asks("2026-12-06T10:10:00", &[]);
        assert_eq!(asks.len(), 1);
        assert_eq!((asks[0].kind.as_str(), asks[0].others.clone()), ("party_size", vec!["Other Pilot".to_string()]));
        s.set_run_share("a", Some(3)).unwrap();
        assert!(s.asks("2026-12-06T10:10:00", &[]).is_empty(), "ответили — больше не спрашиваем");
        // 50 млн − 20 млн = 30 млн; доля 1/3 = 10 млн — в забеге, дне и статистике
        let mut v = s.all_runs(None);
        s.attach_loot(&mut v);
        let l = v[0].loot.clone().unwrap();
        assert_eq!((l.isk_net, l.isk_mine, l.share_label.as_deref()), (30_000_000.0, Some(10_000_000.0), Some("1/3")));
        let day = local_day("2026-12-06T10:00:00");
        let d = s.day_stats(&day);
        assert!((d.isk_net.unwrap() - 10_000_000.0).abs() < 1.0, "день: {:?}", d.isk_net);
        assert!((d.detail.as_ref().unwrap().share_adjust + 20_000_000.0).abs() < 1.0);
        let st = s.stats(None, None);
        assert!((st.by_day[0].isk.unwrap() - 10_000_000.0).abs() < 1.0);
        let ph = st.by_tier[0].isk_per_hour.unwrap();
        assert!((ph - 10_000_000.0 * 3600.0 / 900.0).abs() < 1.0, "ISK/ч с долей: {ph}");
    }

    /// Сквозной сценарий жалобы: копии трюма до/после → итог дня сразу +X; потом синхронизация ESI с тем же
    /// лутом (и ещё 50 шт., которых в копии не было) → день = +X + только новое, без двойного счёта.
    #[test]
    fn clipboard_counts_now_and_esi_does_not_double() {
        use crate::price::Price;
        use crate::profit::{AssetSnapshot, EventKind, Pending};
        let s = Store::memory().unwrap();
        let ty = types();
        for t in ty.values() {
            s.save_type(t).unwrap();
        }
        // ESI подключён: точка отсчёта 09:00
        s.save_history_info(1, &HistoryInfo { baseline_at: "2026-12-06T09:00:00".into(), ..Default::default() }).unwrap();
        s.save_snapshot(1, &AssetSnapshot { taken_at: "2026-12-06T09:00:00".into(), ..Default::default() }).unwrap();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 20_000_000.0)]);
        let build = |at: &str, t: &str| CargoCopy::build(at, &parse_inventory(t).unwrap(), &ty);
        let a = run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", None);
        s.upsert_run(&a, false).unwrap();
        let day = local_day("2026-12-06T10:00:00");
        s.process_cargo_copy(1, "Main Pilot", build("2026-12-06T09:58:00", "Chaotic Electrical Filament\t2"), false, &price).unwrap();
        let o = s
            .process_cargo_copy(1, "Main Pilot", build("2026-12-06T10:16:00", "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t300"), false, &price)
            .unwrap();
        assert_eq!((o.kind.as_str(), o.isk_net), ("run", 10_000_000.0));
        // 1) сразу после копии: день, ISK/ч, статистика — без ESI
        let d = s.day_stats(&day);
        assert_eq!(d.isk_net, Some(10_000_000.0), "лут по копии сразу в «Сегодня»");
        assert_eq!(d.isk_per_hour, Some(10_000_000.0 * 3600.0 / 900.0));
        let det = d.detail.unwrap();
        assert_eq!((det.loot, det.burned, det.clipboard, det.clipboard_runs), (30_000_000.0, 20_000_000.0, 10_000_000.0, 1));
        assert_eq!(det.items.iter().find(|i| i.kind == "loot").unwrap().source, "clipboard");
        assert_eq!(s.stats(None, None).by_day[0].isk, Some(10_000_000.0));
        assert_eq!(s.stats(None, None).by_tier[0].isk_per_hour, Some(40_000_000.0));
        // 2) синхронизация ESI: снимок 10:20 — те же 300 шт. + ещё 50 (их в копии не было), сожжён 1 филамент
        let ev = |kind, t, q, unit: f64| (Pending { kind, type_id: t, qty: q, price: None, at: "2026-12-06T10:20:00".into() }, Some(Price { unit, source: "jita_buy" }));
        s.insert_loot_events(1, &[ev(EventKind::Drop, 48121, 350, 100_000.0), ev(EventKind::Burn, 56133, 1, 20_000_000.0)]).unwrap();
        s.save_asset_window(1, "2026-12-06T09:00:00", "2026-12-06T10:20:00").unwrap();
        s.save_snapshot(1, &AssetSnapshot { taken_at: "2026-12-06T10:20:00".into(), ..Default::default() }).unwrap();
        s.recompute_run_loot(1).unwrap();
        let d = s.day_stats(&day);
        assert_eq!(d.isk_net, Some(15_000_000.0), "+X по копии остаётся, плюс только 50 шт., которых в копии не было");
        let det = d.detail.unwrap();
        assert_eq!((det.clipboard, det.clipboard_runs), (0.0, 0));
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.clone().unwrap();
        assert_eq!((l.attribution.as_str(), l.isk_net), ("clipboard", 10_000_000.0), "лут забега — по копии");
        assert!(l.unconfirmed.is_empty() && l.unconfirmed_burned.is_empty());
        assert_eq!(s.stats(None, None).by_day[0].isk, Some(15_000_000.0));
    }

    /// ESI отдал снимок, где филамент уже сожжён, а лута ещё нет (кэш): лут по копии держится в дне до
    /// следующего снимка и там подтверждается — без провала и без двойного счёта.
    #[test]
    fn clipboard_loot_waits_for_late_esi_snapshot() {
        use crate::price::Price;
        use crate::profit::{AssetSnapshot, EventKind, Pending};
        let s = Store::memory().unwrap();
        let ty = types();
        for t in ty.values() {
            s.save_type(t).unwrap();
        }
        s.save_history_info(1, &HistoryInfo { baseline_at: "2026-12-06T09:00:00".into(), ..Default::default() }).unwrap();
        s.save_snapshot(1, &AssetSnapshot { taken_at: "2026-12-06T09:00:00".into(), ..Default::default() }).unwrap();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 20_000_000.0)]);
        let build = |at: &str, t: &str| CargoCopy::build(at, &parse_inventory(t).unwrap(), &ty);
        s.upsert_run(&run("a", 1, "Main Pilot", "2026-12-06T10:00:00", "2026-12-06T10:15:00", None), false).unwrap();
        s.process_cargo_copy(1, "x", build("2026-12-06T09:58:00", "Chaotic Electrical Filament\t2"), false, &price).unwrap();
        s.process_cargo_copy(1, "x", build("2026-12-06T10:16:00", "Chaotic Electrical Filament\t1\nTriglavian Survey Database\t300"), false, &price).unwrap();
        let day = local_day("2026-12-06T10:00:00");
        let sync = |at: &str, from: &str, evs: Vec<(EventKind, i32, i64, f64)>| {
            let list: Vec<(Pending, Option<Price>)> = evs
                .into_iter()
                .map(|(k, t, q, u)| (Pending { kind: k, type_id: t, qty: q, price: None, at: at.into() }, Some(Price { unit: u, source: "jita_buy" })))
                .collect();
            s.insert_loot_events(1, &list).unwrap();
            s.save_asset_window(1, from, at).unwrap();
            s.save_snapshot(1, &AssetSnapshot { taken_at: at.into(), ..Default::default() }).unwrap();
            s.recompute_run_loot(1).unwrap();
        };
        sync("2026-12-06T10:20:00", "2026-12-06T09:00:00", vec![(EventKind::Burn, 56133, 1, 20_000_000.0)]);
        assert_eq!(s.day_stats(&day).isk_net, Some(10_000_000.0));
        sync("2026-12-06T11:20:00", "2026-12-06T10:20:00", vec![(EventKind::Drop, 48121, 300, 100_000.0)]);
        let d = s.day_stats(&day);
        assert_eq!(d.isk_net, Some(10_000_000.0));
        assert_eq!(d.detail.unwrap().clipboard, 0.0);
    }
}
