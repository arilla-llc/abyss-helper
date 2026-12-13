//! Учёт абисс-лута по ESI: снимки ассетов + сделки кошелька → события дохода/расхода.
//!
//! Правила (согласованы с пользователем):
//! - снимок ассетов раз в час (по `Expires`); прирост предметов абисс-групп, не объяснённый
//!   покупками на рынке, — доход по цене Jita на момент появления;
//! - предмет абисс-группы, который выпал и был продан между снимками, — доход по реальной цене продажи;
//! - уменьшение числа филаментов, не объяснённое продажами, — расход (сожжены). Цена — последняя
//!   цена покупки этого филамента (за 30 дней), иначе Jita. Покупка сама по себе расходом не считается,
//!   иначе купленный и сожжённый филамент учёлся бы дважды;
//! - лут, ушедший из ассетов без продажи (выставлен на продажу, отдан контрактом), запоминается
//!   «в резерве» на 90 дней: если он вернётся (ордер снят) или будет продан с ордера, это не новый доход;
//! - мутаплазмида, исчезнувшая одновременно с появлением абиссального модуля, — потрачена на мутацию;
//! - новые мутированные модули, не объяснённые мутацией, — «выпало N модулей, цена не определена»;
//! - продажа и покупка всего остального игнорируются; сделки дедуплицируются по `transaction_id`.
//!
//! Первое подключение персонажа (точка отсчёта, baseline):
//! - история кошелька (ESI хранит ~30 дней, до 2500 сделок за запрос, дальше — `from_id`) до точки
//!   отсчёта разбирается в события `source = history`: продажа абисс-лута — доход по цене сделки
//!   (за вычетом ранее купленного того же типа — перепродажа не доход), покупка филаментов — расход
//!   (за вычетом лежащих на складе в момент отсчёта и перепроданных). Мутированные модули рынком
//!   не продаются — игнор. Одна сделка — не больше одного события (`loot_events.tx_id` уникален),
//!   и история никогда не заходит за самую раннюю точку отсчёта персонажа;
//! - склад (абисс-лут в ассетах) оценивается по Jita отдельно от дохода: в момент отсчёта и
//!   заново при каждом новом снимке. Мутированные модули и филаменты — количеством.

use crate::esi::*;
use crate::model::{FitItem, Fitting, HistoryInfo, Stock, StockFilament, StockItem};
use crate::price::{Price, PriceSource};
use crate::store::Store;
use chrono::{Duration, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

// ---------------------------------------------------------------- что считать абисс-лутом
// Имена групп — английские, как их отдаёт ESI `/universe/groups/{id}/?language=en`.

/// Группы абисс-лута.
pub const LOOT_GROUPS: &[&str] = &[
    "Triglavian Data",        // Triglavian Survey Database
    "Triglavian Datastreams", // Trinary datastreams
    "Abyssal Materials",      // Zero-Point Condensate, Crystalline Isogen-10 и т.п.
];
/// Группы мутаплазмид (тоже лут; исчезновение при мутации — не продажа).
pub const MUTAPLASMID_GROUPS: &[&str] = &["Mutaplasmids"];
/// Группы абиссальных филаментов: их уменьшение — расход.
pub const FILAMENT_GROUPS: &[&str] = &["Abyssal Filaments", "Abyssal Proving Filaments"];
/// Чертежи и книги из кэшей абисса: (категория ESI, слово в названии типа).
/// 9 — Blueprint, 16 — Skill.
pub const LOOT_NAME_RULES: &[(i32, &str)] = &[
    (9, "Entropic"),
    (9, "Exotic Plasma"),
    (9, "Damavik"),
    (9, "Kikimora"),
    (9, "Vedmak"),
    (9, "Drekavac"),
    (9, "Leshak"),
    (9, "Rodiva"),
    (9, "Ikitursa"),
    (9, "Zarmazd"),
    (9, "Nergal"),
    (9, "Draugur"),
    (16, "Precursor"),
];
/// Мутированные модули/дроны: категория (7 — Module, 18 — Drone) и префикс названия.
pub const MUTATED_CATEGORIES: &[i32] = &[7, 18];
pub const MUTATED_PREFIXES: &[&str] = &["Abyssal "];

/// Сколько держим «резерв» ушедшего из ассетов лута (максимальный срок ордера).
const ESCROW_DAYS: i64 = 90;
/// За сколько дней ищем цену покупки филамента.
const PURCHASE_LOOKBACK_DAYS: i64 = 30;
/// Сделок в одном ответе ESI `/wallet/transactions/` (полная страница — есть смысл листать дальше).
pub const WALLET_PAGE: usize = 2500;
/// Не больше страниц истории за раз (ESI всё равно хранит ~30 дней).
const WALLET_MAX_PAGES: usize = 20;
/// Не больше поштучных запросов деталей типов для склада за одну синхронизацию (остальные — в следующую).
const STOCK_RESOLVE_LIMIT: usize = 60;
/// То же для типов из истории кошелька. Вместе со складом первое подключение «толстого» персонажа
/// не делает сотни запросов разом: справочник докачивается по часу в следующих синхронизациях.
const HISTORY_RESOLVE_LIMIT: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootClass {
    Loot,
    Mutaplasmid,
    Filament,
    Mutated,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeRow {
    pub type_id: i32,
    pub name: String,
    pub group_id: i32,
    pub group_name: String,
    pub category_id: i32,
}

pub fn classify(t: &TypeRow) -> LootClass {
    let g = t.group_name.as_str();
    if FILAMENT_GROUPS.contains(&g) {
        LootClass::Filament
    } else if MUTAPLASMID_GROUPS.contains(&g) {
        LootClass::Mutaplasmid
    } else if LOOT_GROUPS.contains(&g) || LOOT_NAME_RULES.iter().any(|(c, w)| *c == t.category_id && t.name.contains(w)) {
        LootClass::Loot
    } else if MUTATED_CATEGORIES.contains(&t.category_id) && MUTATED_PREFIXES.iter().any(|p| t.name.starts_with(p)) {
        LootClass::Mutated
    } else {
        LootClass::Other
    }
}

// ---------------------------------------------------------------- снимок и разница

/// Снимок ассетов персонажа (хранится JSON-ом).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AssetSnapshot {
    /// UTC, `YYYY-MM-DDTHH:MM:SS` — на какой момент сняты данные (Last-Modified).
    pub taken_at: String,
    /// Количество по типам (по всем локациям, включая трюмы и контейнеры).
    pub counts: BTreeMap<i32, i64>,
    /// item_id всех штучных предметов — чтобы видеть новые мутированные модули.
    pub singletons: BTreeSet<u64>,
    /// Лут, ушедший без продажи: тип → [(кол-во, когда)].
    #[serde(default)]
    pub escrow: BTreeMap<i32, Vec<(i64, String)>>,
    /// Корабли с чем-то в слотах/дронбее: item_id → type_id (0 — тип не найден в ассетах).
    #[serde(default)]
    pub ships: BTreeMap<u64, i32>,
    /// Содержимое этих кораблей (слоты, дроны, трюм) — для фита забега.
    #[serde(default)]
    pub ship_items: Vec<ShipItem>,
}

/// Предмет внутри корабля персонажа.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShipItem {
    pub item_id: u64,
    pub type_id: i32,
    /// item_id корабля.
    pub location_id: u64,
    pub flag: String,
    pub qty: i64,
    #[serde(default)]
    pub singleton: bool,
}

impl AssetSnapshot {
    pub fn from_assets(assets: &[Asset], taken_at: &str) -> (Self, BTreeMap<u64, i32>) {
        let mut s = AssetSnapshot { taken_at: taken_at.into(), ..Default::default() };
        let mut single = BTreeMap::new();
        for a in assets {
            *s.counts.entry(a.type_id).or_default() += a.quantity.max(1);
            if a.is_singleton {
                s.singletons.insert(a.item_id);
                single.insert(a.item_id, a.type_id);
            }
        }
        // корабль — то, во что что-то установлено (слоты) или в чьём дронбее лежат дроны
        let ship_ids: BTreeSet<u64> = assets.iter().filter(|a| crate::fit::is_fit_flag(&a.location_flag)).map(|a| a.location_id).collect();
        if !ship_ids.is_empty() {
            let types: HashMap<u64, i32> = assets.iter().filter(|a| ship_ids.contains(&a.item_id)).map(|a| (a.item_id, a.type_id)).collect();
            s.ships = ship_ids.iter().map(|id| (*id, types.get(id).copied().unwrap_or(0))).collect();
            s.ship_items = assets
                .iter()
                .filter(|a| ship_ids.contains(&a.location_id))
                .map(|a| ShipItem {
                    item_id: a.item_id,
                    type_id: a.type_id,
                    location_id: a.location_id,
                    flag: a.location_flag.clone(),
                    qty: a.quantity.max(1),
                    singleton: a.is_singleton,
                })
                .collect();
        }
        (s, single)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// Появилось в ассетах — цена Jita.
    Drop,
    /// Выпало и продано между снимками — цена продажи.
    Sold,
    /// Сожжённые филаменты — расход.
    Burn,
    /// Мутированные модули — без цены.
    Mutated,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Drop => "drop",
            EventKind::Sold => "sold",
            EventKind::Burn => "burn",
            EventKind::Mutated => "mutated",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub kind: EventKind,
    pub type_id: i32,
    pub qty: i64,
    /// Цена, если известна из сделки; иначе — оценить по рынку.
    pub price: Option<Price>,
    pub at: String,
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

fn take_escrow(escrow: &mut BTreeMap<i32, Vec<(i64, String)>>, t: i32, mut want: i64) -> i64 {
    let Some(list) = escrow.get_mut(&t) else { return 0 };
    let mut got = 0;
    while want > 0 && !list.is_empty() {
        let k = list[0].0.min(want);
        list[0].0 -= k;
        got += k;
        want -= k;
        if list[0].0 == 0 {
            list.remove(0);
        }
    }
    if list.is_empty() {
        escrow.remove(&t);
    }
    got
}

/// Сравнить снимки. `txs` — сделки между снимками, `cur_single` — штучные предметы текущего снимка.
/// Возвращает события и новый «резерв».
pub fn diff(
    prev: &AssetSnapshot,
    cur: &AssetSnapshot,
    cur_single: &BTreeMap<u64, i32>,
    txs: &[WalletTx],
    class: &dyn Fn(i32) -> LootClass,
    last_buy: &HashMap<i32, f64>,
) -> (Vec<Pending>, BTreeMap<i32, Vec<(i64, String)>>) {
    let at = cur.taken_at.clone();
    let mut out = Vec::new();
    let mut escrow = prev.escrow.clone();
    if let Some(now) = parse_iso(&at) {
        let cutoff = iso(now - Duration::days(ESCROW_DAYS));
        escrow.values_mut().for_each(|v| v.retain(|(_, t)| *t >= cutoff));
        escrow.retain(|_, v| !v.is_empty());
    }

    // сделки: тип → (куплено, продано, выручка)
    let mut agg: BTreeMap<i32, (i64, i64, f64)> = BTreeMap::new();
    for t in txs {
        let e = agg.entry(t.type_id).or_default();
        if t.is_buy {
            e.0 += t.quantity;
        } else {
            e.1 += t.quantity;
            e.2 += t.quantity as f64 * t.unit_price;
        }
    }

    // новые мутированные модули
    let mut new_mut: BTreeMap<i32, i64> = BTreeMap::new();
    for (item, t) in cur_single {
        if !prev.singletons.contains(item) && class(*t) == LootClass::Mutated {
            *new_mut.entry(*t).or_default() += 1;
        }
    }
    let mut muta_budget: i64 = new_mut.values().sum();
    let mut muta_used = 0;

    let types: BTreeSet<i32> = prev.counts.keys().chain(cur.counts.keys()).chain(agg.keys()).copied().collect();
    for t in types {
        let c = class(t);
        if !matches!(c, LootClass::Loot | LootClass::Mutaplasmid | LootClass::Filament) {
            continue;
        }
        let (bought, sold, sold_isk) = agg.get(&t).copied().unwrap_or_default();
        let p = prev.counts.get(&t).copied().unwrap_or(0);
        let n = cur.counts.get(&t).copied().unwrap_or(0);
        let unexplained = n - p - bought + sold;
        let ev = |kind, qty, price| Pending { kind, type_id: t, qty, price, at: at.clone() };

        if c == LootClass::Filament {
            if unexplained > 0 {
                out.push(ev(EventKind::Drop, unexplained, None));
            } else if unexplained < 0 {
                let price = last_buy.get(&t).map(|u| Price { unit: *u, source: "purchase" });
                out.push(ev(EventKind::Burn, -unexplained, price));
            }
            continue;
        }

        if unexplained > 0 {
            let rest = unexplained - take_escrow(&mut escrow, t, unexplained);
            let sold_part = rest.min(sold);
            if sold_part > 0 {
                let unit = sold_isk / sold as f64;
                out.push(ev(EventKind::Sold, sold_part, Some(Price { unit, source: "sale" })));
            }
            if rest > sold_part {
                out.push(ev(EventKind::Drop, rest - sold_part, None));
            }
        } else if unexplained < 0 {
            let mut gone = -unexplained;
            if c == LootClass::Mutaplasmid {
                let k = gone.min(muta_budget);
                muta_budget -= k;
                muta_used += k;
                gone -= k;
            }
            if gone > 0 {
                escrow.entry(t).or_default().push((gone, at.clone()));
            }
        }
    }

    for (t, n) in new_mut {
        let k = n.min(muta_used);
        muta_used -= k;
        if n > k {
            out.push(Pending { kind: EventKind::Mutated, type_id: t, qty: n - k, price: None, at: at.clone() });
        }
    }
    (out, escrow)
}

// ---------------------------------------------------------------- история продаж до подключения

/// Событие «по истории продаж»: одна сделка кошелька до точки отсчёта.
#[derive(Debug, Clone, PartialEq)]
pub struct HistEvent {
    pub tx_id: u64,
    /// `Sold` — продажа лута (доход), `Burn` — покупка филаментов (расход).
    pub kind: EventKind,
    pub type_id: i32,
    pub qty: i64,
    pub unit_price: f64,
    /// UTC `YYYY-MM-DDTHH:MM:SS` — время сделки.
    pub at: String,
}

/// Разобрать сделки до точки отсчёта (`txs` — по возрастанию даты) в события дохода/расхода.
/// `stock` — количество по типам в первом снимке ассетов.
pub fn history_events(txs: &[WalletTx], class: &dyn Fn(i32) -> LootClass, stock: &BTreeMap<i32, i64>) -> Vec<HistEvent> {
    let mut out = Vec::new();
    // лут: продажа ранее купленного того же типа — перепродажа, не доход
    let mut bought: HashMap<i32, i64> = HashMap::new();
    // филаменты: покупки, которые ещё лежат на складе или перепроданы, — не расход
    let mut fil_keep: HashMap<i32, i64> = HashMap::new();
    for t in txs {
        if class(t.type_id) == LootClass::Filament && !t.is_buy {
            *fil_keep.entry(t.type_id).or_default() += t.quantity;
        }
    }
    for (ty, n) in stock {
        if class(*ty) == LootClass::Filament {
            *fil_keep.entry(*ty).or_default() += n;
        }
    }
    let ev = |t: &WalletTx, kind, qty| HistEvent {
        tx_id: t.transaction_id,
        kind,
        type_id: t.type_id,
        qty,
        unit_price: t.unit_price,
        at: t.date.clone(),
    };
    for t in txs {
        match class(t.type_id) {
            LootClass::Loot | LootClass::Mutaplasmid => {
                let b = bought.entry(t.type_id).or_default();
                if t.is_buy {
                    *b += t.quantity;
                } else {
                    let k = t.quantity.min(*b);
                    *b -= k;
                    if t.quantity > k {
                        out.push(ev(t, EventKind::Sold, t.quantity - k));
                    }
                }
            }
            _ => {}
        }
    }
    // филаменты: со склада и перепроданными «закрываем» самые свежие покупки
    for t in txs.iter().rev() {
        if class(t.type_id) != LootClass::Filament || !t.is_buy {
            continue;
        }
        let keep = fil_keep.entry(t.type_id).or_default();
        let k = t.quantity.min(*keep);
        *keep -= k;
        if t.quantity > k {
            out.push(ev(t, EventKind::Burn, t.quantity - k));
        }
    }
    out.sort_by(|a, b| a.at.cmp(&b.at).then(a.tx_id.cmp(&b.tx_id)));
    out
}

// ---------------------------------------------------------------- склад

/// Порядок: лут по убыванию стоимости, филаменты — по тиру (старший первым), затем по названию.
pub fn sort_stock(s: &mut Stock) {
    s.items.sort_by(|a, b| b.isk.unwrap_or(0.0).total_cmp(&a.isk.unwrap_or(0.0)).then(a.name.cmp(&b.name)));
    s.filaments.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.qty.cmp(&a.qty)).then(a.label.cmp(&b.label)));
}

/// Склад по снимку: абисс-лут (с ценой), мутированные модули и филаменты (количеством).
pub fn stock_of(snap: &AssetSnapshot, types: &HashMap<i32, TypeRow>, prices: &HashMap<i32, Price>) -> Stock {
    let mut s = Stock { at: snap.taken_at.clone(), ..Default::default() };
    for (&t, &n) in &snap.counts {
        let Some(row) = types.get(&t) else { continue };
        if n <= 0 {
            continue;
        }
        match classify(row) {
            LootClass::Loot | LootClass::Mutaplasmid => {
                let isk = prices.get(&t).map(|p| p.unit * n as f64);
                match isk {
                    Some(v) => s.isk += v,
                    None => s.unpriced += n,
                }
                s.items.push(StockItem { type_id: t, name: row.name.clone(), qty: n, isk });
            }
            LootClass::Mutated => s.mutated += n,
            LootClass::Filament => {
                let f = crate::tiers::parse_filament(&row.name);
                let label = crate::tier_store::BurnKind::from_name(&row.name, n)
                    .map(|b| b.label)
                    .unwrap_or_else(|| row.name.trim_end_matches(" Filament").to_string());
                s.filaments.push(StockFilament {
                    type_id: t,
                    label,
                    tier: f.as_ref().and_then(|f| f.tier),
                    weather: f.and_then(|f| f.weather),
                    qty: n,
                });
            }
            LootClass::Other => {}
        }
    }
    sort_stock(&mut s);
    s
}

// ---------------------------------------------------------------- справочник типов

/// Достать типы из кэша, недостающие — из ESI (тип → группа). Неизвестные типы пропускаются.
pub fn resolve_types(esi: &Esi, store: &Store, ids: &BTreeSet<i32>) -> Result<HashMap<i32, TypeRow>, EsiError> {
    resolve_types_limited(esi, store, ids, usize::MAX)
}

/// Слова в названии, по которым тип может оказаться абисс-лутом, филаментом, мутаплазмидой или
/// абиссальным модулем: только для таких запрашиваются детали (группа/категория), остальные сразу
/// `Other` по одному имени. Добавляя группу в [`LOOT_GROUPS`], добавьте сюда слово из названий её предметов.
pub const NAME_HINTS: &[&str] = &[
    "Abyssal", "Filament", "Mutaplasmid", "Triglavian", "Datastream", "Trinary", "Condensate", "Isogen",
];

/// Стоит ли запрашивать детали типа (группа/категория) по его названию.
pub fn needs_details(name: &str) -> bool {
    NAME_HINTS.iter().any(|w| name.contains(w)) || LOOT_NAME_RULES.iter().any(|(_, w)| name.contains(w))
}

/// Потоков для поштучных запросов деталей.
const POOL: usize = 4;

/// `f` для каждого элемента в `POOL` потоках. `NotFound` → `None`; первая другая ошибка прерывает всё.
/// Перед каждым запросом проверяется лимит ошибок ESI.
pub(crate) fn par_fetch<T: Sync + Send + Copy, R: Send>(esi: &Esi, items: &[T], f: impl Fn(T) -> Result<R, EsiError> + Sync) -> Result<Vec<(T, Option<R>)>, EsiError> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<(T, Option<R>)>> = Mutex::new(Vec::with_capacity(items.len()));
    let err: Mutex<Option<EsiError>> = Mutex::new(None);
    std::thread::scope(|sc| {
        for _ in 0..POOL.min(items.len()) {
            sc.spawn(|| loop {
                if err.lock().map(|e| e.is_some()).unwrap_or(true) {
                    return;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&item) = items.get(i) else { return };
                if let Some(wait) = esi.error_limit_wait() {
                    err.lock().unwrap().get_or_insert(EsiError::RateLimited(wait));
                    return;
                }
                match f(item) {
                    Ok(r) => out.lock().unwrap().push((item, Some(r))),
                    Err(EsiError::NotFound) => out.lock().unwrap().push((item, None)),
                    Err(e) => {
                        err.lock().unwrap().get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    match err.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(out.into_inner().unwrap()),
    }
}

/// Имена типов пачками `/universe/names/`. Неизвестный ID роняет весь запрос (404) — тогда делим пополам.
fn names_batched(esi: &Esi, ids: &[i32]) -> Result<HashMap<i32, String>, EsiError> {
    let mut out = HashMap::new();
    let mut stack: Vec<Vec<i32>> = ids.chunks(crate::esi::NAMES_CHUNK).map(|c| c.to_vec()).collect();
    while let Some(chunk) = stack.pop() {
        if let Some(wait) = esi.error_limit_wait() {
            return Err(EsiError::RateLimited(wait));
        }
        let req: Vec<i64> = chunk.iter().map(|x| *x as i64).collect();
        match esi.names(&req) {
            Ok(v) => {
                for n in v.into_iter().filter(|n| n.category.is_empty() || n.category == "inventory_type") {
                    out.insert(n.id as i32, n.name);
                }
            }
            Err(EsiError::NotFound) if chunk.len() > 1 => {
                let (a, b) = chunk.split_at(chunk.len() / 2);
                stack.push(a.to_vec());
                stack.push(b.to_vec());
            }
            Err(EsiError::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// Как [`resolve_types`], но деталей (`/universe/types/{id}`) — не больше `limit` за вызов.
///
/// Неизвестные типы: сначала имена одним запросом `/universe/names/` (до 1000 ID); детали — только
/// для типов, похожих по названию на абисс-предметы ([`needs_details`]), параллельно в 4 потока;
/// остальные сохраняются по одному имени (группа 0 → `Other`).
pub fn resolve_types_limited(esi: &Esi, store: &Store, ids: &BTreeSet<i32>, limit: usize) -> Result<HashMap<i32, TypeRow>, EsiError> {
    let mut out = HashMap::new();
    let mut unknown = Vec::new();
    for &id in ids {
        match store.type_row(id) {
            Some(r) => {
                out.insert(id, r);
            }
            None => unknown.push(id),
        }
    }
    if unknown.is_empty() {
        return Ok(out);
    }
    let names = names_batched(esi, &unknown)?;
    let mut detail = Vec::new();
    for id in unknown {
        let Some(name) = names.get(&id) else {
            // ESI такого типа не знает: запоминаем, чтобы не спрашивать в каждой синхронизации
            let row = TypeRow { type_id: id, name: format!("#{id}"), group_id: 0, group_name: String::new(), category_id: 0 };
            store.save_type(&row).map_err(EsiError::Parse)?;
            out.insert(id, row);
            continue;
        };
        if needs_details(name) {
            detail.push(id);
        } else {
            let row = TypeRow { type_id: id, name: name.clone(), group_id: 0, group_name: String::new(), category_id: 0 };
            store.save_type(&row).map_err(EsiError::Parse)?;
            out.insert(id, row);
        }
    }
    detail.truncate(limit);
    for row in fetch_details(esi, store, &detail)? {
        out.insert(row.type_id, row);
    }
    Ok(out)
}

/// Детали типов (`/universe/types` → `/groups`) в 4 потока; сохраняются в справочник.
fn fetch_details(esi: &Esi, store: &Store, ids: &[i32]) -> Result<Vec<TypeRow>, EsiError> {
    let infos: Vec<crate::esi::TypeInfo> = par_fetch(esi, ids, |id| esi.type_info(id))?.into_iter().filter_map(|(_, t)| t).collect();
    let groups: BTreeSet<i32> = infos.iter().map(|t| t.group_id).filter(|g| store.group(*g).is_none()).collect();
    let groups: Vec<i32> = groups.into_iter().collect();
    for (_, g) in par_fetch(esi, &groups, |g| esi.group_info(g))? {
        if let Some(g) = g {
            store.save_group(g.group_id, &g.name, g.category_id).map_err(EsiError::Parse)?;
        }
    }
    let mut out = Vec::new();
    for t in infos {
        let Some((gname, cat)) = store.group(t.group_id) else { continue };
        let row = TypeRow { type_id: t.type_id, name: t.name, group_id: t.group_id, group_name: gname, category_id: cat };
        store.save_type(&row).map_err(EsiError::Parse)?;
        out.push(row);
    }
    Ok(out)
}

/// Типы по названиям из копии инвентаря (английский или русский клиент): справочник → ESI
/// `/universe/ids/` (до 500 имён за запрос, язык — по кириллице) → группа/категория как обычно.
/// Найденные русские названия запоминаются (`type_aliases`). Ненайденные имена пропускаются.
/// Похоже ли на название предмета EVE: буквы, цифры, пробелы и немного пунктуации; без адресов,
/// почты и «слов» вида `Passw0rd` (одно слово с цифрами или с заглавной внутри).
pub fn plausible_type_name(n: &str) -> bool {
    let len = n.chars().count();
    if !(2..=100).contains(&len) || !n.chars().any(char::is_alphabetic) {
        return false;
    }
    const PUNCT: &str = "-'’.,:()/&+«»\"!?–";
    if !n.chars().all(|c| c.is_alphanumeric() || c == ' ' || PUNCT.contains(c)) || n.contains("://") {
        return false;
    }
    if !n.contains(' ') {
        let chars: Vec<char> = n.chars().collect();
        let inner_upper = chars.windows(2).any(|w| w[0].is_lowercase() && w[1].is_uppercase());
        if chars.iter().any(char::is_ascii_digit) || inner_upper {
            return false;
        }
    }
    true
}

pub fn resolve_names(esi: &Esi, store: &Store, names: &[String]) -> Result<HashMap<String, TypeRow>, EsiError> {
    let mut out = HashMap::new();
    let mut unknown: Vec<String> = vec![];
    for n in names {
        match store.type_by_name(n) {
            Some(t) => {
                out.insert(n.clone(), t);
            }
            // в ESI уходят только строки, похожие на названия предметов: буфер обмена мог
            // содержать что угодно с табами (таблица, пароли), это не должно покидать компьютер
            None if plausible_type_name(n) => unknown.push(n.clone()),
            None => {}
        }
    }
    let (ru, en): (Vec<String>, Vec<String>) = unknown.into_iter().partition(|n| n.chars().any(|c| ('а'..='я').contains(&c.to_lowercase().next().unwrap_or(c)) || c == 'ё' || c == 'Ё'));
    let mut found: Vec<(String, i32)> = vec![];
    for (lang, list) in [("en", en), ("ru", ru)] {
        for chunk in list.chunks(500) {
            if let Some(wait) = esi.error_limit_wait() {
                return Err(EsiError::RateLimited(wait));
            }
            for x in esi.type_ids(chunk, lang)? {
                // ESI возвращает имя как в запросе (регистр может отличаться) — сопоставляем без регистра
                if let Some(n) = chunk.iter().find(|n| n.to_lowercase() == x.name.to_lowercase()) {
                    found.push((n.clone(), x.id as i32));
                }
            }
        }
    }
    let ids: BTreeSet<i32> = found.iter().map(|x| x.1).collect();
    let types = resolve_types(esi, store, &ids)?;
    for (n, id) in found {
        if let Some(t) = types.get(&id) {
            store.save_type_alias(&n, id).map_err(EsiError::Parse)?;
            out.insert(n, t.clone());
        }
    }
    Ok(out)
}

/// Как [`resolve_types`], но с группой/категорией для всех типов (фит: модуль или заряд).
/// Детали запрашиваются только для типов, известных пока лишь по имени.
pub fn resolve_types_detailed(esi: &Esi, store: &Store, ids: &BTreeSet<i32>) -> Result<HashMap<i32, TypeRow>, EsiError> {
    let mut out = resolve_types(esi, store, ids)?;
    let need: Vec<i32> = out.values().filter(|t| t.group_id == 0).map(|t| t.type_id).collect();
    for row in fetch_details(esi, store, &need)? {
        out.insert(row.type_id, row);
    }
    Ok(out)
}

// ---------------------------------------------------------------- синхронизация

#[derive(Debug, Clone, PartialEq)]
pub struct SyncResult {
    /// Раньше этого времени ESI вернёт тот же кэш ассетов.
    pub next_due: NaiveDateTime,
    /// Новых событий лута.
    pub events: usize,
    /// Забегов, помеченных как потерянные по killmail.
    pub lost_runs: usize,
    /// Первый снимок персонажа — точка отсчёта (плюс история продаж и склад).
    pub baseline: bool,
    /// Событий «по истории продаж», добавленных при этой синхронизации.
    pub history: usize,
    /// HTTP-запросов за эту синхронизацию (ESI и цены).
    pub requests: usize,
    /// Забегов, которым досохранён фит по новому снимку ассетов.
    pub fits: usize,
}

fn has(scopes: &[String], s: &str) -> bool {
    scopes.iter().any(|x| x == s)
}

/// Один проход синхронизации персонажа: кошелёк, ассеты, события лута, killmail-ы.
pub fn sync_character(
    esi: &Esi,
    store: &Store,
    prices: &dyn PriceSource,
    char_id: u64,
    token: &str,
    scopes: &[String],
    now: NaiveDateTime,
) -> Result<SyncResult, EsiError> {
    if !has(scopes, SCOPE_ASSETS) {
        return Err(EsiError::Auth("нет права esi-assets.read_assets.v1 — войдите заново".into()));
    }
    let db = |r: Result<(), String>| r.map_err(EsiError::Parse);
    let req0 = esi.requests();

    let prev_snap = store.load_snapshot(char_id);
    let wallet = has(scopes, SCOPE_WALLET);
    if wallet {
        let w = esi.wallet_transactions(char_id, token)?;
        db(store.insert_wallet_tx(char_id, &w.data))?;
        // первое подключение: долистать историю (ESI хранит ~30 дней)
        if prev_snap.is_none() && w.data.len() >= WALLET_PAGE {
            let mut min_id = w.data.iter().map(|t| t.transaction_id).min().unwrap_or(0);
            for _ in 1..WALLET_MAX_PAGES {
                if min_id <= 1 {
                    break;
                }
                let page = esi.wallet_transactions_from(char_id, token, Some(min_id - 1))?.data;
                let next = page.iter().map(|t| t.transaction_id).filter(|id| *id < min_id).min();
                db(store.insert_wallet_tx(char_id, &page))?;
                match next {
                    Some(n) if page.len() >= WALLET_PAGE => min_id = n,
                    _ => break,
                }
            }
        }
    }
    let a = esi.assets(char_id, token)?;
    let taken = a.last_modified.or(a.expires.map(|e| e - Duration::hours(1))).unwrap_or(now).min(now);
    let next_due = a.expires.unwrap_or(now + Duration::hours(1)).max(now + Duration::seconds(60));
    let (mut cur, cur_single) = AssetSnapshot::from_assets(&a.data, &iso(taken));

    let mut result = SyncResult { next_due, events: 0, lost_runs: 0, baseline: false, history: 0, requests: 0, fits: 0 };
    match prev_snap {
        None => {
            let stock = sync_stock(esi, store, prices, char_id, &cur)?;
            result.history = import_history(esi, store, char_id, &cur, wallet, &stock)?;
            db(store.save_snapshot(char_id, &cur))?;
            result.fits = crate::fit::backfill_fits(esi, store, char_id, now).unwrap_or(0);
            db(store.consume_tx(char_id, &cur.taken_at))?;
            result.baseline = true;
        }
        Some(prev) if cur.taken_at <= prev.taken_at => {
            // тот же кэш ESI; склад — если его ещё не считали (база до обновления) или справочник не докачан
            resume_reference(esi, store, prices, char_id, &prev, wallet)?;
        }
        Some(prev) => {
            let txs = store.unconsumed_tx(char_id, &cur.taken_at);
            let mut ids: BTreeSet<i32> = txs.iter().map(|t| t.type_id).collect();
            for t in prev.counts.keys().chain(cur.counts.keys()) {
                if prev.counts.get(t) != cur.counts.get(t) {
                    ids.insert(*t);
                }
            }
            for (item, t) in &cur_single {
                if !prev.singletons.contains(item) {
                    ids.insert(*t);
                }
            }
            let types = resolve_types(esi, store, &ids)?;
            let class = |t: i32| types.get(&t).map(classify).unwrap_or(LootClass::Other);
            let since = iso(taken - Duration::days(PURCHASE_LOOKBACK_DAYS));
            let last_buy = store.last_buy_prices(char_id, &since);
            let (pending, escrow) = diff(&prev, &cur, &cur_single, &txs, &class, &last_buy);

            let need: BTreeSet<i32> = pending
                .iter()
                .filter(|p| p.price.is_none() && p.kind != EventKind::Mutated)
                .map(|p| p.type_id)
                .collect();
            let day = cur.taken_at[..10].to_string();
            let market = store.cached_prices(prices, &day, &need.into_iter().collect::<Vec<_>>())?;
            let priced: Vec<(Pending, Option<Price>)> = pending
                .into_iter()
                .map(|p| {
                    let price = if p.kind == EventKind::Mutated { None } else { p.price.or_else(|| market.get(&p.type_id).copied()) };
                    (p, price)
                })
                .collect();
            result.events = priced.len();
            cur.escrow = escrow;
            db(store.insert_loot_events(char_id, &priced))?;
            // сожжённые филаменты → тир забегов, начавшихся между снимками
            let burned: Vec<crate::tier_store::BurnKind> = priced
                .iter()
                .filter(|(p, _)| p.kind == EventKind::Burn)
                .filter_map(|(p, _)| crate::tier_store::BurnKind::from_name(&types.get(&p.type_id)?.name, p.qty))
                .collect();
            if !burned.is_empty() {
                db(store.save_filament_window(char_id, &prev.taken_at, &cur.taken_at, &burned))?;
            }
            db(store.save_snapshot(char_id, &cur))?;
            db(store.consume_tx(char_id, &cur.taken_at))?;
            // лут/расходы окна → забегам персонажа
            db(store.save_asset_window(char_id, &prev.taken_at, &cur.taken_at))?;
            db(store.recompute_run_loot(char_id).map(|_| ()))?;
            sync_stock(esi, store, prices, char_id, &cur)?;
            resume_history(esi, store, char_id, &cur, wallet)?;
            // фит забегам, у которых при входе корабля в снимке не было (ошибка — не повод ронять синхронизацию)
            result.fits = crate::fit::backfill_fits(esi, store, char_id, now).unwrap_or(0);
        }
    }

    if has(scopes, SCOPE_KILLMAILS) {
        result.lost_runs = sync_killmails(esi, store, char_id, token)?;
    }
    result.requests = esi.requests() - req0;
    Ok(result)
}

/// Оценить склад по снимку и сохранить.
fn sync_stock(esi: &Esi, store: &Store, prices: &dyn PriceSource, char_id: u64, snap: &AssetSnapshot) -> Result<Stock, EsiError> {
    let ids: BTreeSet<i32> = snap.counts.iter().filter(|(_, n)| **n > 0).map(|(t, _)| *t).collect();
    let types = resolve_types_limited(esi, store, &ids, STOCK_RESOLVE_LIMIT)?;
    let loot: Vec<i32> = types
        .values()
        .filter(|t| matches!(classify(t), LootClass::Loot | LootClass::Mutaplasmid))
        .map(|t| t.type_id)
        .collect();
    let day = snap.taken_at.get(..10).unwrap_or("").to_string();
    let market = store.cached_prices(prices, &day, &loot)?;
    let stock = stock_of(snap, &types, &market);
    store.save_stock(char_id, &stock).map_err(EsiError::Parse)?;
    Ok(stock)
}

/// Точка отсчёта: сделки до неё → события «по истории продаж». Возвращает, сколько событий добавлено.
/// История не заходит за самую раннюю точку отсчёта персонажа (повторное подключение) и
/// не дублируется (одна сделка — одно событие).
fn import_history(esi: &Esi, store: &Store, char_id: u64, snap: &AssetSnapshot, wallet: bool, stock: &Stock) -> Result<usize, EsiError> {
    let old = store.history_info(char_id);
    let cutoff = match &old {
        Some(h) if h.baseline_at < snap.taken_at => h.baseline_at.clone(),
        _ => snap.taken_at.clone(),
    };
    let txs = if wallet { store.wallet_tx_until(char_id, &cutoff) } else { vec![] };
    let ids: BTreeSet<i32> = txs.iter().map(|t| t.type_id).collect();
    let types = resolve_types_limited(esi, store, &ids, HISTORY_RESOLVE_LIMIT)?;
    // тип ещё не в справочнике (не уложился в лимит) — событие не заводим: его сделки
    // дойдут в следующей синхронизации (см. resume_reference), события не дублируются
    let txs: Vec<_> = txs.into_iter().filter(|t| types.contains_key(&t.type_id)).collect();
    let class = |t: i32| types.get(&t).map(classify).unwrap_or(LootClass::Other);
    let events = history_events(&txs, &class, &snap.counts);
    let added = store.insert_history_events(char_id, &events).map_err(EsiError::Parse)?;
    let from = txs.first().map(|t| t.date.clone());
    let days = match (from.as_deref().and_then(parse_iso), parse_iso(&cutoff)) {
        (Some(a), Some(b)) => ((b - a).num_minutes().max(0) + 24 * 60 - 1) / (24 * 60),
        _ => 0,
    };
    let info = HistoryInfo {
        baseline_at: cutoff,
        deals: txs.len() as u32,
        events: old.as_ref().map_or(0, |h| h.events) + added as u32,
        days: days.max(i64::from(from.is_some())) as u32,
        from,
        stock_isk: old.as_ref().map_or(stock.isk, |h| h.stock_isk),
        stock_items: old.as_ref().map_or_else(|| stock.items.clone(), |h| h.stock_items.clone()),
    };
    store.save_history_info(char_id, &info).map_err(EsiError::Parse)?;
    Ok(added)
}

/// Есть ли среди типов такие, которых нет в справочнике.
fn unresolved(store: &Store, ids: &BTreeSet<i32>) -> bool {
    ids.iter().any(|id| store.type_row(*id).is_none())
}

/// Докачать справочник, не уложившийся в лимит первой синхронизации: история кошелька до точки
/// отсчёта и склад. Каждый вызов — не больше [`HISTORY_RESOLVE_LIMIT`] + [`STOCK_RESOLVE_LIMIT`]
/// запросов деталей; когда всё известно — ни одного запроса.
fn resume_reference(esi: &Esi, store: &Store, prices: &dyn PriceSource, char_id: u64, snap: &AssetSnapshot, wallet: bool) -> Result<(), EsiError> {
    resume_history(esi, store, char_id, snap, wallet)?;
    let ids: BTreeSet<i32> = snap.counts.iter().filter(|(_, n)| **n > 0).map(|(t, _)| *t).collect();
    if store.stock(char_id).is_none() || unresolved(store, &ids) {
        sync_stock(esi, store, prices, char_id, snap)?;
    }
    Ok(())
}

/// История кошелька до точки отсчёта, типы которой не уложились в лимит, — следующая порция.
fn resume_history(esi: &Esi, store: &Store, char_id: u64, snap: &AssetSnapshot, wallet: bool) -> Result<(), EsiError> {
    if wallet {
        if let Some(h) = store.history_info(char_id) {
            let ids: BTreeSet<i32> = store.wallet_tx_until(char_id, &h.baseline_at).iter().map(|t| t.type_id).collect();
            if unresolved(store, &ids) {
                let stock = store.stock(char_id).unwrap_or_default();
                import_history(esi, store, char_id, snap, wallet, &stock)?;
            }
        }
    }
    Ok(())
}

/// Подтянуть свежие killmail-ы; если персонаж — жертва во время забега, забег помечается `lost`.
/// Детали запрашиваются только для ещё не сохранённых `killmail_id`.
fn sync_killmails(esi: &Esi, store: &Store, char_id: u64, token: &str) -> Result<usize, EsiError> {
    let mut lost = 0;
    for r in esi.recent_killmails(char_id, token)? {
        if store.killmail_known(r.killmail_id) {
            continue;
        }
        let km = esi.killmail(r.killmail_id, &r.killmail_hash)?;
        let Some(t) = parse_esi_time(&km.killmail_time) else { continue };
        let victim = km.victim.character_id == Some(char_id);
        store.save_killmail(km.killmail_id, char_id, &iso(t), victim).map_err(EsiError::Parse)?;
        if victim && store.mark_run_lost(char_id, t) {
            lost += 1;
        }
    }
    Ok(lost)
}

/// Корабль, в котором сейчас персонаж: (type_id, название).
pub fn current_ship(esi: &Esi, store: &Store, char_id: u64, token: &str) -> Result<(i32, String), EsiError> {
    let s = esi.ship(char_id, token)?;
    let types = resolve_types(esi, store, &BTreeSet::from([s.ship_type_id]))?;
    let name = types.get(&s.ship_type_id).map(|t| t.name.clone()).unwrap_or_else(|| format!("#{}", s.ship_type_id));
    Ok((s.ship_type_id, name))
}

/// Корабль, в котором сейчас персонаж: (type_id, название, item_id).
pub fn current_ship_item(esi: &Esi, store: &Store, char_id: u64, token: &str) -> Result<(i32, String, Option<u64>), EsiError> {
    let s = esi.ship(char_id, token)?;
    let types = resolve_types(esi, store, &BTreeSet::from([s.ship_type_id]))?;
    let name = types.get(&s.ship_type_id).map(|t| t.name.clone()).unwrap_or_else(|| format!("#{}", s.ship_type_id));
    Ok((s.ship_type_id, name, s.ship_item_id))
}

/// Сохранённые фиты персонажа с названиями модулей.
pub fn fittings(esi: &Esi, store: &Store, char_id: u64, token: &str) -> Result<Vec<Fitting>, EsiError> {
    let fits = esi.fittings(char_id, token)?;
    let ids: BTreeSet<i32> = fits.iter().flat_map(|f| std::iter::once(f.ship_type_id).chain(f.items.iter().map(|i| i.type_id))).collect();
    let types = resolve_types(esi, store, &ids)?;
    let name = |t: i32| types.get(&t).map(|r| r.name.clone()).unwrap_or_else(|| format!("#{t}"));
    let mut out: Vec<Fitting> = fits
        .into_iter()
        .map(|f| Fitting {
            fitting_id: f.fitting_id,
            name: f.name,
            description: f.description,
            ship_type_id: f.ship_type_id,
            ship_name: name(f.ship_type_id),
            items: f
                .items
                .into_iter()
                .map(|i| FitItem { type_id: i.type_id, name: name(i.type_id), flag: i.flag, quantity: i.quantity })
                .collect(),
        })
        .collect();
    out.sort_by(|a, b| a.ship_name.cmp(&b.ship_name).then(a.name.cmp(&b.name)));
    Ok(out)
}

#[cfg(test)]
mod name_filter_tests {
    use super::plausible_type_name as ok;

    #[test]
    fn item_names_pass_secrets_do_not() {
        for n in ["Nanite Repair Paste", "Agency 'Hardshell' TB5 Dose II", "Zero-Point Condensate", "Tritanium", "PLEX",
            "Триглавская база данных исследований", "Хаотичная электрическая нить", "Crystalline Isogen-10", "Gila"] {
            assert!(ok(n), "{n}");
        }
        for n in ["hunter2", "Passw0rd", "pAssword", "user@example.com", "https://example.com/x", "a=b; c", "12345",
            "ghp_AbCdEf123", "x"] {
            assert!(!ok(n), "{n}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(at: &str, counts: &[(i32, i64)], single: &[u64]) -> AssetSnapshot {
        AssetSnapshot {
            taken_at: at.into(),
            counts: counts.iter().copied().collect(),
            singletons: single.iter().copied().collect(),
            ..Default::default()
        }
    }

    fn tx(id: u64, type_id: i32, qty: i64, price: f64, buy: bool) -> WalletTx {
        WalletTx { transaction_id: id, date: "2026-12-05T10:30:00Z".into(), type_id, quantity: qty, unit_price: price, is_buy: buy }
    }

    const TSD: i32 = 48121;
    const FIL: i32 = 47762;
    const MUTA: i32 = 47408;
    const MOD: i32 = 47702;
    const JUNK: i32 = 34;

    fn class(t: i32) -> LootClass {
        match t {
            TSD => LootClass::Loot,
            FIL => LootClass::Filament,
            MUTA => LootClass::Mutaplasmid,
            MOD => LootClass::Mutated,
            _ => LootClass::Other,
        }
    }

    fn kinds(v: &[Pending]) -> Vec<(EventKind, i32, i64)> {
        v.iter().map(|p| (p.kind, p.type_id, p.qty)).collect()
    }

    #[test]
    fn classify_by_group_and_name() {
        let t = |name: &str, group: &str, cat| TypeRow { type_id: 1, name: name.into(), group_id: 1, group_name: group.into(), category_id: cat };
        assert_eq!(classify(&t("Triglavian Survey Database", "Triglavian Data", 17)), LootClass::Loot);
        assert_eq!(classify(&t("Calm Electrical Filament", "Abyssal Filaments", 17)), LootClass::Filament);
        assert_eq!(classify(&t("Decayed Stasis Webifier Mutaplasmid", "Mutaplasmids", 17)), LootClass::Mutaplasmid);
        assert_eq!(classify(&t("Damavik Blueprint", "Frigate Blueprint", 9)), LootClass::Loot);
        assert_eq!(classify(&t("Rifter Blueprint", "Frigate Blueprint", 9)), LootClass::Other);
        assert_eq!(classify(&t("Abyssal Stasis Webifier", "Stasis Web", 7)), LootClass::Mutated);
        assert_eq!(classify(&t("Tritanium", "Mineral", 4)), LootClass::Other);
    }

    #[test]
    fn drop_burn_and_junk() {
        let prev = snap("2026-12-05T10:00:00", &[(FIL, 10), (JUNK, 1000)], &[]);
        let cur = snap("2026-12-05T11:00:00", &[(FIL, 7), (TSD, 25), (JUNK, 5)], &[]);
        let txs = vec![tx(1, JUNK, 995, 4.0, false)];
        let (ev, esc) = diff(&prev, &cur, &BTreeMap::new(), &txs, &class, &HashMap::from([(FIL, 2_000_000.0)]));
        assert_eq!(kinds(&ev), vec![(EventKind::Burn, FIL, 3), (EventKind::Drop, TSD, 25)]);
        assert_eq!(ev[0].price, Some(Price { unit: 2_000_000.0, source: "purchase" }));
        assert!(esc.is_empty());
    }

    #[test]
    fn bought_is_not_income_and_bought_then_burned_is_burn() {
        // купил 5 филаментов, 2 сжёг; купил 3 TSD (не доход)
        let prev = snap("2026-12-05T10:00:00", &[], &[]);
        let cur = snap("2026-12-05T11:00:00", &[(FIL, 3), (TSD, 3)], &[]);
        let txs = vec![tx(1, FIL, 5, 1.0, true), tx(2, TSD, 3, 100_000.0, true)];
        let (ev, _) = diff(&prev, &cur, &BTreeMap::new(), &txs, &class, &HashMap::new());
        assert_eq!(kinds(&ev), vec![(EventKind::Burn, FIL, 2)]);
    }

    #[test]
    fn dropped_and_sold_between_snapshots_uses_sale_price() {
        let prev = snap("2026-12-05T10:00:00", &[(TSD, 0)], &[]);
        let cur = snap("2026-12-05T11:00:00", &[(TSD, 4)], &[]);
        let txs = vec![tx(1, TSD, 6, 110_000.0, false)];
        let (ev, _) = diff(&prev, &cur, &BTreeMap::new(), &txs, &class, &HashMap::new());
        assert_eq!(kinds(&ev), vec![(EventKind::Sold, TSD, 6), (EventKind::Drop, TSD, 4)]);
        assert_eq!(ev[0].price.unwrap().unit, 110_000.0);
    }

    #[test]
    fn sell_order_is_not_counted_twice() {
        // 10 TSD ушли на ордер (резерв), потом 6 продались, 4 вернулись (ордер снят)
        let s0 = snap("2026-12-05T10:00:00", &[(TSD, 10)], &[]);
        let s1 = snap("2026-12-05T11:00:00", &[], &[]);
        let (ev, esc) = diff(&s0, &s1, &BTreeMap::new(), &[], &class, &HashMap::new());
        assert!(ev.is_empty());
        assert_eq!(esc[&TSD][0].0, 10);
        let mut s1 = s1;
        s1.escrow = esc;
        let s2 = snap("2026-12-05T12:00:00", &[(TSD, 4)], &[]);
        let (ev, esc) = diff(&s1, &s2, &BTreeMap::new(), &[tx(5, TSD, 6, 1.0, false)], &class, &HashMap::new());
        assert!(ev.is_empty(), "{ev:?}");
        assert!(esc.is_empty());
    }

    #[test]
    fn mutaplasmid_used_on_module_is_not_a_drop() {
        let prev = snap("2026-12-05T10:00:00", &[(MUTA, 3)], &[1]);
        let cur = snap("2026-12-05T11:00:00", &[(MUTA, 2), (MOD, 3)], &[1, 2, 3, 4]);
        let single = BTreeMap::from([(1, JUNK), (2, MOD), (3, MOD), (4, MOD)]);
        let (ev, esc) = diff(&prev, &cur, &single, &[], &class, &HashMap::new());
        // одна мутаплазмида ушла на мутацию, ещё два модуля — «выпали»
        assert_eq!(kinds(&ev), vec![(EventKind::Mutated, MOD, 2)]);
        assert!(esc.is_empty());
    }
}
