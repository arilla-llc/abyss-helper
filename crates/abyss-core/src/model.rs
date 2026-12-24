//! Типы данных, которые уходят в интерфейс (см. SPEC.md).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub now: String,
    pub chars: Vec<CharLive>,
    pub today: DayStats,
    pub logs_dir: Option<String>,
    pub logs_ok: bool,
    /// Синхронизация ESI (заполняет оболочка): последняя/следующая; `None` — ESI не подключён.
    #[serde(default)]
    pub esi_sync: Option<EsiSyncInfo>,
    /// Вопросы оверлея после забега: делить ли лут группы, сколько человек делили лут.
    #[serde(default)]
    pub asks: Vec<Ask>,
    /// «Поделиться забегом?» (заполняет оболочка: обмен включён, режим `ask`).
    #[serde(default)]
    pub share_ask: Option<ShareAsk>,
}

/// Вопрос оверлея после забега.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Ask {
    /// `group_split` — забег несколькими своими окнами: делить ли лут поровну;
    /// `party_size` — похоже, был в группе с другими игроками: сколько человек делили лут.
    pub kind: String,
    /// Ключ ответа: `group_id` группы или id забега.
    pub key: String,
    pub run_ids: Vec<String>,
    /// Свои персонажи забега/группы.
    pub chars: Vec<String>,
    /// Кого видно из других игроков (ремонт/флот); пусто — только факт флота.
    pub others: Vec<String>,
    /// Своих окон в группе.
    pub n: u32,
    pub ended_at: String,
}

/// Когда была и будет синхронизация ESI (по всем персонажам).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct EsiSyncInfo {
    /// UTC ISO последней успешной синхронизации.
    pub last_sync: Option<String>,
    /// UTC ISO, раньше которого ESI отдаст тот же кэш ассетов (ближайшая по персонажам).
    pub next_sync: Option<String>,
}

/// Копии трюма (Ctrl+C) персонажа — для подсказок в оверлее.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CargoStatus {
    /// UTC ISO последней копии трюма; `None` — копий не было.
    pub last_copy_at: Option<String>,
    /// Что подсказать: `before` — «перед заходом скопируй трюм», `after` — «скопируй трюм, чтобы
    /// посчитать лут забега», `null` — трюм запомнен.
    pub need: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharLive {
    pub char_id: u64,
    pub name: String,
    pub system: Option<String>,
    pub run: Option<LiveRun>,
    pub last_run: Option<RunSummary>,
    /// Копии трюма (буфер обмена) — подсказки «до входа / после выхода».
    #[serde(default)]
    pub cargo: Option<CargoStatus>,
    /// «Готов к заходу?» (не в абиссе): копия трюма, филамент, фит, хватит ли зарядов.
    #[serde(default)]
    pub ready: Option<Readiness>,
    /// Бой «сейчас» для подписей миниатюр мультибокса (журнал за последние секунды, в абиссе и вне его);
    /// `None` — боя не было 20 с.
    #[serde(default)]
    pub combat: Option<crate::multibox::CharCombat>,
}

/// Расходник, потраченный за забег (по паре копий трюма; только статистика, не профит).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Consumable {
    pub type_id: i32,
    pub name: String,
    /// `charge` (категория 8: заряды, ракеты, кап-бустеры, скрипты) | `paste` | `booster`.
    pub kind: String,
    pub qty: i64,
}

/// Расход расходника за забег по группе забегов (корабль или фит, тир).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct UseStat {
    pub ship_type_id: Option<i32>,
    pub ship: String,
    /// `None` — по кораблю (все фиты).
    pub fit_hash: Option<String>,
    pub tier: Option<u8>,
    pub type_id: i32,
    pub name: String,
    pub kind: String,
    /// Забегов с парой копий трюма в группе.
    pub runs: u32,
    pub avg: f64,
    pub max: i64,
    pub p90: f64,
}

/// Хватит ли расходника на следующий забег.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SupplyCheck {
    pub type_id: i32,
    pub name: String,
    pub kind: String,
    /// `ok` | `short` (может не хватить) | `few` (мало данных) | `unknown` (не знаем, сколько в трюме).
    pub status: String,
    pub runs: u32,
    pub avg: f64,
    pub max: i64,
    pub p90: f64,
    /// Нужно в трюме: максимум (или p90 × 1.1 при ≥ 5 забегах) минус заряженное в оружие.
    pub need: i64,
    /// В трюме сейчас; `None` — неизвестно.
    pub have: Option<i64>,
    /// Заряжено в оружие по фиту; `None` — неизвестно (не вычитали).
    pub loaded: Option<i64>,
}

/// Чек-лист «Готов к заходу?» персонажа между забегами.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Readiness {
    /// UTC ISO последней копии трюма.
    pub cargo_copy_at: Option<String>,
    /// Копия трюма после последнего забега есть.
    pub cargo_ok: bool,
    /// «Сейчас жгу»: «Chaotic Electrical»; `None` — не выбран.
    pub filament: Option<String>,
    /// Сколько таких филаментов: по копии трюма (`copy`) или по ассетам ESI (`esi`, на `filament_at`).
    pub filament_qty: Option<i64>,
    pub filament_src: Option<String>,
    pub filament_at: Option<String>,
    /// Корабль и фит последнего забега.
    pub ship_type_id: Option<i32>,
    pub ship_name: Option<String>,
    pub fit_hash: Option<String>,
    /// Тир для статистики расхода: «сейчас жгу», иначе тир последнего забега.
    pub tier: Option<u8>,
    /// Расходники (по статистике фита/корабля и тира): по убыванию важности.
    pub supplies: Vec<SupplyCheck>,
    /// Забегов с парой копий для статистики (меньше 3 — «мало данных»).
    pub supply_runs: u32,
    /// Откуда «в трюме сейчас»: `copy` — копия трюма, `esi` — ассеты корабля (на `supply_at`).
    pub supply_src: Option<String>,
    pub supply_at: Option<String>,
    /// Самое критичное «может не хватить».
    pub warning: Option<SupplyCheck>,
    /// По какой группе забегов считается статистика расхода: `fit` / `ship` / `any_ship` (любой корабль
    /// этого тира) / `any` (все забеги с копиями); `None` — забегов с копиями нет.
    #[serde(default)]
    pub supply_group: Option<String>,
    /// Подпись группы: «фит A3F2», «Gila», «любой корабль · T5», «все забеги».
    #[serde(default)]
    pub supply_group_label: Option<String>,
    /// Диагностика: забегов персонажа за 7 дней и сколько из них с парой копий трюма (есть расход).
    #[serde(default)]
    pub runs_7d: u32,
    #[serde(default)]
    pub copy_runs_7d: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EnemyLive {
    pub name: String,
    pub family: String,
    pub hits_out: u32,
    pub hits_in: u32,
    /// Наш урон по нему / его урон по нам (журнал). У забегов до этой версии — 0.
    #[serde(default)]
    pub dmg_out: u64,
    #[serde(default)]
    pub dmg_in: u64,
    /// Нейтрализовано нашего конденсатора, ГДж (журнал).
    #[serde(default)]
    pub neut_gj: u64,
    /// Попыток варп-глушения по нам (журнал).
    #[serde(default)]
    pub scrams: u32,
    /// Способности по справочнику (`npc_ref.rs`): `web`, `paint`, … — заполняется при выдаче.
    #[serde(default)]
    pub abilities: Vec<String>,
}

/// Моб в строке угрозы комнаты.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThreatMob {
    pub name: String,
    /// Сколько таких кораблей (журнал не различает корабли одного типа — пока всегда `None`).
    #[serde(default)]
    pub count: Option<u32>,
    /// Нейт — ГДж за комнату; скрам — попыток; урон — HP за комнату. `None` — по справочнику.
    #[serde(default)]
    pub amount: Option<f64>,
}

/// «Кто что делает» в комнате.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoomThreat {
    /// `neut` | `scram` | `web` | `paint` | `ecm` | `damp` | `td` | `rep` | `dps` (см. `npc_ref.rs`).
    pub kind: String,
    /// `log` — видно в журнале (факт); `ref` — по справочнику (журнал этого не пишет / ещё не было); `maybe` — врага ещё
    /// не видели, но в похожих комнатах он бывает (`rooms_ref.rs`, только в идущем забеге).
    pub source: String,
    pub mobs: Vec<ThreatMob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveRun {
    pub id: String,
    pub started_at: String,
    pub elapsed_s: i64,
    pub left_s: i64,
    pub room: u32,
    pub room_elapsed_s: i64,
    pub spawn: Option<String>,
    pub spawn_avg_s: Option<f64>,
    /// Обычная длительность текущей комнаты (среднее по истории тира/спавна) — не растёт, если комната затянулась.
    #[serde(default)]
    pub room_avg_s: Option<f64>,
    /// Запас на выходе: сколько останется от 20:00 при выходе по прогнозу (может быть < 0).
    pub predicted_left_s: Option<f64>,
    /// Через сколько секунд от «сейчас» ожидается выход.
    pub exit_in_s: Option<f64>,
    /// Секунды от входа, когда началась каждая комната (первая — 0).
    pub room_starts_s: Vec<i64>,
    /// Ожидаемая длительность текущей комнаты целиком и следующих (по истории тира/спавна).
    pub room_plan_s: Vec<f64>,
    /// Сколько комнат в этом абиссе: 3, или 1 для однокомнатного (Лешаки).
    pub rooms_total: u32,
    pub verdict: String,
    pub weather: Option<String>,
    pub weather_level: Option<u8>,
    pub dmg_out: u64,
    pub dmg_in: u64,
    pub enemies: Vec<EnemyLive>,
    /// Угрозы текущей комнаты по приоритету (скрам > сетка > нейт > ECM/дампы > пейнтер > ремонт > урон):
    /// из журнала и по справочнику.
    #[serde(default)]
    pub room_threats: Vec<RoomThreat>,
    /// Тир 0–6 (см. `tiers.rs`); `None` — неизвестен.
    pub tier: Option<u8>,
    /// `manual` | `overmind` | `recent` (тир последнего забега персонажа за 2 часа — «вероятно»).
    pub tier_source: Option<String>,
    /// «Chaotic Electrical» — если известен филамент.
    pub filament: Option<String>,
    /// Быстрый выбор филамента в первые секунды забега: текущий, недавние, из ассетов (ESI).
    pub filament_choices: Vec<FilamentChoice>,
    /// Корабль на входе (ESI) и его фит — см. [`RunSummary`].
    #[serde(default)]
    pub ship_type_id: Option<i32>,
    #[serde(default)]
    pub ship_name: Option<String>,
    #[serde(default)]
    pub ship_item_id: Option<u64>,
    #[serde(default)]
    pub fit_hash: Option<String>,
    #[serde(default)]
    pub fit_stale: bool,
    /// Система перед входом (Local) — для объединения окон в группу.
    #[serde(default)]
    pub entry_system: Option<String>,
    /// Групповой забег своими окнами: id забега, начавшегося первым; `None` — один.
    #[serde(default)]
    pub group_id: Option<String>,
    /// Признаки группы с другими игроками (ремонт, флот).
    #[serde(default)]
    pub party: Option<Party>,
}

/// Признаки того, что забег шёл в группе с другими игроками (их логов у нас нет), и ответ пользователя.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Party {
    /// Пилоты-игроки (не наши персонажи): ремонт/перекачка от них или им, скрам по ним, чат флота.
    #[serde(default)]
    pub others: Vec<String>,
    /// Откуда известно: `rep` (журнал боя), `fleet_chat` (чат флота), `esi_fleet` (ESI: персонаж во флоте).
    #[serde(default)]
    pub sources: Vec<String>,
    /// ESI: роль во флоте (`fleet_commander`, `squad_member`, …).
    #[serde(default)]
    pub fleet_role: Option<String>,
    /// ESI: участников флота (только если персонаж — командир флота).
    #[serde(default)]
    pub fleet_size: Option<u32>,
    /// Ответ «сколько человек делили лут» (вместе с пользователем); `None` — не спрашивали / не ответил.
    /// Всегда 1..=[`MAX_PARTY`]: значения больше из старых данных при чтении приводятся к [`MAX_PARTY`].
    #[serde(default, deserialize_with = "de_party_size")]
    pub size: Option<u32>,
}

/// Больше кораблей в один абисс не входит: фрегаты — до 3, эсминцы — до 2, крейсер — 1.
pub const MAX_PARTY: u32 = 3;

/// «Сколько делили» в допустимых пределах (1..=[`MAX_PARTY`]).
pub fn clamp_party(n: u32) -> u32 {
    n.clamp(1, MAX_PARTY)
}

fn de_party_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    Ok(Option::<u32>::deserialize(d)?.map(clamp_party))
}

impl Party {
    pub fn add_other(&mut self, name: &str) {
        if !name.is_empty() && !self.others.iter().any(|x| x == name) {
            self.others.push(name.to_string());
        }
    }
    pub fn add_source(&mut self, s: &str) {
        if !self.sources.iter().any(|x| x == s) {
            self.sources.push(s.to_string());
        }
    }
    /// Похоже на группу с другими игроками (при `own` своих окнах в забеге).
    pub fn likely_group(&self, own: u32) -> bool {
        !self.others.is_empty() || self.fleet_size.is_some_and(|n| n > own) || (self.fleet_size.is_none() && own <= 1 && !self.sources.is_empty())
    }
    /// Слить признаки (ответ пользователя `size` — из `self`, если есть).
    pub fn merge(&mut self, o: &Party) {
        for n in &o.others {
            self.add_other(n);
        }
        for s in &o.sources {
            self.add_source(s);
        }
        self.fleet_role = self.fleet_role.take().or(o.fleet_role.clone());
        self.fleet_size = self.fleet_size.or(o.fleet_size);
        self.size = self.size.or(o.size);
    }
}

/// Групповой забег своими окнами (заполняется при выдаче).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct RunGroup {
    pub id: String,
    /// Забеги группы (по времени входа) и их персонажи.
    pub run_ids: Vec<String>,
    pub chars: Vec<String>,
    /// Время группы: от первого входа до последнего выхода.
    pub started_at: String,
    pub duration_s: i64,
    /// `split` — лут общий, делится поровну; `own` — у каждого свой; `None` — не выбрано (как `own`).
    pub split: Option<String>,
    /// Итог группы (сумма лута персонажей группы − филаменты) — по окнам, у которых лут известен.
    pub isk_net: Option<f64>,
    /// Сколько окон группы учтено в `isk_net` (лут известен, не «ждём синхронизацию»).
    #[serde(default)]
    pub loot_known: u32,
    /// Из чего сложился `isk_net` (те же учтённые окна): лут, филаменты, расходники группы — для сводной
    /// строки оверлея «Лут группы +X · итог +Y». Только для показа, в пакет обмена не входит.
    #[serde(default)]
    pub isk_loot: f64,
    #[serde(default)]
    pub isk_burned: f64,
    #[serde(default)]
    pub isk_supplies: f64,
    /// Окна группы без данных о луте и почему — итог группы без них неполный.
    #[serde(default)]
    pub missing: Vec<GroupLootGap>,
    /// `split`: доля каждого окна = итог группы / окон (× доля пользователя, если делили и с другими игроками).
    /// Есть у каждого участника, даже если у него самого данных о луте нет.
    #[serde(default)]
    pub per_pilot: Option<f64>,
    /// Во флоте были чужие игроки (не свои окна группы) — тогда спрашиваем «сколько человек делили лут».
    #[serde(default)]
    pub outsiders: bool,
}

/// Окно группы без данных о луте.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GroupLootGap {
    pub run_id: String,
    pub char_name: String,
    /// `pending` — ждём синхронизацию ESI; `no_esi` — нет копии трюма, ESI персонажа не подключён;
    /// `before_esi` — забег до подключения ESI, копии трюма нет; `no_copy` — нет копии трюма.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FilamentChoice {
    pub tier: u8,
    pub weather: String,
    /// «Chaotic Electrical»
    pub label: String,
    /// Это текущий выбор («сейчас жгу») или уже закреплён за забегом.
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomSummary {
    pub idx: u32,
    pub started_at: String,
    pub duration_s: i64,
    pub spawn: String,
    pub enemies: Vec<String>,
    pub dmg_out: u64,
    pub dmg_in: u64,
    /// Враги комнаты по именам: семья и попадания (наши / по нам). У забегов до этой версии — пусто
    /// (при выдаче заполняется по `enemies` с нулевыми попаданиями).
    #[serde(default)]
    pub enemy_stats: Vec<EnemyLive>,
    /// Угрозы комнаты из журнала (нейт, скрам, урон) — для статистики.
    #[serde(default)]
    pub threats: Vec<RoomThreat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub char_id: u64,
    pub char_name: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_s: i64,
    pub status: String,
    pub weather: Option<String>,
    pub weather_level: Option<u8>,
    pub rooms: Vec<RoomSummary>,
    pub dmg_out: u64,
    pub dmg_in: u64,
    pub loot_isk: Option<f64>,
    /// Корабль на входе в абисс (ESI `/characters/{id}/ship/`); `None` — ESI не подключён.
    #[serde(default)]
    pub ship_type_id: Option<i32>,
    #[serde(default)]
    pub ship_name: Option<String>,
    /// Тир 0–6 (см. `tiers.rs`); `None` — неизвестен.
    #[serde(default)]
    pub tier: Option<u8>,
    /// Источник тира: `cargo` | `esi` | `overmind` | `manual` (по убыванию достоверности, см. `tiers.rs`).
    #[serde(default)]
    pub tier_source: Option<String>,
    /// Филамент без слова Filament: «Chaotic Electrical»; `None` — неизвестен (тир по Овермайнду).
    #[serde(default)]
    pub filament: Option<String>,
    /// ESI: за окно сожжено несколько видов, и забег однозначно не определился — варианты
    /// («Chaotic Electrical», …) для выбора одним кликом.
    #[serde(default)]
    pub filament_candidates: Vec<String>,
    /// Погода по логам (как есть, до подстановки типа из филамента).
    #[serde(default)]
    pub log_weather: Option<String>,
    #[serde(default)]
    pub log_weather_level: Option<u8>,
    /// item_id корабля (ESI `/ship/`) — по нему фит досохраняется после синхронизации ассетов.
    #[serde(default)]
    pub ship_item_id: Option<u64>,
    /// Фит на входе (таблица `fits`, команда `get_fit`); `None` — не снят.
    #[serde(default)]
    pub fit_hash: Option<String>,
    /// Фит не снят или снят по снимку ассетов старше 6 ч — уточнится при следующей синхронизации.
    #[serde(default)]
    pub fit_stale: bool,
    /// Лут и расходы забега (ESI / буфер обмена); `None` — нет данных (до подключения ESI).
    #[serde(default)]
    pub loot: Option<RunLoot>,
    /// Система перед входом (Local).
    #[serde(default)]
    pub entry_system: Option<String>,
    /// Групповой забег своими окнами (старт в пределах 90 с, из одной системы): id первого забега группы.
    #[serde(default)]
    pub group_id: Option<String>,
    /// Лут группы своих окон: `split` — общий, делится поровну; `own` — у каждого свой.
    #[serde(default)]
    pub group_split: Option<String>,
    /// Признаки группы с другими игроками и ответ «сколько делили лут».
    #[serde(default)]
    pub party: Option<Party>,
    /// Группа своих окон (при выдаче).
    #[serde(default)]
    pub group: Option<RunGroup>,
    /// Расход зарядов/расходников за забег (при выдаче; только при паре копий трюма).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumables: Option<Vec<Consumable>>,
}

impl RunSummary {
    /// Доля пользователя в луте забега/группы: свои окна / все участники (ответ «сколько делили»).
    pub fn user_share(&self, own: u32) -> f64 {
        match self.party.as_ref().and_then(|p| p.size) {
            Some(n) if n > own.max(1) => own.max(1) as f64 / n as f64,
            _ => 1.0,
        }
    }
}

/// Предмет лута забега. `qty` дробное при распределении на несколько забегов (`split`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunLootItem {
    pub type_id: i32,
    pub name: String,
    pub qty: f64,
    /// `None` — цены нет.
    pub isk: Option<f64>,
    /// Мутированный модуль (по копии трюма; цены нет).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mutated: bool,
}

/// Потраченный за забег расходник (заряды, паста, бустеры) — вычитается из итога забега.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunSupply {
    pub type_id: i32,
    pub name: String,
    /// `charge` | `paste` | `booster`.
    pub kind: String,
    pub qty: i64,
    /// По Jita; `None` — цены нет (в сумму 0).
    pub isk: Option<f64>,
}

/// Сожжённый филамент забега.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunBurn {
    pub name: String,
    pub qty: f64,
    pub isk: f64,
}

/// Лут забега и откуда он известен.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RunLoot {
    pub isk_loot: f64,
    pub isk_burned: f64,
    /// Потрачено расходников (по копиям трюма до/после), ISK.
    #[serde(default)]
    pub isk_supplies: f64,
    /// Лут − филамент − расходники.
    pub isk_net: f64,
    /// По убыванию ISK.
    pub items: Vec<RunLootItem>,
    pub burned: Vec<RunBurn>,
    /// Сожжённый филамент установлен по убыли в трюме (между копиями убыл ровно один вид), а не выбран по
    /// подсказке «сейчас жгу» / тиру забега — по нему тир забега считается достоверным (`tier_source = cargo`).
    #[serde(default)]
    pub burn_exact: bool,
    /// `exact` — единственный забег в окне между снимками ассетов; `split` — окно поделено на
    /// `runs_in_window` забегов (лут — по длительности, филаменты — по одному на забег);
    /// `clipboard` — точно по копиям трюма (Ctrl+C); `pending` — забег после последнего снимка,
    /// ждём синхронизацию ESI.
    pub attribution: String,
    /// Мутированных модулей (без цены).
    pub mutated: u32,
    /// На сколько забегов поделено окно (`split`), иначе 1.
    #[serde(default)]
    pub runs_in_window: u32,
    /// Лут пришёл в следующем снимке (забег кончился перед самым снимком).
    #[serde(default)]
    pub late: bool,
    /// UTC ISO копий трюма «до входа» и «после выхода», если были.
    #[serde(default)]
    pub copy_before: Option<String>,
    #[serde(default)]
    pub copy_after: Option<String>,
    /// У забега по копиям трюма филамент взят из ESI (в копии его не было).
    #[serde(default)]
    pub burn_esi: bool,
    /// Пара копий трюма свежая (копия «до» ≤ 15 мин до входа, «после» ≤ 5 мин после выхода, только этот
    /// забег): рост зарядов/пасты/бустеров вошёл в лут. `false` — их рост считается перезарядкой.
    #[serde(default)]
    pub fresh: bool,
    /// Лут по копиям трюма, ещё не пришедший в снимках ассетов ESI: входит в итог дня, пока ESI его не
    /// подтвердит (тогда он уже в событиях учёта и второй раз не считается).
    #[serde(default)]
    pub unconfirmed: Vec<RunLootItem>,
    #[serde(default)]
    pub unconfirmed_burned: Vec<RunBurn>,
    /// Доля пользователя (группа с другими игроками, общий лут своих окон); `None` — весь итог его.
    #[serde(default)]
    pub share: Option<f64>,
    /// Итог с учётом доли (`isk_net`, если доли нет): «ваша доля».
    #[serde(default)]
    pub isk_mine: Option<f64>,
    /// Подпись доли: «1/3», «½ группы».
    #[serde(default)]
    pub share_label: Option<String>,
    /// Расходники, потраченные за забег (убыль между копиями трюма), по Jita.
    #[serde(default)]
    pub supplies: Vec<RunSupply>,
    /// Лут по копиям трюма прежней версии: в копиях хранились только абисс-предметы, филаменты и
    /// расходники — прочий лут (чертежи, книги и т.п.) неизвестен.
    #[serde(default)]
    pub partial: bool,
}

impl RunLoot {
    pub fn totals(&mut self) {
        self.isk_loot = self.items.iter().filter_map(|i| i.isk).sum();
        self.isk_burned = self.burned.iter().map(|b| b.isk).sum();
        self.isk_supplies = self.supplies.iter().filter_map(|s| s.isk).sum();
        self.isk_net = self.isk_loot - self.isk_burned - self.isk_supplies;
        self.items.sort_by(|a, b| b.isk.unwrap_or(0.0).total_cmp(&a.isk.unwrap_or(0.0)).then(a.name.cmp(&b.name)));
    }
}

/// Фит забега: ссылка на корабль и фит (из ESI).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunFit {
    pub ship_item_id: Option<u64>,
    pub fit_hash: Option<String>,
    pub fit_stale: bool,
}

impl RunSummary {
    /// Проставить тир. Тип погоды из филамента главнее погоды из логов; сила погоды
    /// остаётся, только если тип совпал.
    pub fn apply_tier(&mut self, tier: Option<u8>, source: Option<&str>, weather: Option<&str>) {
        self.tier = tier;
        self.tier_source = tier.and(source).map(str::to_string);
        // филамент известен: трюм / ESI / ручной выбор, либо тир подтверждён журналом (Овермайнд), а погода — из выбора
        let from_filament = tier.is_some()
            && (matches!(self.tier_source.as_deref(), Some(crate::tiers::SOURCE_CARGO | crate::tiers::SOURCE_MANUAL | crate::tiers::SOURCE_ESI)) || weather.is_some());
        self.filament = match (tier, from_filament) {
            (Some(t), true) => Some(crate::tiers::filament_label(t, weather)),
            _ => None,
        };
        let (was, was_level) = (self.weather.clone(), self.weather_level);
        self.weather = self.log_weather.clone();
        self.weather_level = self.log_weather_level;
        if let (true, Some(w)) = (from_filament, weather) {
            if self.weather.as_deref() != Some(w) {
                self.weather = Some(w.to_string());
                // тип не изменился (забег без погоды из логов) — сила остаётся
                self.weather_level = was_level.filter(|_| was.as_deref() == Some(w));
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayStats {
    pub date: String,
    pub runs: u32,
    pub completed: u32,
    pub avg_s: Option<f64>,
    pub best_s: Option<i64>,
    pub total_s: i64,
    /// Доход / расход / итог за день по учёту лута (ESI). `None` — данных нет.
    pub isk_in: Option<f64>,
    pub isk_out: Option<f64>,
    pub isk_net: Option<f64>,
    /// `isk_net` / суммарное время забегов за день.
    pub isk_per_hour: Option<f64>,
    /// Из чего сложился итог дня (разбивка по клику). `None` — учёта лута нет.
    #[serde(default)]
    pub detail: Option<DayDetail>,
}

/// Разбивка «Сегодня +X ISK».
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DayDetail {
    /// Выпало по точному учёту (снимки ассетов): по Jita / по цене продажи.
    pub loot: f64,
    /// Сожжено филаментов по точному учёту.
    pub burned: f64,
    /// Оценка по истории (часть дня до подключения ESI): итог и состав.
    pub estimate: f64,
    pub estimate_sold: f64,
    pub estimate_stock: f64,
    pub estimate_burned: f64,
    /// Точный учёт дня по предметам (выпало / сожжено / мутированные).
    pub items: Vec<ProfitItem>,
    /// Итог, привязанный к забегам дня (`RunLoot`), и сколько забегов с лутом.
    pub attributed: f64,
    pub attributed_runs: u32,
    /// Точный учёт, не привязанный к забегам (контракты, окна без забегов, лишние филаменты).
    pub unattributed: f64,
    /// Забегов дня после последнего снимка ассетов — их лут появится после синхронизации.
    pub pending_runs: u32,
    /// Точка отсчёта ESI (UTC ISO), если она сегодня или позже; последний снимок ассетов.
    pub baseline_at: Option<String>,
    pub snapshot_at: Option<String>,
    /// Лут по копиям трюма, ещё не подтверждённый ESI (входит в `loot`/`burned`): итог и сколько забегов.
    #[serde(default)]
    pub clipboard: f64,
    #[serde(default)]
    pub clipboard_runs: u32,
    /// Из `loot` — лут по копиям трюма, ещё не подтверждённый ESI (до вычета филаментов; `clipboard` — уже за их
    /// вычетом). Остальное (`loot - clipboard_loot`) — по снимкам ассетов ESI: части не пересекаются.
    #[serde(default)]
    pub clipboard_loot: f64,
    /// Поправка на доли: группа с другими игроками / общий лут своих окон (входит в итог дня).
    #[serde(default)]
    pub share_adjust: f64,
    /// Потрачено расходников (по копиям трюма) — входит в итог дня со знаком минус.
    #[serde(default)]
    pub supplies: f64,
    /// Итог дня только по точному учёту (без оценки по истории) — по нему ISK/ч.
    #[serde(default)]
    pub exact_net: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpawnStat {
    pub spawn: String,
    pub rooms: u32,
    pub avg_s: f64,
    pub max_s: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayRow {
    pub date: String,
    pub runs: u32,
    pub avg_s: Option<f64>,
    pub isk: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherRow {
    pub weather: String,
    pub level: Option<u8>,
    pub runs: u32,
    pub avg_s: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShipRow {
    pub ship: String,
    pub runs: u32,
    pub avg_s: Option<f64>,
    pub best_s: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Stats {
    pub total_runs: u32,
    pub avg_s: Option<f64>,
    pub median_s: Option<f64>,
    pub best_s: Option<i64>,
    pub room_avg_s: [Option<f64>; 3],
    pub by_spawn: Vec<SpawnStat>,
    pub by_day: Vec<DayRow>,
    pub by_weather: Vec<WeatherRow>,
    pub by_ship: Vec<ShipRow>,
    /// По тирам (и типу погоды); `tier: None` — тир неизвестен.
    pub by_tier: Vec<TierRow>,
    /// По фитам (ESI): только забеги с известным фитом.
    #[serde(default)]
    pub by_fit: Vec<FitRow>,
    /// По мобам: по убыванию «опасности» (средний урон по нам + средний нейт за комнату).
    #[serde(default)]
    pub by_mob: Vec<MobRow>,
    /// Расход зарядов/расходников за забег по кораблю и тиру (забеги с парой копий трюма).
    #[serde(default)]
    pub by_consumable: Vec<UseStat>,
}

/// Статистика по мобу (по комнатам, где он встречался).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MobRow {
    pub name: String,
    pub family: String,
    /// В скольких комнатах встречался.
    pub rooms: u32,
    /// Комнат с данными журнала по урону/нейту (у старых забегов их нет).
    pub rooms_logged: u32,
    /// Средний нейт за комнату, ГДж (по комнатам с данными).
    pub neut_avg: f64,
    /// Доля комнат, где скрамил нас (0..1).
    pub scram_share: f64,
    /// Средний урон по нам / наш по нему за комнату.
    pub dmg_in_avg: f64,
    pub dmg_out_avg: f64,
    /// Способности по справочнику.
    pub abilities: Vec<String>,
    /// Сортировочный ключ: `dmg_in_avg + neut_avg`.
    pub danger: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitRow {
    pub ship: String,
    pub ship_type_id: Option<i32>,
    pub fit_hash: String,
    pub runs: u32,
    pub avg_s: Option<f64>,
    pub best_s: Option<i64>,
    /// Доля дневного профита по времени забегов с этим фитом (как `by_tier`).
    pub isk_per_hour: Option<f64>,
    /// Отличия от самого частого фита того же корабля: «+Stasis Webifier II −Warp Disruptor II»;
    /// `None` — это он сам, другого нет или отличий слишком много.
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierRow {
    pub tier: Option<u8>,
    pub weather: Option<String>,
    pub runs: u32,
    pub avg_s: Option<f64>,
    /// Доля дневного профита (ESI) по времени забегов этого тира / время. `None` — нет данных.
    pub isk_per_hour: Option<f64>,
}

/// «Сейчас жгу»: текущий филамент, выбранный в оверлее.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CurrentFilament {
    pub tier: u8,
    pub weather: String,
    /// UTC ISO, когда выбран: применяется к забегам, которые шли в этот момент или начались позже.
    #[serde(default)]
    pub since: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub logs_dir: Option<String>,
    pub overlay_opacity: f64,
    /// Обмен результатами с сервером общей базы (см. `share.rs`). До 0.3.0 — `sharing_enabled`/`share_anonymous`/
    /// `share_server` (не использовались, при чтении отбрасываются).
    pub sharing: SharingSettings,
    /// Client ID приложения с developers.eveonline.com (EVE SSO, PKCE без секрета).
    pub esi_client_id: Option<String>,
    /// Контакт для User-Agent запросов к ESI (почта или ник в игре).
    pub esi_contact: Option<String>,
    /// «Сейчас жгу: T5 Electrical» — тир для всех новых забегов, пока не сменят/сбросят.
    pub current_filament: Option<CurrentFilament>,
    /// Персонажи, скрытые из оверлея и «Сейчас», пока не в абиссе (лишние окна: в абисс фрегатами — максимум 3).
    /// Вошёл в абисс — снова показывается (убирается из списка).
    pub hidden_chars: Vec<u64>,
    /// Читать трюм из буфера обмена (Ctrl+C в инвентаре EVE) — точный лут забега.
    pub cargo_clipboard: bool,
    /// «Начало учёта»: локальная дата `YYYY-MM-DD`, с которой считаются отчёты (статистика, профит, ISK/ч);
    /// `None` — за всё время. Ничего не удаляется.
    pub stats_from: Option<String>,
    /// Учитывать оценку по истории продаж (до подключения ESI). По умолчанию выключено — только точный учёт.
    pub include_estimate: bool,
    /// Тема главного окна: `dark` (по умолчанию) / `light` / `system`. Оверлей всегда тёмный.
    pub theme: String,
    /// Язык интерфейса: `auto` (язык системы, если поддерживается, иначе английский) или код (`en`, `ru`, …).
    /// Язык логов EVE от него не зависит.
    pub language: String,
    /// Звуковые уведомления (играет оверлей).
    pub sounds: SoundSettings,
    /// Запускать свёрнутым в трей: главное окно при запуске не показывается (по умолчанию — показывается).
    pub start_minimized: bool,
    /// Показать на «Сейчас» блок «первый запуск» (выставляется при самом первом запуске, снимается кнопкой «Понятно»).
    pub first_run: bool,
    /// Мультибокс: миниатюры окон EVE и переключение между ними (только Windows). Место и размер миниатюр —
    /// не здесь, а в `multibox_layout.json` (их пишет оболочка).
    pub multibox: MultiboxSettings,
    /// «Системы» (0.5.0): база, радиус и фильтры вкладки, сбор активности систем из ESI. Только локально.
    pub systems: SystemsSettings,
}

/// Вкладка «Системы»: фильтры (они же — запрос `systems_view`) и сбор статистики.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SystemsSettings {
    /// Собирать почасовую активность систем (публичный ESI, 2 запроса в час). По умолчанию да.
    pub collect: bool,
    /// «Маршрут в игре»: кому из подключённых персонажей ставить маршрут (запомненный выбор); `None` — по
    /// активному окну EVE / последнему активному по логам.
    pub route_char: Option<u64>,
    #[serde(flatten)]
    pub query: crate::systems::SystemsQuery,
}

impl Default for SystemsSettings {
    fn default() -> Self {
        Self { collect: true, route_char: None, query: Default::default() }
    }
}

/// Мультибокс (аналог EVE-O Preview). Программа НИКОГДА не отправляет в клиенты EVE ввод (клавиши, клики,
/// курсор) и не повторяет действия в нескольких окнах — только живые миниатюры и смена активного окна по
/// нажатию пользователя (одно нажатие — максимум одно переключение).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MultiboxSettings {
    /// Показывать миниатюры (по умолчанию выключено).
    pub enabled: bool,
    /// Непрозрачность миниатюр 0.2..1.
    pub opacity: f64,
    /// Миниатюры всегда поверх.
    pub always_on_top: bool,
    /// Закрепить расположение: не двигать и не менять размер мышью.
    pub locked: bool,
    /// Скрывать миниатюру активного клиента.
    pub hide_active: bool,
    /// Скрывать все миниатюры, когда активно не окно EVE и не окно Abyss Helper (по умолчанию да).
    pub hide_inactive: bool,
    /// Сохранять пропорции окна EVE при изменении размера миниатюры.
    pub keep_ratio: bool,
    /// Показывать миниатюры окон экрана входа / загрузки (заголовок «EVE», 0.5.1; по умолчанию нет): миниатюра
    /// персонажа появляется, когда окно получило его имя, — сразу на его месте.
    pub show_login: bool,
    /// Подписи (имя, цель, урон) и цветная рамка.
    pub labels: bool,
    /// Размер новой миниатюры, физ. пиксели.
    pub width: u32,
    pub height: u32,
    /// Порядок переключения по кругу (имена персонажей); кого нет — в конце по алфавиту.
    pub order: Vec<String>,
    /// По персонажу (имя из заголовка окна): показывать миниатюру, своя горячая клавиша.
    pub chars: Vec<MultiboxChar>,
    /// Горячие клавиши: следующий / предыдущий по кругу, к тому, кого бьют сильнее всего.
    pub hotkey_next: Option<String>,
    pub hotkey_prev: Option<String>,
    pub hotkey_hit: Option<String>,
}

impl Default for MultiboxSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            opacity: 0.9,
            always_on_top: true,
            locked: false,
            hide_active: false,
            hide_inactive: true,
            keep_ratio: true,
            show_login: false,
            labels: true,
            width: 320,
            height: 210,
            order: Vec::new(),
            chars: Vec::new(),
            hotkey_next: None,
            hotkey_prev: None,
            hotkey_hit: None,
        }
    }
}

impl MultiboxSettings {
    /// Настройки персонажа по имени (без учёта регистра).
    pub fn char(&self, name: &str) -> Option<&MultiboxChar> {
        self.chars.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }
    /// Показывать ли миниатюру персонажа (по умолчанию да); `None` — экран входа (по опции `show_login`).
    pub fn shows(&self, name: Option<&str>) -> bool {
        match name {
            Some(n) => self.char(n).is_none_or(|c| c.show),
            None => self.show_login,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MultiboxChar {
    pub name: String,
    pub show: bool,
    pub hotkey: Option<String>,
}

impl Default for MultiboxChar {
    fn default() -> Self {
        Self { name: String::new(), show: true, hotkey: None }
    }
}

/// Обмен результатами: по желанию, анонимно (публично — псевдоним сервера или заданное имя).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharingSettings {
    /// Обмен включён (подключён API-ключ сервера). По умолчанию выключен.
    pub enabled: bool,
    /// Адрес сервера (переопределение); пусто — встроенный в сборку (`SHARE_SERVER_URL`).
    pub server_url: String,
    /// `ask` — спросить после забега (по умолчанию), `always` — отправлять сам, `off` — только вручную.
    pub mode: String,
    /// Какие блоки отправлять.
    pub blocks: ShareBlocks,
    /// Отображаемое имя на сервере (копия; `None` — публично псевдоним).
    pub display_name: Option<String>,
}

impl Default for SharingSettings {
    fn default() -> Self {
        Self { enabled: false, server_url: String::new(), mode: "ask".into(), blocks: ShareBlocks::default(), display_name: None }
    }
}

/// Блоки пакета забега: бой (урон, угрозы, мобы), фит, лут.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShareBlocks {
    pub combat: bool,
    pub fit: bool,
    pub loot: bool,
}

impl Default for ShareBlocks {
    fn default() -> Self {
        Self { combat: true, fit: true, loot: true }
    }
}

/// Вопрос оверлея «Поделиться забегом?» (режим `ask`, ≤ 2 мин после выхода).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ShareAsk {
    /// Забеги, о которых спрашиваем (свои окна, вышедшие почти одновременно, — одним вопросом).
    pub run_ids: Vec<String>,
    /// Свои персонажи (только для показа в оверлее, на сервер не уходят).
    pub chars: Vec<String>,
    pub ended_at: String,
    pub duration_s: i64,
    pub ship_name: Option<String>,
    pub tier: Option<u8>,
    pub weather: Option<String>,
}

/// Звуковые уведомления: общий выключатель, громкость, пресет сигнала, голос и список уведомлений.
/// Читается через [`SoundSettingsWire`] — там миграция пресета по умолчанию (см. `rev`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(from = "SoundSettingsWire")]
pub struct SoundSettings {
    /// Ревизия настроек звука: нет/0–1 — 0.2.0/0.2.1, [`SOUNDS_REV`] — 0.2.2+ (пресет `rock` по умолчанию).
    pub rev: u32,
    pub enabled: bool,
    /// 0..1
    pub volume: f64,
    /// Озвучивать голосом (speechSynthesis); нет голоса для языка — только сигнал. `false` — «только сигнал».
    pub voice: bool,
    /// Общий пресет сигнала: `rock` (по умолчанию с 0.2.2 — музыкальные фрагменты из `ui/public/sounds`;
    /// файл не загрузился — синтез `soft`) или синтез в интерфейсе: `soft`, `alarm`, `siren`, `klaxon`, `radar`.
    pub preset: String,
    /// Имя голоса `speechSynthesis` (`Microsoft Irina - Russian (Russia)`); `None` — лучший для языка интерфейса.
    pub voice_name: Option<String>,
    /// Скорость речи 0.5..2 (1 — обычная).
    pub voice_rate: f64,
    /// Высота голоса 0..2 (1 — обычная).
    pub voice_pitch: f64,
    /// Свои звуки: файлы в `<app_data>/sounds/<id>`.
    pub custom: Vec<CustomSound>,
    pub alerts: Vec<SoundAlert>,
}

/// Свой звук пользователя: `id` — имя файла в `<app_data>/sounds` (`<32 hex>.<wav|mp3|ogg>`),
/// `name` — исходное имя файла для списка.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomSound {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// Одно уведомление. `kind`: `time_left` (порог `minutes` до закрытия абисса), `forecast_danger`,
/// `room_over_avg` (`percent` сверх обычной длительности комнаты), `run_end_copy`, `supply_low`.
/// `sound` — свой звук этого уведомления: id пресета (`alarm`, …) или `custom:<id>`; `None` — общий пресет.
/// Неизвестные поля сохраняются как есть (новые версии интерфейса).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SoundAlert {
    pub kind: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn yes() -> bool {
    true
}

/// Текущая ревизия [`SoundSettings::rev`].
pub const SOUNDS_REV: u32 = 2;
/// Пресет по умолчанию с 0.2.2.
pub const DEFAULT_PRESET: &str = "rock";

/// `SoundSettings` как в файле (любой версии): `rev` и `preset` могут отсутствовать.
#[derive(Deserialize)]
#[serde(default)]
struct SoundSettingsWire {
    rev: u32,
    enabled: bool,
    volume: f64,
    voice: bool,
    preset: Option<String>,
    voice_name: Option<String>,
    voice_rate: f64,
    voice_pitch: f64,
    custom: Vec<CustomSound>,
    alerts: Vec<SoundAlert>,
}

impl Default for SoundSettingsWire {
    fn default() -> Self {
        let d = SoundSettings::default();
        Self {
            rev: 0,
            enabled: d.enabled,
            volume: d.volume,
            voice: d.voice,
            preset: None,
            voice_name: d.voice_name,
            voice_rate: d.voice_rate,
            voice_pitch: d.voice_pitch,
            custom: d.custom,
            alerts: d.alerts,
        }
    }
}

/// Миграция: до 0.2.2 (`rev` < 2) пресетом по умолчанию был `soft`, и он всегда записывался в файл —
/// отличить его от явного выбора нельзя (пресеты появились только в 0.2.1), поэтому `soft`/нет пресета →
/// `rock`. Явно выбранные другие пресеты (`alarm`, …) не трогаем. После миграции `rev` = 2 —
/// `soft`, выбранный в 0.2.2+, остаётся.
impl From<SoundSettingsWire> for SoundSettings {
    fn from(w: SoundSettingsWire) -> Self {
        let preset = match w.preset {
            Some(p) if w.rev >= SOUNDS_REV || p != "soft" => p,
            _ => DEFAULT_PRESET.into(),
        };
        Self {
            rev: SOUNDS_REV.max(w.rev),
            enabled: w.enabled,
            volume: w.volume,
            voice: w.voice,
            preset,
            voice_name: w.voice_name,
            voice_rate: w.voice_rate,
            voice_pitch: w.voice_pitch,
            custom: w.custom,
            alerts: w.alerts,
        }
    }
}

impl SoundAlert {
    fn new(kind: &str, enabled: bool, minutes: Option<f64>, percent: Option<f64>) -> Self {
        Self { kind: kind.into(), enabled, minutes, percent, sound: None, extra: Default::default() }
    }
}

impl Default for SoundSettings {
    fn default() -> Self {
        let mut alerts: Vec<SoundAlert> =
            [10.0, 5.0, 2.0, 1.0].iter().map(|m| SoundAlert::new("time_left", true, Some(*m), None)).collect();
        alerts.push(SoundAlert::new("forecast_danger", true, None, None));
        alerts.push(SoundAlert::new("room_over_avg", false, None, Some(50.0)));
        alerts.push(SoundAlert::new("run_end_copy", false, None, None));
        alerts.push(SoundAlert::new("supply_low", false, None, None));
        Self {
            rev: SOUNDS_REV,
            enabled: true,
            volume: 0.7,
            voice: true,
            preset: DEFAULT_PRESET.into(),
            voice_name: None,
            voice_rate: 1.0,
            voice_pitch: 1.0,
            custom: Vec::new(),
            alerts,
        }
    }
}

impl Settings {
    /// Тема окна для ОС: `Some(true)` — тёмная, `Some(false)` — светлая, `None` — как в системе.
    pub fn window_dark(&self) -> Option<bool> {
        match self.theme.as_str() {
            "light" => Some(false),
            "system" => None,
            _ => Some(true),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            logs_dir: None,
            overlay_opacity: 0.85,
            sharing: SharingSettings::default(),
            esi_client_id: None,
            esi_contact: None,
            current_filament: None,
            hidden_chars: Vec::new(),
            cargo_clipboard: true,
            stats_from: None,
            include_estimate: false,
            theme: "dark".into(),
            language: "auto".into(),
            sounds: SoundSettings::default(),
            start_minimized: false,
            first_run: false,
            multibox: MultiboxSettings::default(),
            systems: SystemsSettings::default(),
        }
    }
}

/// Настройки отчётов (из `Settings`): начало учёта и оценка по истории.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReportOpts {
    /// Локальная дата `YYYY-MM-DD`, с которой считаются отчёты; `None` — всё время.
    pub stats_from: Option<String>,
    /// Учитывать оценку «до подключения ESI» (история продаж + склад).
    pub include_estimate: bool,
}

impl ReportOpts {
    pub fn of(s: &Settings) -> Self {
        Self { stats_from: s.stats_from.clone().filter(|d| d.len() == 10), include_estimate: s.include_estimate }
    }
}

// ---------------------------------------------------------------- профит (ESI)

/// Предмет в отчёте о профите.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfitItem {
    pub type_id: i32,
    pub name: String,
    /// `loot` — выпало (доход), `burn` — сожжённые филаменты (расход), `mutated` — мутированные модули без цены,
    /// `supply` — потраченные расходники (расход, по копиям трюма).
    pub kind: String,
    pub qty: i64,
    /// `None` — цену определить не удалось.
    pub isk: Option<f64>,
    /// По составу: `exact` — точный учёт по снимкам ассетов; `history` — по истории продаж до подключения ESI;
    /// `stock` — лежал на складе в момент подключения (режим «Заработано»); `mixed` — несколько источников (см. `parts`).
    #[serde(default = "source_exact")]
    pub source: String,
    /// Из чего сложилась строка (одна строка на предмет и вид): по источникам.
    #[serde(default)]
    pub parts: Vec<ItemPart>,
}

/// Часть строки предмета по одному источнику.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemPart {
    /// `exact` / `history` / `stock`.
    pub source: String,
    pub qty: i64,
    pub isk: Option<f64>,
}

fn source_exact() -> String {
    "exact".into()
}

/// Итог по одному источнику учёта.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct IskTotals {
    pub isk_in: f64,
    pub isk_out: f64,
    pub isk_net: f64,
}

impl IskTotals {
    pub fn new(isk_in: f64, isk_out: f64) -> Self {
        Self { isk_in, isk_out, isk_net: isk_in - isk_out }
    }
}

/// Предмет абисс-лута на складе (в ассетах).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StockItem {
    pub type_id: i32,
    pub name: String,
    pub qty: i64,
    /// По цене Jita на момент оценки; `None` — цены нет.
    pub isk: Option<f64>,
}

/// Филаменты на складе по видам.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StockFilament {
    pub type_id: i32,
    /// «Chaotic Electrical» / «Calm Exotic Proving».
    pub label: String,
    /// `None` — спец-филамент без тира.
    pub tier: Option<u8>,
    pub weather: Option<String>,
    pub qty: i64,
}

/// Лут на складе: оценка по цене Jita. Не доход — отдельная величина.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Stock {
    /// UTC ISO — на какой снимок ассетов сделана оценка.
    pub at: String,
    pub isk: f64,
    /// Мутированных модулей (штук, без цены).
    pub mutated: i64,
    /// Предметов без цены.
    pub unpriced: i64,
    /// По убыванию стоимости.
    pub items: Vec<StockItem>,
    /// По убыванию тира, затем типу.
    pub filaments: Vec<StockFilament>,
}

/// Что загружено из истории кошелька при первом подключении персонажа.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct HistoryInfo {
    /// UTC ISO первого снимка ассетов (точка отсчёта точного учёта).
    pub baseline_at: String,
    /// Сделок в загруженной истории кошелька (всех, до точки отсчёта).
    pub deals: u32,
    /// Из них учтено событиями «по истории» (продажи лута, покупки филаментов).
    pub events: u32,
    /// За сколько дней история (от самой старой сделки до точки отсчёта).
    pub days: u32,
    /// Самая старая сделка (UTC ISO); `None` — сделок нет.
    pub from: Option<String>,
    /// Оценка склада в момент точки отсчёта.
    pub stock_isk: f64,
    /// Абисс-лут на складе в момент точки отсчёта по предметам (пусто — подключение до версии с этим полем).
    #[serde(default)]
    pub stock_items: Vec<StockItem>,
}

/// Режим отчёта о профите.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfitMode {
    /// «Заработано»: до подключения — оценка (продажи + склад − сожжённые филаменты), распределённая по
    /// дням пропорционально времени в абиссе; после — точный учёт.
    #[default]
    Earned,
    /// «Деньги»: денежный поток по датам сделок (как было до режимов).
    Cash,
}

impl ProfitMode {
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("cash") => ProfitMode::Cash,
            _ => ProfitMode::Earned,
        }
    }
}

/// Из чего сложился профит за период.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ProfitBreakdown {
    /// Продано: по истории продаж до подключения + выпало и продано между снимками.
    pub sold: f64,
    /// Лут на складе в момент подключения (только «Заработано»).
    pub stock: f64,
    /// Выпало по цене Jita (точный учёт).
    pub dropped: f64,
    /// Сожжено филаментов (по цене покупки).
    pub burned: f64,
    /// Поправка на доли (группа с другими игроками / общий лут своих окон): обычно минус — отдано.
    #[serde(default)]
    pub shared: f64,
    /// Потрачено расходников (заряды, паста, бустеры) по копиям трюма.
    #[serde(default)]
    pub supplies: f64,
}

/// Филаменты за период по видам: куплено / сожжено / осталось.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FilamentRow {
    pub type_id: i32,
    pub label: String,
    pub tier: Option<u8>,
    pub weather: Option<String>,
    pub bought_qty: i64,
    pub bought_isk: f64,
    pub burned_qty: i64,
    pub burned_isk: f64,
    /// На складе сейчас (последний снимок).
    pub left_qty: i64,
    /// Куплено впрок: max(0, куплено − сожжено) за период, по средней цене покупки.
    pub spare_qty: i64,
    pub spare_isk: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfitDay {
    pub date: String,
    pub isk_in: f64,
    pub isk_out: f64,
    pub isk_net: f64,
    pub runs: u32,
    pub run_time_s: i64,
    pub isk_per_hour: Option<f64>,
    pub mutated: i64,
    pub items: Vec<ProfitItem>,
    /// Доля событий «по истории продаж» в обороте дня (|доход| + |расход|), 0..1.
    pub history_share: f64,
    /// `exact` / `history` (день целиком по истории продаж, до подключения; «Деньги») /
    /// `estimate` (день целиком — оценка до подключения; «Заработано») / `mixed`.
    pub source: String,
    /// Из чего сложился день.
    #[serde(default)]
    pub breakdown: ProfitBreakdown,
    /// Итог дня только по точному учёту (без оценки «до подключения»).
    #[serde(default)]
    pub exact_net: f64,
}

/// Команда `get_profit`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfitReport {
    /// Есть ли хоть один снимок ассетов (ESI подключён и синхронизирован).
    pub has_data: bool,
    pub isk_in: f64,
    pub isk_out: f64,
    pub isk_net: f64,
    pub run_time_s: i64,
    pub isk_per_hour: Option<f64>,
    /// Мутированных модулей выпало (без цены).
    pub mutated: i64,
    /// Предметов без цены (кроме мутированных).
    pub unpriced: i64,
    /// По дням, по возрастанию даты; дни с забегами или событиями.
    pub days: Vec<ProfitDay>,
    /// По предметам за период, по убыванию стоимости.
    pub items: Vec<ProfitItem>,
    /// Итоги по источникам: точный учёт по снимкам / до подключения («Деньги» — по истории продаж,
    /// «Заработано» — оценка: продажи + склад − сожжённые филаменты). `isk_in/isk_out/isk_net` = `exact + history`.
    pub exact: IskTotals,
    pub history: IskTotals,
    /// Режим отчёта.
    #[serde(default)]
    pub mode: ProfitMode,
    /// Из чего сложился профит за период.
    #[serde(default)]
    pub breakdown: ProfitBreakdown,
    /// Филаменты за период по видам (куплено / сожжено / осталось), по убыванию тира.
    #[serde(default)]
    pub filaments: Vec<FilamentRow>,
    /// Выбранный тир: суммы дня — доля по времени забегов этого тира (оценка); предметы и филаменты — все тиры.
    #[serde(default)]
    pub tier: Option<u8>,
    /// Лут на складе сейчас (последний снимок) — не входит в доход. `None` — снимков нет.
    pub stock: Option<Stock>,
    /// Оценка склада в момент подключения (сумма по персонажам) и время самой ранней точки отсчёта.
    pub stock_baseline: Option<f64>,
    pub baseline_at: Option<String>,
}

/// Подключённый персонаж EVE SSO (команда `esi_characters`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EsiCharacter {
    pub char_id: u64,
    pub name: String,
    pub scopes: Vec<String>,
    /// UTC ISO последней успешной синхронизации.
    pub last_sync: Option<String>,
    /// UTC ISO, раньше которого ESI отдаст тот же кэш.
    pub next_sync: Option<String>,
    pub error: Option<String>,
    /// История продаж, загруженная при первом подключении. `None` — первой синхронизации ещё не было.
    #[serde(default)]
    pub history: Option<HistoryInfo>,
    /// HTTP-запросов за последнюю синхронизацию (ESI и цены). `None` — синхронизации ещё не было.
    #[serde(default)]
    pub last_requests: Option<u32>,
}

// ---------------------------------------------------------------- текущий фит (ESI, ассеты)

/// Заряд в модуле / предмет количеством.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FitQty {
    pub type_id: i32,
    pub name: String,
    pub qty: i64,
}

/// Мутированный (абиссальный) модуль: базовый тип, мутаплазмида, ключевые атрибуты.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FitMutated {
    pub source_type_id: i32,
    pub source_name: String,
    pub mutator_type_id: i32,
    pub mutator_name: String,
    /// (название, значение) — несколько ключевых атрибутов (см. `fit::KEY_ATTRS`).
    pub attrs: Vec<(String, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FitModule {
    pub type_id: i32,
    pub name: String,
    #[serde(default)]
    pub charge: Option<FitQty>,
    #[serde(default)]
    pub mutated: Option<FitMutated>,
}

/// Фит корабля, на котором персонаж вошёл в абисс (по снимку ассетов).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Fit {
    pub ship_type_id: i32,
    pub ship_name: String,
    pub ship_item_id: u64,
    pub high: Vec<FitModule>,
    pub med: Vec<FitModule>,
    pub low: Vec<FitModule>,
    pub rig: Vec<FitModule>,
    pub subsystem: Vec<FitModule>,
    /// Дроны и истребители.
    pub drones: Vec<FitQty>,
    /// Трюм: только заряды/скрипты и нанитовая паста — количеством.
    pub cargo_summary: Vec<FitQty>,
    /// Стабильный хэш состава (корабль, модули по группам слотов, типы дронов) — без зарядов и количеств.
    pub fit_hash: String,
    /// UTC ISO снимка ассетов, по которому снят фит.
    pub taken_at: String,
    /// Экспорт EFT («Импорт из буфера» в игре).
    pub eft: String,
}
