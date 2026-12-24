//! Тир забегов в хранилище: ручная правка, распределение сожжённых филаментов (ESI) по забегам,
//! миграция старых баз (тир по Овермайнду).

use crate::model::RunSummary;
use crate::store::Store;
use crate::tiers::{self, SOURCE_CARGO, SOURCE_ESI, SOURCE_MANUAL, SOURCE_OVERMIND};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

/// Версия схемы данных забегов (PRAGMA user_version).
const SCHEMA_TIERS: i64 = 1;

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS filament_windows (
           char_id INTEGER NOT NULL, from_at TEXT NOT NULL, to_at TEXT NOT NULL, json TEXT NOT NULL,
           PRIMARY KEY(char_id, to_at));",
    )
    .map_err(e)
}

/// Вид сожжённого филамента за окно между снимками ассетов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BurnKind {
    /// `None` — спец-филамент (Proving и т.п.).
    pub tier: Option<u8>,
    pub weather: Option<String>,
    /// «Chaotic Electrical» / «Calm Exotic Proving».
    pub label: String,
    pub qty: i64,
}

impl BurnKind {
    /// Из названия предмета ESI. `None` — не филамент.
    pub fn from_name(name: &str, qty: i64) -> Option<Self> {
        let f = tiers::parse_filament(name)?;
        let label = match f.tier {
            Some(t) => tiers::filament_label(t, f.weather.as_deref()),
            None => name.trim_end_matches(" Filament").to_string(),
        };
        Some(Self { tier: f.tier, weather: f.weather, label, qty })
    }
}

/// Что известно о забеге без ESI.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunFeat {
    /// Заявленный филамент забега: ручной выбор или убыль в трюме (`cargo`). Есть такой вид в окне — забег
    /// забирает его (ESI подтвердил); нет — выбор расходится с ESI, и забег распределяется как все.
    pub manual: Option<(u8, Option<String>)>,
    pub overmind: Option<u8>,
    /// Тип погоды из логов (виден только тем, кто бьёт объект погоды, — вортонами).
    pub weather: Option<String>,
}

impl RunFeat {
    pub fn of(r: &RunSummary) -> Self {
        let declared = matches!(r.tier_source.as_deref(), Some(SOURCE_MANUAL | SOURCE_CARGO)) || (r.tier_source.as_deref() == Some(SOURCE_OVERMIND) && r.filament.is_some());
        let manual = declared.then_some(()).and(r.tier).map(|t| (t, r.weather.clone()));
        Self { manual, overmind: tiers::overmind_tier_of_run(r), weather: r.log_weather.clone() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Assign {
    /// Не трогать (ручной тир) / нечего сказать.
    Keep,
    /// Однозначно: индекс вида в пуле.
    Fixed(usize),
    /// Несколько вариантов — подписи видов.
    Candidates(Vec<String>),
}

fn compatible(k: &BurnKind, f: &RunFeat) -> bool {
    let tier_ok = match k.tier {
        Some(t) => f.overmind.is_none_or(|o| o == t),
        None => f.overmind.is_none(),
    };
    let weather_ok = match (&k.weather, &f.weather) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    };
    tier_ok && weather_ok
}

/// Распределить сожжённые филаменты по забегам методом исключения: забеги с заявленным филаментом (ручной
/// выбор / трюм) забирают свой вид, если он есть в окне (`Fixed` — ESI подтвердил); затем забег с единственным
/// подходящим видом (по Овермайнду, погоде из логов, остатку) получает его — в том числе забег, чей ручной
/// выбор с окном разошёлся (ESI главнее), — и так пока что-то меняется. Остальным — список вариантов.
pub fn assign(pool: &[BurnKind], runs: &[RunFeat]) -> Vec<Assign> {
    let mut left: Vec<i64> = pool.iter().map(|k| k.qty).collect();
    let mut out: Vec<Option<Assign>> = vec![None; runs.len()];
    for (i, f) in runs.iter().enumerate() {
        if let Some((t, w)) = &f.manual {
            let hit = pool.iter().enumerate().position(|(j, k)| {
                left[j] > 0 && k.tier == Some(*t) && (k.weather.is_none() || w.is_none() || k.weather == *w)
            });
            if let Some(j) = hit {
                left[j] -= 1;
                out[i] = Some(Assign::Fixed(j));
            }
        }
    }
    // заявленный вид в окне не нашёлся: дальше забег распределяется без него (иначе он сам с собой несовместим)
    let runs: Vec<RunFeat> = runs.iter().enumerate().map(|(i, f)| if out[i].is_none() { RunFeat { manual: None, ..f.clone() } } else { f.clone() }).collect();
    let runs = &runs[..];
    loop {
        let mut progress = false;
        for (i, f) in runs.iter().enumerate() {
            if out[i].is_some() {
                continue;
            }
            let c: Vec<usize> = (0..pool.len()).filter(|&j| left[j] > 0 && compatible(&pool[j], f)).collect();
            match c.as_slice() {
                [] => out[i] = Some(Assign::Keep),
                [j] => {
                    left[*j] -= 1;
                    out[i] = Some(if pool[*j].tier.is_some() { Assign::Fixed(*j) } else { Assign::Keep });
                }
                _ => continue,
            }
            progress = true;
        }
        if !progress {
            break;
        }
    }
    out.into_iter()
        .enumerate()
        .map(|(i, a)| {
            a.unwrap_or_else(|| {
                let c = (0..pool.len()).filter(|&j| left[j] > 0 && compatible(&pool[j], &runs[i])).map(|j| pool[j].label.clone()).collect();
                Assign::Candidates(c)
            })
        })
        .collect()
}

/// Погода филамента забега (если филамент известен) — для переноса тира между забегами.
fn filament_weather(r: &RunSummary) -> Option<String> {
    r.filament.is_some().then(|| r.weather.clone()).flatten()
}

/// Вернуть забегу автоматический тир (по Овермайнду).
fn reset_auto(r: &mut RunSummary) {
    r.filament_candidates.clear();
    r.apply_tier(tiers::overmind_tier_of_run(r), Some(SOURCE_OVERMIND), None);
}

impl Store {
    /// Однократная миграция: тир по Овермайнду всем старым забегам (ручной и ESI не трогаем).
    pub(crate) fn migrate_tiers(&self) -> Result<(), String> {
        let v: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e)?;
        if v >= SCHEMA_TIERS {
            return Ok(());
        }
        for mut r in self.all_runs(None) {
            if r.log_weather.is_none() && r.filament.is_none() {
                r.log_weather = r.weather.clone();
                r.log_weather_level = r.weather_level;
            }
            if matches!(r.tier_source.as_deref(), Some(SOURCE_MANUAL | SOURCE_ESI | SOURCE_CARGO)) {
                self.update_run(&r)?;
                continue;
            }
            reset_auto(&mut r);
            self.update_run(&r)?;
        }
        self.db.execute_batch(&format!("PRAGMA user_version={SCHEMA_TIERS}")).map_err(e)
    }

    /// Окно между снимками ассетов с сожжёнными филаментами: запомнить и распределить по забегам.
    pub fn save_filament_window(&self, char_id: u64, from: &str, to: &str, pool: &[BurnKind]) -> Result<(), String> {
        let j = serde_json::to_string(pool).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO filament_windows(char_id,from_at,to_at,json) VALUES(?1,?2,?3,?4)",
                params![char_id as i64, from, to, j],
            )
            .map_err(e)?;
        self.apply_window(char_id, from, to, pool)
    }

    /// Распределить филаменты окна по забегам персонажа, начавшимся в (from, to].
    fn apply_window(&self, char_id: u64, from: &str, to: &str, pool: &[BurnKind]) -> Result<(), String> {
        let mut runs: Vec<RunSummary> = self
            .all_runs(Some(char_id))
            .into_iter()
            .filter(|r| r.started_at.as_str() > from && r.started_at.as_str() <= to)
            .collect();
        let feats: Vec<RunFeat> = runs.iter().map(RunFeat::of).collect();
        let res = assign(pool, &feats);
        for (r, a) in runs.iter_mut().zip(res) {
            let before = serde_json::to_string(&*r).unwrap_or_default();
            let src = r.tier_source.clone();
            // по трюму достовернее ESI; ручной выбор держится, пока ESI не сказал однозначно другое
            let keep = src.as_deref() == Some(SOURCE_CARGO) || (src.as_deref() == Some(SOURCE_MANUAL) && !matches!(a, Assign::Fixed(_)));
            if keep {
                continue;
            }
            match a {
                Assign::Keep => {
                    // филамент сжёг не этот персонаж: тир группы от другого своего окна не сбрасываем
                    if (src.as_deref() == Some(SOURCE_ESI) && !self.group_confirms(r)) || !r.filament_candidates.is_empty() {
                        reset_auto(r);
                    }
                }
                Assign::Fixed(j) => {
                    let k = &pool[j];
                    r.filament_candidates.clear();
                    r.apply_tier(k.tier, Some(SOURCE_ESI), k.weather.as_deref());
                }
                Assign::Candidates(c) => {
                    if src.as_deref() == Some(SOURCE_ESI) && !self.group_confirms(r) {
                        reset_auto(r);
                    }
                    r.filament_candidates = c;
                }
            }
            if serde_json::to_string(&*r).unwrap_or_default() != before {
                self.update_run(r)?;
                self.propagate_group_tier(r)?;
            }
        }
        Ok(())
    }

    /// Тир по сожжённому филаменту из копий трюма (`label` — «Chaotic Electrical»): достовернее ручного выбора,
    /// ESI и Овермайнда. Спец-филамент (без тира) тир не задаёт.
    pub(crate) fn apply_cargo_tier(&self, run_id: &str, label: &str) -> Result<bool, String> {
        let Some(k) = BurnKind::from_name(&format!("{label} Filament"), 1) else { return Ok(false) };
        let (Some(t), Some(mut r)) = (k.tier, self.run_by_id(run_id)) else { return Ok(false) };
        r.filament_candidates.clear();
        r.apply_tier(Some(t), Some(SOURCE_CARGO), k.weather.as_deref());
        self.update_run(&r)?;
        self.propagate_group_tier(&r)?;
        Ok(true)
    }

    /// В группе своих окон у другого окна тот же тир по сожжённому филаменту (трюм / ESI).
    fn group_confirms(&self, r: &RunSummary) -> bool {
        let Some(g) = &r.group_id else { return false };
        self.group_members(g).iter().any(|m| m.id != r.id && m.char_id != r.char_id && tiers::by_filament(m.tier_source.as_deref()) && m.tier == r.tier)
    }

    /// Группа своих окон: филамент сжёг один из персонажей — его тир и погода (трюм / ESI) переходят на все окна
    /// группы, у которых источник слабее (ручной выбор, Овермайнд, неизвестно).
    pub(crate) fn propagate_group_tier(&self, r: &RunSummary) -> Result<(), String> {
        let (Some(g), true) = (&r.group_id, tiers::by_filament(r.tier_source.as_deref())) else { return Ok(()) };
        let w = filament_weather(r);
        for mut m in self.group_members(g) {
            if m.id == r.id || tiers::source_rank(m.tier_source.as_deref()) >= tiers::source_rank(r.tier_source.as_deref()) {
                continue;
            }
            m.filament_candidates.clear();
            m.apply_tier(r.tier, r.tier_source.as_deref(), w.as_deref());
            self.update_run(&m)?;
        }
        Ok(())
    }

    /// После объединения забегов в группу: тир по сожжённому филаменту самого достоверного окна — на всю группу.
    pub(crate) fn sync_group_tier(&self, gid: &str) -> Result<(), String> {
        let members = self.group_members(gid);
        let best = members.iter().filter(|m| tiers::by_filament(m.tier_source.as_deref())).max_by_key(|m| tiers::source_rank(m.tier_source.as_deref()));
        match best {
            Some(b) => self.propagate_group_tier(b),
            None => Ok(()),
        }
    }

    /// Окно группы с тиром по сожжённому филаменту (самое достоверное) — `None`, если такого нет.
    fn group_tier_source(&self, gid: &str) -> Option<RunSummary> {
        self.group_members(gid)
            .into_iter()
            .filter(|m| tiers::by_filament(m.tier_source.as_deref()))
            .max_by_key(|m| tiers::source_rank(m.tier_source.as_deref()))
    }

    /// Починка уже сохранённых групп (при запуске): тир по сожжённому филаменту одного окна — на все окна группы,
    /// в том числе поверх ручного тира, выставленного до 0.6.5. Изменённые забеги, уже стоящие в очереди обмена
    /// (отправленные в том числе), помечаются свежими — `share_refresh` пересоберёт пакет и отправит заново,
    /// сколько бы времени ни прошло. Возвращает id изменённых забегов.
    pub fn repair_group_tiers(&self, now: i64) -> Result<Vec<String>, String> {
        let gids: Vec<String> = {
            let mut v: Vec<String> = self.all_runs(None).into_iter().filter_map(|r| r.group_id).collect();
            v.sort();
            v.dedup();
            v
        };
        let key = |r: &RunSummary| (r.tier, r.tier_source.clone(), r.filament.clone(), r.weather.clone());
        let mut changed = vec![];
        for g in gids {
            let before: Vec<(String, _)> = self.group_members(&g).iter().map(|m| (m.id.clone(), key(m))).collect();
            if self.group_tier_source(&g).is_none() {
                continue;
            }
            self.sync_group_tier(&g)?;
            for (id, k) in before {
                if self.run_by_id(&id).is_some_and(|m| key(&m) != k) {
                    changed.push(id);
                }
            }
        }
        self.share_touch(&changed, now)?;
        Ok(changed)
    }

    /// Забеги изменились задним числом (починка тира): уже стоящие в очереди обмена (и отправленные) — свежие,
    /// `share_refresh` пересоберёт их пакеты и отправит заново, сколько бы времени ни прошло.
    pub fn share_touch(&self, ids: &[String], now: i64) -> Result<(), String> {
        for id in ids {
            self.db
                .execute("UPDATE share_queue SET updated_at=?2 WHERE run_uuid=?1 AND status IN ('queued','sent','error')", params![id, now])
                .map_err(e)?;
        }
        Ok(())
    }

    /// Пересчитать окно, в которое попадает начало забега (после записи или правки забега).
    pub(crate) fn reapply_window_for(&self, char_id: u64, started_at: &str) -> Result<(), String> {
        let row: Option<(String, String, String)> = self
            .db
            .query_row(
                "SELECT from_at, to_at, json FROM filament_windows WHERE char_id=?1 AND from_at < ?2 AND to_at >= ?2",
                params![char_id as i64, started_at],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(e)?;
        let Some((from, to, j)) = row else { return Ok(()) };
        let pool: Vec<BurnKind> = serde_json::from_str(&j).map_err(|x| x.to_string())?;
        self.apply_window(char_id, &from, &to, &pool)
    }

    /// Ручной тир прошлого забега. `tier = None` — вернуть автоматический (Овермайнд / ESI).
    /// Достоверный тир ручная правка не перекрывает (`Ok(false)`): по сожжённому филаменту (трюм / ESI) — не
    /// меняется вовсе; по Овермайнду из журнала — можно только уточнить погоду того же тира.
    ///
    /// Группа своих окон: тир по сожжённому филаменту у ЛЮБОГО окна — тир всей группы, ручная правка не
    /// принимается ни у одного окна (0.6.5; раньше проверялось только само окно — окно, до которого тир группы
    /// ещё не дошёл, принимало ручной тир). Если такое окно нашлось — тир группы тут же переносится и на него.
    pub fn set_run_tier(&self, run_id: &str, tier: Option<u8>, weather: Option<&str>) -> Result<bool, String> {
        let Some(mut r) = self.run_by_id(run_id) else { return Ok(false) };
        if tiers::by_filament(r.tier_source.as_deref()) {
            return Ok(false);
        }
        if let Some(g) = r.group_id.clone().filter(|g| self.group_tier_source(g).is_some()) {
            self.sync_group_tier(&g)?;
            return Ok(false);
        }
        // выбранный филамент убыл в трюме этого окна или другого окна группы (по паре копий) — это не ручной тир,
        // а тир по трюму: подтверждённый, с филаментом (0.6.5). Нужен, когда убыло несколько видов и программа
        // не могла выбрать сама.
        if let Some(t) = tier {
            let w = weather.and_then(tiers::norm_weather).or_else(|| r.weather.clone());
            let label = tiers::filament_label(t, w.as_deref());
            let members = match &r.group_id {
                Some(g) => self.group_members(g),
                None => vec![r.clone()],
            };
            if let Some(m) = members.iter().find(|m| self.run_filament_drops(m).contains(&label)) {
                return self.apply_cargo_tier(&m.id, &label);
            }
        }
        let overmind = (r.tier_source.as_deref() == Some(SOURCE_OVERMIND)).then_some(r.tier).flatten();
        match tier {
            Some(t) if overmind.is_some_and(|o| o != t) => return Ok(false),
            Some(t) => {
                r.filament_candidates.clear();
                let w = weather.and_then(tiers::norm_weather);
                let w = w.or_else(|| r.weather.clone());
                let src = if overmind.is_some() { SOURCE_OVERMIND } else { SOURCE_MANUAL };
                r.apply_tier(Some(t), Some(src), w.as_deref());
            }
            None => reset_auto(&mut r),
        }
        self.update_run(&r)?;
        self.reapply_window_for(r.char_id, &r.started_at)?;
        Ok(true)
    }

    pub fn run_by_id(&self, run_id: &str) -> Option<RunSummary> {
        let j: Option<String> = self.db.query_row("SELECT json FROM runs WHERE id=?1", [run_id], |r| r.get(0)).optional().ok()?;
        j.and_then(|j| serde_json::from_str(&j).ok())
    }

    /// Персонажи, у которых есть снимок ассетов.
    pub fn snapshot_chars(&self) -> Vec<u64> {
        let Ok(mut st) = self.db.prepare("SELECT char_id FROM esi_snapshots") else { return vec![] };
        st.query_map([], |r| r.get::<_, i64>(0)).map(|it| it.flatten().map(|x| x as u64).collect()).unwrap_or_default()
    }

    /// Филаменты с тиром в последнем снимке ассетов персонажа (если тип уже в справочнике).
    pub fn asset_filaments(&self, char_id: u64) -> Vec<(u8, String)> {
        let Some(snap) = self.load_snapshot(char_id) else { return vec![] };
        let mut v: Vec<(i64, u8, String)> = snap
            .counts
            .iter()
            .filter(|(_, n)| **n > 0)
            .filter_map(|(t, n)| {
                let row = self.type_row(*t)?;
                let f = tiers::parse_filament(&row.name)?;
                Some((*n, f.tier?, f.weather?))
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|x| (x.1, x.2)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(tier: Option<u8>, w: &str, qty: i64) -> BurnKind {
        let label = match tier {
            Some(t) => tiers::filament_label(t, Some(w)),
            None => format!("{w} Proving"),
        };
        BurnKind { tier, weather: Some(w.into()), label, qty }
    }
    fn f(overmind: Option<u8>, w: Option<&str>) -> RunFeat {
        RunFeat { manual: None, overmind, weather: w.map(str::to_string) }
    }

    #[test]
    fn single_kind_goes_to_all() {
        let pool = [k(Some(5), "Electrical", 3)];
        let r = assign(&pool, &[f(None, None), f(Some(5), Some("Electrical")), f(None, None)]);
        assert_eq!(r, vec![Assign::Fixed(0); 3]);
    }

    #[test]
    fn single_kind_conflicting_overmind_is_not_assigned() {
        let pool = [k(Some(5), "Electrical", 2)];
        let r = assign(&pool, &[f(Some(4), None), f(None, None)]);
        assert_eq!(r, vec![Assign::Keep, Assign::Fixed(0)]);
    }

    #[test]
    fn elimination_by_overmind_and_weather() {
        // T5 Electrical ×1, T4 Dark ×1: первый забег с Benthic (T5) → второму остаётся T4 Dark
        let pool = [k(Some(5), "Electrical", 1), k(Some(4), "Dark", 1)];
        let r = assign(&pool, &[f(Some(5), None), f(None, None)]);
        assert_eq!(r, vec![Assign::Fixed(0), Assign::Fixed(1)]);
        // погода из логов (вортоны): Dark → второй вид
        let r = assign(&pool, &[f(None, None), f(None, Some("Dark"))]);
        assert_eq!(r, vec![Assign::Fixed(0), Assign::Fixed(1)]);
    }

    #[test]
    fn manual_takes_its_own_then_rest_is_clear() {
        let pool = [k(Some(5), "Electrical", 1), k(Some(3), "Exotic", 1)];
        let mut m = f(None, None);
        m.manual = Some((3, Some("Exotic".into())));
        let r = assign(&pool, &[m, f(None, None)]);
        assert_eq!(r, vec![Assign::Fixed(1), Assign::Fixed(0)], "ручной выбор есть в окне — ESI его подтвердил");
    }

    /// Ручной выбор, которого в окне ESI нет: сожжён один вид — он и есть тир забега (ESI главнее ручного);
    /// видов несколько — ручной выбор остаётся (варианты), окно ничего не доказывает.
    #[test]
    fn manual_contradicting_esi_is_overridden_only_when_unambiguous() {
        let mut m = f(None, None);
        m.manual = Some((5, Some("Electrical".into())));
        assert_eq!(assign(&[k(Some(4), "Dark", 1)], &[m.clone()]), vec![Assign::Fixed(0)]);
        let two = [k(Some(4), "Dark", 1), k(Some(3), "Exotic", 1)];
        assert_eq!(assign(&two, &[m.clone()]), vec![Assign::Candidates(vec!["Raging Dark".into(), "Fierce Exotic".into()])]);
        // Овермайнд T5 в логе, а сожжён только T4 — не назначается
        m.overmind = Some(5);
        assert_eq!(assign(&[k(Some(4), "Dark", 1)], &[m]), vec![Assign::Keep]);
    }

    #[test]
    fn ambiguous_gives_candidates() {
        let pool = [k(Some(5), "Electrical", 1), k(Some(4), "Electrical", 1)];
        let r = assign(&pool, &[f(None, None), f(None, Some("Electrical"))]);
        let c = vec!["Chaotic Electrical".to_string(), "Raging Electrical".to_string()];
        assert_eq!(r, vec![Assign::Candidates(c.clone()), Assign::Candidates(c)]);
        // спец-филамент тоже вариант — забег без Овермайнда мог быть на нём
        let pool = [k(Some(5), "Electrical", 1), k(None, "Exotic", 1)];
        let r = assign(&pool, &[f(None, None), f(Some(5), None)]);
        assert_eq!(r, vec![Assign::Keep, Assign::Fixed(0)]);
    }

    #[test]
    fn burn_kind_from_name() {
        let b = BurnKind::from_name("Chaotic Electrical Filament", 2).unwrap();
        assert_eq!((b.tier, b.label.as_str(), b.qty), (Some(5), "Chaotic Electrical", 2));
        let p = BurnKind::from_name("Calm Exotic Proving Filament", 1).unwrap();
        assert_eq!((p.tier, p.label.as_str()), (None, "Calm Exotic Proving"));
    }
}
