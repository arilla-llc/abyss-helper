//! Точный лут забега по копиям трюма (Ctrl+C в инвентаре EVE → буфер обмена).
//!
//! Копия инвентаря EVE — строки, столбцы через табуляцию: «Название, Количество, Группа, [Категория],
//! [Размер], [Слот], Объём, Оценочная цена» (набор столбцов зависит от вида списка; в русском клиенте
//! названия русские). Разбор устойчивый: название — первый столбец, количество — первое целое число в
//! остальных столбцах («1 234», «1,234», «1.234»), пустое — 1.
//!
//! Пара копий «до входа» (последняя копия перед стартом забега, не старше [`BEFORE_MAX_S`], и между
//! ней и стартом не кончался другой забег) и «после выхода» (копия в течение [`AFTER_MAX_S`] после
//! конца). Копии «до» нет — сравнение с предыдущей копией, только если между ними ровно один забег;
//! иначе — откат на ESI.
//!
//! **Правило лута** ([`run_loot_of`]): в абиссе предметы в трюм иначе не попадают, поэтому лут = **всё,
//! что прибавилось** в трюме. Расходники (заряды/паста/бустеры) — по свежести пары ([`fresh_pair`]):
//! копия «до» снята не раньше [`FRESH_BEFORE_S`] до входа, «после» — в течение [`AFTER_MAX_S`] после выхода,
//! и между ними только этот забег — перезарядиться было негде, их рост тоже лут (заряды — минус вернувшиеся
//! из оружия при смене заряда, не больше заряженного по фиту). Иначе (копия «до» старше или сравнение с
//! предыдущей копией) их рост — перезарядка/переложено, не лут.
//! Филаменты: сожжён ровно один ([`crate::run_loot::pick_burn`]); для его вида выпало = прирост + 1 (сгорел
//! один и выпал такой же — лут +1), рост других видов — лут. Мутированные модули, чертежи, книги,
//! материалы — всё по цене Jita; без цены — «без цены» (в сумму 0, но в списке). Убыль (продано,
//! переложено) игнорируется. Убыль расходников ([`crate::supplies::consumption`]) — строка «расходники −X»
//! в итоге забега и статистика расхода.

use crate::model::{CargoStatus, Consumable, RunLoot, RunLootItem, RunSummary, RunSupply};
use crate::profit::{classify, LootClass, TypeRow};
use crate::store::Store;
use chrono::{Duration, NaiveDateTime};
use once_cell::sync::Lazy;
use regex::Regex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Копия «до входа» — не старше этого до старта забега.
pub const BEFORE_MAX_S: i64 = 60 * 60;
/// Копия «после выхода» — не позже этого после конца забега; столько же висит подсказка.
pub const AFTER_MAX_S: i64 = 5 * 60;
/// Подсказка «перед заходом скопируй трюм», если последняя копия старше.
pub const REMIND_BEFORE_S: i64 = 15 * 60;
/// «Свежая» копия «до»: не раньше этого до входа. Тогда между копиями перезарядиться было негде —
/// рост зарядов/пасты/бустеров тоже лут (см. [`fresh_pair`]).
pub const FRESH_BEFORE_S: i64 = 15 * 60;

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS cargo_copies (
           id INTEGER PRIMARY KEY AUTOINCREMENT, char_id INTEGER NOT NULL, at TEXT NOT NULL, json TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS cargo_copies_char ON cargo_copies(char_id, at);
         -- название (в т.ч. русское из копии инвентаря) → type_id
         CREATE TABLE IF NOT EXISTS type_aliases (name TEXT PRIMARY KEY, type_id INTEGER NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// Строка копии инвентаря.
#[derive(Debug, Clone, PartialEq)]
pub struct CargoLine {
    pub name: String,
    pub qty: i64,
}

static INT: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d{1,3}(?:[ \u{a0}\u{202f},.'’]\d{3})+|\d+)$").unwrap());

fn int_of(s: &str) -> Option<i64> {
    let s = s.trim();
    INT.is_match(s).then(|| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().ok()).flatten()
}

/// Похоже ли на копию инвентаря EVE; если да — строки (одинаковые названия сложены, порядок сохранён).
pub fn parse_inventory(text: &str) -> Option<Vec<CargoLine>> {
    if text.len() > 512 * 1024 {
        return None;
    }
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() || lines.len() > 5000 {
        return None;
    }
    // Клиент EVE пишет «Название*<TAB>Кол-во»; у штучных предметов (чертежи) количества и таба может не быть.
    // Поэтому таб обязателен хотя бы в половине строк, а не в каждой.
    let with_tab = lines.iter().filter(|l| l.contains('\t')).count();
    if with_tab == 0 || with_tab * 2 < lines.len() {
        return None;
    }
    let mut out: Vec<CargoLine> = Vec::new();
    for l in lines {
        let cols: Vec<&str> = l.split('\t').collect();
        // «*» в конце — метка локализации клиента, к названию не относится
        let name = cols[0].trim().trim_end_matches('*').trim();
        if name.is_empty() || name.len() > 200 || int_of(name).is_some() {
            return None;
        }
        let qty = if cols.len() < 2 || cols[1].trim().is_empty() { Some(1) } else { cols[1..].iter().find_map(|c| int_of(c)) };
        let qty = qty.unwrap_or(1).max(1);
        match out.iter_mut().find(|x| x.name == name) {
            Some(x) => x.qty += qty,
            None => out.push(CargoLine { name: name.to_string(), qty }),
        }
    }
    Some(out)
}

/// Предмет копии трюма.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CopyItem {
    /// Тип EVE; название без типа (не нашлось в справочнике/ESI) — отрицательный псевдо-id по имени ([`pseudo_id`]).
    pub type_id: i32,
    pub name: String,
    /// `loot` (абисс-лут и мутаплазмиды) / `filament` / `mutated` / расходники `charge` | `paste` | `booster` /
    /// `other` — всё остальное (модули, чертежи, книги…).
    pub class: String,
    pub qty: i64,
}

/// Копия трюма персонажа.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CargoCopy {
    pub at: String,
    pub items: Vec<CopyItem>,
    /// Сколько строк всего (вместе с расходниками) — для отладки/подписи.
    #[serde(default)]
    pub lines: u32,
    /// В копии сохранены и расходники (копии старых версий — только абисс-классы).
    #[serde(default)]
    pub consumables: bool,
    /// В копии сохранены все строки (версия 0.1.1+); у прежних — только абисс-классы и расходники,
    /// прочий лут по ним не посчитать.
    #[serde(default)]
    pub full: bool,
}

/// Псевдо-id для строки без типа: отрицательный FNV-1a от названия (стабилен между копиями).
pub fn pseudo_id(name: &str) -> i32 {
    let mut h: u32 = 0x811c9dc5;
    for b in name.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    -((h & 0x3fff_ffff) as i32) - 1
}

/// Филамент по названию («Fierce Firestorm Filament»): класс известен и без группы типа — новый тип, у которого
/// ESI ещё не отдал детали (лимит деталей на копию, сбой сети), иначе выпал бы из сравнения копий (0.6.5).
pub fn is_filament_name(name: &str) -> bool {
    crate::tiers::parse_filament(name).is_some()
}

/// Класс предмета копии по типу.
pub fn class_of(t: &TypeRow) -> &'static str {
    if is_filament_name(&t.name) {
        return "filament";
    }
    match classify(t) {
        LootClass::Loot | LootClass::Mutaplasmid => "loot",
        LootClass::Filament => "filament",
        LootClass::Mutated => "mutated",
        LootClass::Other => crate::supplies::consumable_kind(t).unwrap_or("other"),
    }
}

impl CargoCopy {
    /// Из разобранных строк и справочника (название → тип). Хранятся все строки: без типа — с
    /// псевдо-id ([`pseudo_id`]); расходник узнаётся по категории/группе, а если они неизвестны — по названию.
    pub fn build(at: &str, lines: &[CargoLine], types: &HashMap<String, TypeRow>) -> Self {
        let mut items: Vec<CopyItem> = Vec::new();
        for l in lines {
            let (type_id, name, class) = match types.get(&l.name) {
                Some(t) => (t.type_id, t.name.clone(), class_of(t)),
                None if is_filament_name(&l.name) => (pseudo_id(&l.name), l.name.clone(), "filament"),
                None => (pseudo_id(&l.name), l.name.clone(), crate::supplies::consumable_kind_by_name(&l.name).unwrap_or("other")),
            };
            match items.iter_mut().find(|x| x.type_id == type_id) {
                Some(x) => x.qty += l.qty,
                None => items.push(CopyItem { type_id, name, class: class.into(), qty: l.qty }),
            }
        }
        Self { at: at.into(), items, lines: lines.len() as u32, consumables: true, full: true }
    }

    pub(crate) fn qty(&self, t: i32) -> i64 {
        self.items.iter().filter(|x| x.type_id == t).map(|x| x.qty).sum()
    }
}

/// Что получилось с копией (событие `cargo_copy` для оверлея).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CargoOutcome {
    /// `baseline` — трюм запомнен; `run` — посчитан лут забега; `no_before` — копии «до» нет и между
    /// копиями не ровно один забег (лут — по ESI); `in_run` — копия во время забега.
    pub kind: String,
    pub char_id: u64,
    pub char_name: String,
    pub at: String,
    pub run_id: Option<String>,
    pub isk_loot: f64,
    pub isk_burned: f64,
    pub isk_net: f64,
    /// Расходники за забег (входят в `isk_net` со знаком минус).
    #[serde(default)]
    pub isk_supplies: f64,
    pub items: u32,
    /// Копия «до входа» была (`true`) или сравнение с предыдущей копией (`false`).
    pub paired: bool,
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

fn secs(a: &str, b: &str) -> i64 {
    match (parse_iso(a), parse_iso(b)) {
        (Some(a), Some(b)) => (b - a).num_seconds(),
        _ => i64::MAX,
    }
}

/// Секунды от `a` до `b` (UTC ISO).
pub fn secs_pub(a: &str, b: &str) -> i64 {
    secs(a, b)
}

/// Конец забега (UTC ISO).
pub fn run_end(r: &RunSummary) -> String {
    r.ended_at.clone().unwrap_or_else(|| {
        parse_iso(&r.started_at)
            .map(|t| (t + Duration::seconds(r.duration_s)).format("%Y-%m-%dT%H:%M:%S").to_string())
            .unwrap_or_else(|| r.started_at.clone())
    })
}

/// Пара копий для забега: «до» (или предыдущая при ровно одном забеге между) и «после».
/// Возвращает (до, после, была ли настоящая копия «до»).
pub fn pick_pair<'a>(copies: &'a [CargoCopy], runs: &[RunSummary], run: &RunSummary) -> Option<(&'a CargoCopy, &'a CargoCopy, bool)> {
    let end = run_end(run);
    let after = copies.iter().filter(|c| c.at > end && secs(&end, &c.at) <= AFTER_MAX_S).last()?;
    let ends: Vec<String> = runs.iter().filter(|r| r.id != run.id).map(run_end).collect();
    let starts: Vec<&str> = runs.iter().filter(|r| r.id != run.id).map(|r| r.started_at.as_str()).collect();
    let prev = copies.iter().filter(|c| c.at <= run.started_at).last()?;
    let clean = !ends.iter().any(|e| e.as_str() > prev.at.as_str() && e.as_str() <= run.started_at.as_str());
    if clean && secs(&prev.at, &run.started_at) <= BEFORE_MAX_S {
        return Some((prev, after, true));
    }
    // откат: между предыдущей копией и копией «после» ровно один забег
    let other = starts.iter().any(|s| *s > prev.at.as_str() && *s <= after.at.as_str())
        || ends.iter().any(|e| e.as_str() > prev.at.as_str() && e.as_str() <= after.at.as_str());
    (!other).then_some((prev, after, false))
}

/// Пара копий «свежая»: настоящая копия «до» (`paired`) не раньше [`FRESH_BEFORE_S`] до входа, «после» — в
/// течение [`AFTER_MAX_S`] после выхода, и между ними не начинался и не кончался другой забег. Тогда
/// перезарядиться было негде — рост расходников за забег тоже лут.
pub fn fresh_pair(before: &CargoCopy, after: &CargoCopy, runs: &[RunSummary], run: &RunSummary, paired: bool) -> bool {
    let end = run_end(run);
    if !paired || before.at.as_str() > run.started_at.as_str() || after.at.as_str() <= end.as_str() {
        return false;
    }
    if secs(&before.at, &run.started_at) > FRESH_BEFORE_S || secs(&end, &after.at) > AFTER_MAX_S {
        return false;
    }
    let (b, a) = (before.at.as_str(), after.at.as_str());
    !runs.iter().filter(|r| r.id != run.id).any(|r| {
        let e = run_end(r);
        (r.started_at.as_str() > b && r.started_at.as_str() <= a) || (e.as_str() > b && e.as_str() <= a)
    })
}

/// Все type_id пары копий (для цен): положительные (псевдо-id цены не имеют).
pub fn price_ids(before: &CargoCopy, after: &CargoCopy) -> Vec<i32> {
    let mut v: Vec<i32> = before.items.iter().chain(after.items.iter()).map(|x| x.type_id).filter(|t| *t > 0).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Лут забега по паре копий (см. правило в описании модуля). `price` — цены за штуку по type_id (Jita /
/// покупка для филаментов); `used` — расход расходников за забег (`None` — копии без расходников).
/// Сожжён ровно один филамент — выбранный по `hint` среди видов, что были в трюме до входа, иначе среди
/// убывших (см. [`crate::run_loot::pick_burn`]); не определился — `burned` пуст, филамент возьмётся из окна ESI.
/// `fresh` — пара свежая ([`fresh_pair`]): рост расходников тоже лут; значение — заряжено в оружие по фиту
/// забега (рост такого заряда, не больше заряженного, — вернулся из оружия при смене заряда, не лут; так же
/// его учитывает [`crate::supplies::consumption`]). `None` — рост расходников = перезарядка, не лут.
pub fn run_loot_of(
    before: &CargoCopy,
    after: &CargoCopy,
    price: &HashMap<i32, f64>,
    hint: &crate::run_loot::BurnHint,
    used: Option<&[Consumable]>,
    fresh: Option<&HashMap<i32, i64>>,
) -> RunLoot {
    let mut all: BTreeMap<i32, (String, String)> = BTreeMap::new();
    for x in before.items.iter().chain(after.items.iter()) {
        // копии, сохранённые до 0.6.5: новый филамент без группы типа записан как «other»
        let class = if is_filament_name(&x.name) { "filament".to_string() } else { x.class.clone() };
        all.entry(x.type_id).or_insert((x.name.clone(), class));
    }
    // филамент: из видов, что были в трюме до входа (сгорел и выпал такой же — убыли нет), иначе из убывших
    let fils: Vec<(i32, String, i64, i64)> = all
        .iter()
        .filter(|(_, (_, c))| c == "filament")
        .map(|(t, (n, _))| (*t, crate::run_loot::burn_label(n), before.qty(*t), after.qty(*t) - before.qty(*t)))
        .collect();
    let cands: Vec<usize> = (0..fils.len()).filter(|&i| fils[i].2 > 0).collect();
    let dec: Vec<usize> = (0..fils.len()).filter(|&i| fils[i].3 < 0).collect();
    let pick = |ix: &[usize]| {
        let r: Vec<&str> = ix.iter().map(|&i| fils[i].1.as_str()).collect();
        crate::run_loot::pick_burn(&r, hint).map(|k| ix[k])
    };
    // убыл ровно один вид — сожгли его, что бы ни было выбрано в «сейчас жгу» / тире забега (верим убыли);
    // иначе — по подсказке среди бывших в трюме, затем среди убывших
    let exact = dec.len() == 1;
    let burn = if exact { Some(dec[0]) } else { pick(&cands).or_else(|| pick(&dec)) };

    let mut l = RunLoot { attribution: "clipboard".into(), runs_in_window: 1, ..Default::default() };
    for (t, (name, class)) in &all {
        let mut d = after.qty(*t) - before.qty(*t);
        match class.as_str() {
            c if crate::supplies::is_consumable_class(c) => match fresh {
                None => continue,
                // вернулось из оружия при смене заряда — не лут
                Some(loaded) if c == "charge" && d > 0 => d -= d.min(loaded.get(t).copied().unwrap_or(0)),
                Some(_) => {}
            },
            "filament" if burn.is_some_and(|i| fils[i].0 == *t) => d += 1,
            "mutated" if d > 0 => l.mutated += d as u32,
            _ => {}
        }
        if d > 0 {
            let isk = price.get(t).map(|u| u * d as f64);
            l.items.push(RunLootItem { type_id: *t, name: name.clone(), qty: d as f64, isk, mutated: class == "mutated" });
        }
    }
    if let Some(i) = burn {
        let (t, label) = (fils[i].0, fils[i].1.clone());
        l.burned = vec![crate::model::RunBurn { name: label, qty: 1.0, isk: price.get(&t).copied().unwrap_or(0.0) }];
        l.burn_exact = exact;
    }
    l.supplies = used
        .unwrap_or(&[])
        .iter()
        .map(|c| RunSupply { type_id: c.type_id, name: c.name.clone(), kind: c.kind.clone(), qty: c.qty, isk: price.get(&c.type_id).map(|u| u * c.qty as f64) })
        .collect();
    l.partial = !(before.full && after.full);
    l.fresh = fresh.is_some();
    l.copy_before = Some(before.at.clone());
    l.copy_after = Some(after.at.clone());
    // пока ESI не подтвердил — весь лут по копии входит в итог дня отдельно (см. `run_loot::attribute`)
    l.unconfirmed = l.items.clone();
    l.unconfirmed_burned = l.burned.clone();
    l.totals();
    l
}

/// Виды филаментов (метки «Fierce Firestorm»), которых в трюме стало меньше между копиями «до» и «после».
pub fn filament_drops(before: &CargoCopy, after: &CargoCopy) -> Vec<String> {
    let mut ids: Vec<(i32, &str)> = before
        .items
        .iter()
        .chain(after.items.iter())
        .filter(|x| x.class == "filament" || is_filament_name(&x.name))
        .map(|x| (x.type_id, x.name.as_str()))
        .collect();
    ids.sort();
    ids.dedup_by_key(|x| x.0);
    ids.into_iter().filter(|(t, _)| after.qty(*t) < before.qty(*t)).map(|(_, n)| crate::run_loot::burn_label(n)).collect()
}

impl Store {
    pub fn save_cargo_copy(&self, char_id: u64, c: &CargoCopy) -> Result<(), String> {
        let j = serde_json::to_string(c).map_err(|e| e.to_string())?;
        self.db
            .execute("INSERT INTO cargo_copies(char_id,at,json) VALUES(?1,?2,?3)", params![char_id as i64, c.at, j])
            .map(|_| ())
            .map_err(|e| e.to_string())?;
        // храним последние 200 копий персонажа
        self.db
            .execute(
                "DELETE FROM cargo_copies WHERE char_id=?1 AND id NOT IN (SELECT id FROM cargo_copies WHERE char_id=?1 ORDER BY at DESC LIMIT 200)",
                [char_id as i64],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Копии трюма персонажа с `since` (по возрастанию времени).
    pub fn cargo_copies(&self, char_id: u64, since: &str) -> Vec<CargoCopy> {
        let Ok(mut st) = self.db.prepare("SELECT json FROM cargo_copies WHERE char_id=?1 AND at>=?2 ORDER BY at") else { return vec![] };
        st.query_map(params![char_id as i64, since], |r| r.get::<_, String>(0))
            .map(|it| it.flatten().filter_map(|j| serde_json::from_str(&j).ok()).collect())
            .unwrap_or_default()
    }

    /// Пара копий трюма, по которой посчитан лут забега (`copy_before` / `copy_after` сохранённого лута).
    pub(crate) fn copy_pair_of(&self, char_id: u64, l: &RunLoot) -> Option<(CargoCopy, CargoCopy)> {
        let (b_at, a_at) = (l.copy_before.as_deref()?, l.copy_after.as_deref()?);
        let cs = self.cargo_copies(char_id, b_at);
        let b = cs.iter().find(|x| x.at == b_at)?.clone();
        let a = cs.iter().find(|x| x.at == a_at)?.clone();
        Some((b, a))
    }

    /// Виды филаментов, убывшие за забег в трюме этого окна (по паре копий); пусто — копий нет.
    pub(crate) fn run_filament_drops(&self, r: &RunSummary) -> Vec<String> {
        let Some(l) = self.stored_loot(&r.id).filter(|l| l.attribution == "clipboard") else { return vec![] };
        self.copy_pair_of(r.char_id, &l).map(|(b, a)| filament_drops(&b, &a)).unwrap_or_default()
    }

    /// Починка при запуске (0.6.5): забеги по копиям трюма с `copy_after` не раньше `since`, у которых по паре
    /// копий убыл ровно один вид филамента, а тир не «по трюму» (до 0.6.5 новый тип филамента без группы не
    /// считался филаментом — сгоревшим записывался филамент из подсказки «сейчас жгу»): филамент забега и тир —
    /// по трюму, на всю группу. Возвращает изменённые забеги (с окнами группы).
    pub fn repair_cargo_tiers(&self, since: &str) -> Result<Vec<String>, String> {
        let rows: Vec<(String, i64, String)> = {
            let Ok(mut st) = self.db.prepare("SELECT run_id, char_id, json FROM run_loot WHERE source='clipboard'") else { return Ok(vec![]) };
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())?.flatten().collect();
            v
        };
        let mut changed: Vec<String> = vec![];
        let mut chars: Vec<u64> = vec![];
        for (id, c, j) in rows {
            let c = c as u64;
            let Ok(mut l) = serde_json::from_str::<RunLoot>(&j) else { continue };
            if l.copy_after.as_deref().is_none_or(|a| a < since) {
                continue;
            }
            let Some(run) = self.run_by_id(&id) else { continue };
            if run.tier_source.as_deref() == Some(crate::tiers::SOURCE_CARGO) {
                continue;
            }
            let Some((b, a)) = self.copy_pair_of(c, &l) else { continue };
            let drops = filament_drops(&b, &a);
            let [label] = drops.as_slice() else { continue };
            if crate::tier_store::BurnKind::from_name(&format!("{label} Filament"), 1).and_then(|k| k.tier).is_none() {
                continue;
            }
            if l.burned.first().map(|x| x.name.as_str()) != Some(label.as_str()) || !l.burn_exact {
                let t = b.items.iter().chain(a.items.iter()).find(|x| crate::run_loot::burn_label(&x.name) == *label).map(|x| x.type_id);
                let price: Option<f64> = t.and_then(|t| self.db.query_row("SELECT price FROM prices WHERE type_id=?1 ORDER BY day DESC LIMIT 1", [t], |r| r.get(0)).ok());
                let isk = price.or(l.burned.first().map(|x| x.isk)).unwrap_or(0.0);
                let had_unconfirmed = !l.unconfirmed_burned.is_empty();
                l.burned = vec![crate::model::RunBurn { name: label.clone(), qty: 1.0, isk }];
                l.burn_exact = true;
                if had_unconfirmed {
                    l.unconfirmed_burned = l.burned.clone();
                }
                l.totals();
                let j = serde_json::to_string(&l).map_err(|e| e.to_string())?;
                self.db.execute("UPDATE run_loot SET json=?2 WHERE run_id=?1", params![id, j]).map_err(|e| e.to_string())?;
            }
            self.apply_cargo_tier(&id, label)?;
            match self.run_by_id(&id).and_then(|r| r.group_id) {
                Some(g) => changed.extend(self.group_members(&g).into_iter().map(|m| m.id)),
                None => changed.push(id.clone()),
            }
            if !chars.contains(&c) {
                chars.push(c);
            }
        }
        for c in chars {
            self.recompute_run_loot(c)?;
        }
        changed.sort();
        changed.dedup();
        Ok(changed)
    }

    /// Время последней копии трюма персонажа.
    pub fn last_cargo_copy_at(&self, char_id: u64) -> Option<String> {
        self.db.query_row("SELECT MAX(at) FROM cargo_copies WHERE char_id=?1", [char_id as i64], |r| r.get(0)).ok().flatten()
    }

    /// Тип по названию: английское (справочник) или ранее найденное русское.
    pub fn type_by_name(&self, name: &str) -> Option<TypeRow> {
        let id: Option<i32> = self
            .db
            .query_row("SELECT type_id FROM type_aliases WHERE name=?1", [name], |r| r.get(0))
            .ok()
            .or_else(|| self.db.query_row("SELECT type_id FROM esi_types WHERE name=?1", [name], |r| r.get(0)).ok());
        id.and_then(|t| self.type_row(t))
    }

    pub fn save_type_alias(&self, name: &str, type_id: i32) -> Result<(), String> {
        self.db
            .execute("INSERT OR REPLACE INTO type_aliases(name,type_id) VALUES(?1,?2)", params![name, type_id])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Новая копия трюма: сохранить и, если это «после выхода», посчитать лут забега.
    /// `in_run` — персонаж сейчас в абиссе; `price` — цены за штуку для нужных type_id.
    pub fn process_cargo_copy(
        &self,
        char_id: u64,
        char_name: &str,
        copy: CargoCopy,
        in_run: bool,
        price: &dyn Fn(&[i32]) -> HashMap<i32, f64>,
    ) -> Result<CargoOutcome, String> {
        let now = copy.at.clone();
        self.save_cargo_copy(char_id, &copy)?;
        let mut out = CargoOutcome { kind: "baseline".into(), char_id, char_name: char_name.into(), at: now.clone(), ..Default::default() };
        if in_run {
            out.kind = "in_run".into();
            return Ok(out);
        }
        let runs = self.all_runs(Some(char_id));
        let Some(run) = runs.iter().rev().find(|r| {
            let e = run_end(r);
            e < now && secs(&e, &now) <= AFTER_MAX_S
        }) else {
            return Ok(out);
        };
        let since = parse_iso(&run.started_at)
            .map(|t| (t - Duration::days(2)).format("%Y-%m-%dT%H:%M:%S").to_string())
            .unwrap_or_default();
        let copies = self.cargo_copies(char_id, &since);
        let Some((before, after, paired)) = pick_pair(&copies, &runs, run) else {
            out.kind = "no_before".into();
            out.run_id = Some(run.id.clone());
            return Ok(out);
        };
        // расход зарядов/расходников (с учётом заряженного по фиту) — в статистику и в итог забега
        let used = self.record_consumption(char_id, run, before, after)?;
        // свежая пара (копия «до» ≤ 15 мин до входа, «после» ≤ 5 мин, только этот забег) — рост расходников тоже лут
        let loaded = fresh_pair(before, after, &runs, run, paired).then(|| self.loaded_of_run(run));
        let loot = run_loot_of(before, after, &price(&price_ids(before, after)), &crate::run_loot::BurnHint::of(run), used.as_deref(), loaded.as_ref());
        self.save_clipboard_loot(char_id, &run.id, &loot)?;
        // тир и погода — по сожжённому филаменту (убыль в трюме): достовернее ручного выбора и ESI
        if let (true, Some(b)) = (loot.burn_exact, loot.burned.first()) {
            self.apply_cargo_tier(&run.id, &b.name)?;
        }
        self.recompute_run_loot(char_id)?;
        out.kind = "run".into();
        out.run_id = Some(run.id.clone());
        out.isk_loot = loot.isk_loot;
        out.isk_burned = loot.isk_burned;
        out.isk_net = loot.isk_net;
        out.isk_supplies = loot.isk_supplies;
        out.items = loot.items.len() as u32;
        out.paired = paired;
        Ok(out)
    }

    /// Подсказка оверлея про копии трюма. `run_active` — персонаж в абиссе; `last_end` — конец
    /// последнего забега (UTC ISO).
    pub fn cargo_status(&self, char_id: u64, run_active: bool, last_end: Option<&str>, now: &str) -> CargoStatus {
        let last = self.last_cargo_copy_at(char_id);
        let need = if run_active {
            None
        } else {
            match (last_end, last.as_deref()) {
                (Some(e), c) if secs(e, now) <= AFTER_MAX_S && c.is_none_or(|c| c <= e) => Some("after"),
                (_, None) => Some("before"),
                (Some(e), Some(c)) if c <= e => Some("before"),
                (_, Some(c)) if secs(c, now) > REMIND_BEFORE_S => Some("before"),
                _ => None,
            }
        };
        CargoStatus { last_copy_at: last, need: need.map(str::to_string) }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn real_eve_copy_ru_client() {
        // копия трюма пользователя (клиент EVE, 05.12.2026)
        let t = "Nanite Repair Paste*\t295\nBlastShot Condenser Pack M*\t902\nElectroPunch Ultra M*\t3936\nStrikeSnipe Ultra M*\t1169\nAgency 'Hardshell' TB5 Dose II*\t2\nStandard Blue Pill Booster*\t2\nZero-Point Condensate*\t124\nGravid Medium Cap Battery Mutaplasmid*\t1\nChaotic Electrical Filament*\t1\nRaging Firestorm Filament*\t1\nTriglavian Survey Database*\t38\nTriglavian Survey Database*\t57\nTriglavian Survey Database*\t124\nBaryon Exotic Plasma M Blueprint*\t\nVeles Supratidal Entropic Disintegrator Blueprint*\n";
        let v = parse_inventory(t).expect("копия трюма должна разбираться");
        let q = |n: &str| v.iter().find(|x| x.name == n).map(|x| x.qty);
        assert_eq!(q("Triglavian Survey Database"), Some(219));
        assert_eq!(q("Nanite Repair Paste"), Some(295));
        assert_eq!(q("Baryon Exotic Plasma M Blueprint"), Some(1));
        assert_eq!(q("Veles Supratidal Entropic Disintegrator Blueprint"), Some(1));
        assert_eq!(q("Chaotic Electrical Filament"), Some(1));
        assert_eq!(v.len(), 13, "три строки Survey Database складываются");
        // обычный текст — не копия трюма
        assert!(parse_inventory("привет\nкак дела").is_none());
    }

    use super::*;

    const EN: &str = "Triglavian Survey Database\t29\tTriglavian Data\tCommodity\t\t\t2,90 m3\t2 900 000,00 ISK\n\
Chaotic Electrical Filament\t3\tAbyssal Filaments\tCommodity\t\t\t0,30 m3\t75 000 000,00 ISK\n\
Abyssal Stasis Webifier\t\tStasis Web\tModule\t\tMedium\t5 m3\t\n\
Nanite Repair Paste\t1 250\tNanite Repair Paste\tCommodity\t\t\t12,50 m3\t28 000 000,00 ISK\r\n";
    const RU: &str = "Триглавская база данных исследований\t1 240\tДанные Триглава\tТовары\t\t\t12,4 м3\t124 000 000,00 ISK\n\
Хаотичная электрическая нить\t2\tНити бездны\tТовары\t\t\t0,2 м3\t50 000 000,00 ISK\n\
Триглавская база данных исследований\t10\tДанные Триглава\tТовары\t\t\t0,1 м3\t1 000 000,00 ISK";

    #[test]
    fn parses_english_and_russian_inventory() {
        let v = parse_inventory(EN).unwrap();
        assert_eq!(v.len(), 4);
        assert_eq!(v[0], CargoLine { name: "Triglavian Survey Database".into(), qty: 29 });
        assert_eq!(v[2].qty, 1, "пустое количество — 1 (штучный модуль)");
        assert_eq!(v[3].qty, 1250, "тысячи через пробел");
        let r = parse_inventory(RU).unwrap();
        assert_eq!(r.len(), 2, "одинаковые строки складываются");
        assert_eq!(r[0].qty, 1250);
        assert_eq!(r[1], CargoLine { name: "Хаотичная электрическая нить".into(), qty: 2 });
        assert_eq!(parse_inventory("Name\t1,234\tGroup").unwrap()[0].qty, 1234);
        assert_eq!(parse_inventory("X\t\t\t1.234.567").unwrap()[0].qty, 1, "первый столбец пуст — 1");
        // не инвентарь
        assert!(parse_inventory("просто текст").is_none());
        assert!(parse_inventory("строка\nбез таба\nещё\tодна").is_none(), "таб меньше чем в половине строк");
        assert!(parse_inventory("").is_none());
        assert!(parse_inventory("123\t5").is_none());
    }

    fn types() -> HashMap<String, TypeRow> {
        let t = |id, name: &str, group: &str, cat| TypeRow { type_id: id, name: name.into(), group_id: 1, group_name: group.into(), category_id: cat };
        HashMap::from([
            ("Triglavian Survey Database".into(), t(48121, "Triglavian Survey Database", "Triglavian Data", 17)),
            ("Триглавская база данных исследований".into(), t(48121, "Triglavian Survey Database", "Triglavian Data", 17)),
            ("Chaotic Electrical Filament".into(), t(56133, "Chaotic Electrical Filament", "Abyssal Filaments", 17)),
            ("Хаотичная электрическая нить".into(), t(56133, "Chaotic Electrical Filament", "Abyssal Filaments", 17)),
            ("Abyssal Stasis Webifier".into(), t(47702, "Abyssal Stasis Webifier", "Stasis Web", 7)),
            ("Nanite Repair Paste".into(), t(28668, "Nanite Repair Paste", "Nanite Repair Paste", 17)),
            ("Chaotic Dark Filament".into(), t(56131, "Chaotic Dark Filament", "Abyssal Filaments", 17)),
            ("Chaotic Firestorm Filament".into(), t(56132, "Chaotic Firestorm Filament", "Abyssal Filaments", 17)),
            ("Gravid Medium Cap Battery Mutaplasmid".into(), t(52230, "Gravid Medium Cap Battery Mutaplasmid", "Mutaplasmids", 17)),
        ])
    }

    #[test]
    fn diff_of_two_copies_is_run_loot() {
        let ty = types();
        let before = CargoCopy::build("2026-12-05T10:00:00", &parse_inventory(RU).unwrap(), &ty); // 1250 TSD, 2 нити
        assert_eq!(before.items.len(), 2);
        let after_txt = "Triglavian Survey Database\t1 540\tTriglavian Data\nChaotic Electrical Filament\t1\tAbyssal Filaments\nAbyssal Stasis Webifier\t\tStasis Web\nNanite Repair Paste\t900\tNanite Repair Paste";
        let after = CargoCopy::build("2026-12-05T10:25:00", &parse_inventory(after_txt).unwrap(), &ty);
        assert!(after.items.iter().any(|i| i.type_id == 28668 && i.class == "paste"), "расходники хранятся для статистики расхода");
        let l = run_loot_of(&before, &after, &HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0)]), &Default::default(), None, None);
        let it = |t: i32| l.items.iter().find(|i| i.type_id == t).map(|i| (i.qty, i.isk, i.mutated));
        assert_eq!(it(48121), Some((290.0, Some(29_000_000.0), false)));
        assert_eq!(it(47702), Some((1.0, None, true)), "мутированный — в списке, без цены");
        assert_eq!(it(56133), None, "сгорел один Electrical, другой не выпадал");
        assert!(it(28668).is_none(), "паста — расходник, не лут");
        assert_eq!(l.mutated, 1);
        assert_eq!((l.isk_loot, l.isk_burned, l.isk_net), (29_000_000.0, 25_000_000.0, 4_000_000.0));
        assert_eq!(l.burned[0].name, "Chaotic Electrical");
        assert_eq!(l.attribution, "clipboard");
    }

    fn run(id: &str, start: &str, end: &str) -> RunSummary {
        serde_json::from_value(serde_json::json!({
            "id": id, "char_id": 1, "char_name": "x", "started_at": start, "ended_at": end, "duration_s": secs(start, end),
            "status": "completed", "weather": null, "weather_level": null, "rooms": [], "dmg_out": 0, "dmg_in": 0, "loot_isk": null
        }))
        .unwrap()
    }
    fn copy(at: &str) -> CargoCopy {
        CargoCopy { at: at.into(), ..Default::default() }
    }

    #[test]
    fn pair_before_and_after() {
        let r1 = run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        let r2 = run("b", "2026-12-05T10:25:00", "2026-12-05T10:44:00");
        let runs = vec![r1.clone(), r2.clone()];
        // до входа (за 2 мин) и после выхода (через 3 мин)
        let c = vec![copy("2026-12-05T09:58:00"), copy("2026-12-05T10:21:00"), copy("2026-12-05T10:47:00")];
        let (b, a, paired) = pick_pair(&c, &runs, &r1).unwrap();
        assert_eq!((b.at.as_str(), a.at.as_str(), paired), ("2026-12-05T09:58:00", "2026-12-05T10:21:00", true));
        // копия 10:21 — «после» для a и «до» для b
        let (b, a, paired) = pick_pair(&c, &runs, &r2).unwrap();
        assert_eq!((b.at.as_str(), a.at.as_str(), paired), ("2026-12-05T10:21:00", "2026-12-05T10:47:00", true));
        // после выхода позже 5 минут — не считается
        let c2 = vec![copy("2026-12-05T09:58:00"), copy("2026-12-05T10:24:00")];
        assert!(pick_pair(&c2, &runs, &r1).is_none());
        // копии «до» нет (старая), но между копиями ровно один забег — сравнение с ней
        let c3 = vec![copy("2026-12-05T08:00:00"), copy("2026-12-05T10:20:00")];
        assert!(!pick_pair(&c3, &runs, &r1).unwrap().2);
        // старая копия, а между ней и «после» два забега — откат на ESI
        let c4 = vec![copy("2026-12-05T08:00:00"), copy("2026-12-05T10:46:00")];
        assert!(pick_pair(&c4, &runs, &r2).is_none());
    }

    #[test]
    fn copy_after_run_gives_clipboard_loot() {
        let s = Store::memory().unwrap();
        let ty = types();
        let r = run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        s.upsert_run(&r, false).unwrap();
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0)]);
        let c0 = CargoCopy::build("2026-12-05T09:57:00", &parse_inventory(RU).unwrap(), &ty);
        let o = s.process_cargo_copy(1, "x", c0, false, &price).unwrap();
        assert_eq!(o.kind, "baseline");
        let c1 = CargoCopy::build("2026-12-05T10:20:00", &parse_inventory("Triglavian Survey Database\t1 540\nChaotic Electrical Filament\t1").unwrap(), &ty);
        let o = s.process_cargo_copy(1, "x", c1, false, &price).unwrap();
        assert_eq!((o.kind.as_str(), o.paired, o.isk_net), ("run", true, 4_000_000.0));
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert_eq!((l.attribution.as_str(), l.isk_loot), ("clipboard", 29_000_000.0));
        assert_eq!(l.copy_before.as_deref(), Some("2026-12-05T09:57:00"));
    }

    #[test]
    fn overlay_hints() {
        let s = Store::memory().unwrap();
        let now = "2026-12-05T10:20:00";
        assert_eq!(s.cargo_status(1, false, None, now).need.as_deref(), Some("before"));
        // только что вышел, копии после выхода нет
        assert_eq!(s.cargo_status(1, false, Some("2026-12-05T10:18:00"), now).need.as_deref(), Some("after"));
        s.save_cargo_copy(1, &copy("2026-12-05T10:19:00")).unwrap();
        assert_eq!(s.cargo_status(1, false, Some("2026-12-05T10:18:00"), now).need, None);
        assert_eq!(s.cargo_status(1, false, Some("2026-12-05T10:18:00"), "2026-12-05T10:40:00").need.as_deref(), Some("before"));
        assert_eq!(s.cargo_status(1, true, Some("2026-12-05T10:18:00"), now).need, None, "в забеге подсказок нет");
    }

    /// Баг: Dark и Firestorm переложены в станцию, сожжён только Electrical (выбран «сейчас жгу: T5 Electrical»).
    /// За забег сгорает ровно один филамент; убыль лута (переложен) тоже не считается.
    #[test]
    fn one_filament_per_run_rest_is_moved() {
        let ty = types();
        let before_txt = "Chaotic Dark Filament\t1\nChaotic Firestorm Filament\t1\nChaotic Electrical Filament\t3\nTriglavian Survey Database\t500\nNanite Repair Paste\t300";
        let after_txt = "Chaotic Electrical Filament\t2\nTriglavian Survey Database\t120\nGravid Medium Cap Battery Mutaplasmid\t1\nNanite Repair Paste\t250";
        let price = |_: &[i32]| HashMap::from([(48121, 100_000.0), (56133, 25_000_000.0), (56131, 20_000_000.0), (56132, 22_000_000.0), (52230, 3_000_000.0)]);
        let build = |at: &str, t: &str| CargoCopy::build(at, &parse_inventory(t).unwrap(), &ty);
        let run_with = |r: &mut RunSummary, src: &str, tier: Option<u8>, w: Option<&str>, log_w: Option<&str>| {
            r.log_weather = log_w.map(str::to_string);
            r.apply_tier(tier, Some(src), w);
        };

        // 1) ручной выбор T5 Electrical
        let s = Store::memory().unwrap();
        let mut r = run("a", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        run_with(&mut r, crate::tiers::SOURCE_MANUAL, Some(5), Some("Electrical"), None);
        s.upsert_run(&r, false).unwrap();
        s.process_cargo_copy(1, "x", build("2026-12-05T09:57:00", before_txt), false, &price).unwrap();
        let o = s.process_cargo_copy(1, "x", build("2026-12-05T10:20:00", after_txt), false, &price).unwrap();
        assert_eq!(o.kind, "run");
        assert_eq!(o.isk_burned, 25_000_000.0, "один филамент — Chaotic Electrical");
        assert_eq!(o.isk_loot, 3_000_000.0, "убыль Survey Database (переложены) не минус и не плюс");
        let mut v = s.all_runs(Some(1));
        s.attach_loot(&mut v);
        let l = v[0].loot.as_ref().unwrap();
        assert_eq!(l.burned.len(), 1);
        assert_eq!((l.burned[0].name.as_str(), l.burned[0].qty), ("Chaotic Electrical", 1.0));

        // 2) без ручного выбора: тир по Овермайнду + погода из логов
        let before = build("2026-12-05T09:57:00", before_txt);
        let after = build("2026-12-05T10:20:00", after_txt);
        let mut r2 = run("b", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        run_with(&mut r2, crate::tiers::SOURCE_OVERMIND, Some(5), None, Some("Electrical"));
        let l = run_loot_of(&before, &after, &price(&[]), &crate::run_loot::BurnHint::of(&r2), None, None);
        assert_eq!(l.burned.iter().map(|b| (b.name.as_str(), b.qty)).collect::<Vec<_>>(), vec![("Chaotic Electrical", 1.0)]);

        // 3) тир есть, погоды нет — все три T5: неизвестно, из копии не списываем (возьмётся из ESI)
        let mut r3 = run("c", "2026-12-05T10:00:00", "2026-12-05T10:18:00");
        run_with(&mut r3, crate::tiers::SOURCE_OVERMIND, Some(5), None, None);
        assert!(run_loot_of(&before, &after, &price(&[]), &crate::run_loot::BurnHint::of(&r3), None, None).burned.is_empty());

        // 4) ничего не известно, но убыл ровно один вид (2 шт — второй переложен) — он, одна штука
        let after1 = build("2026-12-05T10:20:00", "Chaotic Dark Filament\t1\nChaotic Firestorm Filament\t1\nChaotic Electrical Filament\t1");
        let l = run_loot_of(&before, &after1, &price(&[]), &Default::default(), None, None);
        assert_eq!(l.burned.iter().map(|b| (b.name.as_str(), b.qty, b.isk)).collect::<Vec<_>>(), vec![("Chaotic Electrical", 1.0, 25_000_000.0)]);
    }
}
