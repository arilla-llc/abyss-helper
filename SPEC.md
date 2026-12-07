# Abyss Helper — спецификация

Десктоп-приложение для Windows (Tauri 2 + React + TypeScript, ядро на Rust). Ставится на игровой комп,
читает логи EVE в реальном времени и показывает таймер абисса, текущую комнату, прогноз и статистику.
Язык интерфейса — русский.

## Структура репозитория

```
crates/abyss-core/   — ядро на Rust (разбор логов, забеги, комнаты, SQLite, прогноз). Без Tauri.
src-tauri/           — приложение Tauri 2: окна, опрос логов, команды, события.
ui/                  — фронтенд React + Vite + TS (оба окна: overlay и main).
.github/workflows/   — сборка Windows-установщика (tauri-action).
```

## Окна

- `overlay` — маленькое, прозрачное, без рамки, всегда поверх, ~340×(авто) px. URL `index.html#/overlay`.
  Карточка на каждого персонажа, который сейчас в абиссе или был активен последние 30 мин.
  Двойной клик / кнопка «развернуть» → открывает `main`.
  Ctrl+Shift+A — переключить «клики сквозь окно» (`set_click_through`).
  Кнопка «×» в шапке, пункт трея «Показать/Скрыть оверлей», кнопка «Оверлей: показать/скрыть» в главном окне и
  Ctrl+Shift+O — показать/скрыть (`set_overlay_visible`); видимость хранится в `overlay.json` (`{x, y, hidden}`).
  Кнопка «T5 Эл» в шапке — меню «Сейчас жгу» (тир 0–6 × тип, «Сбросить»). Первые 60 с забега в карточке — ряд
  из 2–4 чипов «филамент?» (выбранный, недавние, из ассетов ESI); клик — для этого забега и дальше.
- `main` — большое окно 1100×720, обычное. URL `index.html#/main`. Вкладки: «Сейчас», «Забеги», «Статистика», «Настройки».
  «Сейчас» — экран между забегами (не дубль оверлея): персонаж в абиссе — одна строка «в абиссе, комната 2/3 · см.
  оверлей»; «Готов к заходу?» по каждому персонажу не в абиссе (`CharLive.ready`): ✓/✗ трюм скопирован после
  последнего забега, ✓/✗ филамент («сейчас жгу») и сколько таких (копия трюма / ассеты ESI), ✓/✗ EVE API, корабль ·
  фит (раскрывается «Фит» со слотами и «Копировать EFT»), ⚠ хватит ли зарядов (см. «Расход зарядов»); «Последний
  забег» — итог (лут / филамент / итог, источник), полоски времени комнат, кто скрамил/нейтил (`RoomSummary.threats`),
  расход за забег, фит; «Сегодня»; «Забеги»: «Ishtar · фит A3F2», в деталях — фит; «Статистика»: «По фитам».
  «Статистика» (ESI): переключатель «Заработано» (по умолчанию) / «Деньги»; плитки Профит (подпись «продано · на складе ·
  выпало · филаменты −») / ISK в час (итог / время в абиссе) / Лут (продано + склад при подключении + выпало) / Филаменты
  (сожжено; мелко «куплено впрок: N шт на M») / «Лут на складе»; график по дням — дни до подключения штриховкой
  (смешанные — штрихованная доля снизу), легенда «точный учёт / оценка: продажи + склад − филаменты, распределено по
  времени в абиссе» («Деньги» — «по истории продаж»); «Что выпало» — одна строка на предмет с меткой состава
  «продажи / склад / точно»; панель «Филаменты» (вид: куплено / на сумму / сожжено / ISK / осталось, впрок); панель
  «На складе». Выбран тир — профит дня × доля времени забегов тира («оценка по доле времени»), предметы — все тиры.
  «Настройки → ESI»: при встроенном Client ID — сразу «Войти через EVE», поля в
  «Дополнительно (свой Client ID)»; у персонажа — «Загружена история продаж: N сделок за D дней» и число запросов.

## Контракт данных (Rust → UI)

Событие Tauri `snapshot` раз в секунду, а также команда `get_snapshot`. JSON:

```ts
type Snapshot = {
  now: string;                 // ISO локальное время логов
  chars: CharLive[];
  today: DayStats;
  logs_dir: string | null;
  logs_ok: boolean;            // папка найдена и читается
  esi_sync: { last_sync: string | null; next_sync: string | null } | null; // ESI (заполняет оболочка); null — не подключён
};

type CharLive = {
  char_id: number;
  name: string;                // "Test Pilot" или "#90000001"
  system: string | null;       // текущая система, null = абисс
  run: LiveRun | null;         // null — не в абиссе
  last_run: RunSummary | null; // последний завершённый (с loot)
  cargo: { last_copy_at: string | null; need: "before" | "after" | null } | null; // подсказки про копии трюма
  ready: Readiness | null;     // «Готов к заходу?» — только не в абиссе (кэш 10 с)
};

type Consumable = { type_id: number; name: string; kind: "charge" | "paste" | "booster"; qty: number };
type UseStat = { ship_type_id: number | null; ship: string; fit_hash: string | null; tier: number | null;
  type_id: number; name: string; kind: string; runs: number; avg: number; max: number; p90: number };
type SupplyCheck = { type_id: number; name: string; kind: string; status: "ok" | "short" | "few" | "unknown";
  runs: number; avg: number; max: number; p90: number;
  need: number;                // нужно в трюме: max (≥ 5 забегов — min(p90 × 1.1, max)) − заряжено в оружие
  have: number | null; loaded: number | null }; // в трюме сейчас / в оружии по фиту (null — неизвестно, не вычтено)
type Readiness = {
  cargo_copy_at: string | null; cargo_ok: boolean;  // копия трюма после последнего забега
  filament: string | null; filament_qty: number | null; filament_src: "copy" | "esi" | null; filament_at: string | null;
  ship_type_id: number | null; ship_name: string | null; fit_hash: string | null; tier: number | null; // последний забег
  supplies: SupplyCheck[]; supply_runs: number;      // < 3 — «мало данных (N/3)»
  supply_src: "copy" | "esi" | null; supply_at: string | null; // откуда «в трюме сейчас»
  warning: SupplyCheck | null;                       // самое критичное «может не хватить»
};

type LiveRun = {
  id: string;                  // uuid
  started_at: string;
  elapsed_s: number;
  left_s: number;              // 1200 - elapsed (может быть < 0)
  room: number;                // 1..3
  room_elapsed_s: number;
  spawn: string | null;        // "Tessella", "Leshak+Tessella", ... null пока нет боя
  spawn_avg_s: number | null;  // среднее время комнаты с этим спавном по истории
  predicted_left_s: number | null; // прогноз до выхода
  verdict: "ok" | "tight" | "danger" | "unknown"; // успевает ли до 20:00
  weather: string | null;      // "Electrical"
  weather_level: number | null;
  dmg_out: number; dmg_in: number;
  enemies: Enemy[];            // текущая комната (с abilities по справочнику)
  room_threats: RoomThreat[];  // «кто что делает» в текущей комнате, по приоритету — см. «Угрозы комнаты»
  tier: number | null;         // 0–6
  tier_source: "manual" | "overmind" | "recent" | null; // recent — как у прошлого забега за 2 ч («вероятно»)
  filament: string | null;     // "Chaotic Electrical"
  filament_choices: { tier: number; weather: string; label: string; current: boolean }[];
  ship_type_id: number | null; ship_name: string | null; // корабль на входе (ESI)
  ship_item_id: number | null; fit_hash: string | null; fit_stale: boolean; // фит — см. RunSummary
};

type RunSummary = {
  id: string; char_id: number; char_name: string;
  started_at: string; ended_at: string | null;
  duration_s: number;
  status: "completed" | "single_room" | "unclear" | "active" | "lost"; // lost — по killmail (ESI)
  weather: string | null; weather_level: number | null;
  rooms: RoomSummary[];
  dmg_out: number; dmg_in: number;
  loot_isk: number | null;     // позже — по забегу (буфер трюма); дневной профит — см. ProfitReport
  ship_type_id: number | null; // корабль на входе в абисс (ESI /characters/{id}/ship/); null — ESI не подключён
  ship_name: string | null;
  tier: number | null; tier_source: "manual" | "esi" | "overmind" | null; filament: string | null;
  filament_candidates: string[]; // ESI: несколько видов за окно — варианты для выбора одним кликом
  log_weather: string | null; log_weather_level: number | null; // погода по логам (weather может быть из филамента)
  ship_item_id: number | null; // item_id корабля (ESI /ship/)
  fit_hash: string | null;     // фит на входе (таблица fits, команда get_fit); null — не снят
  fit_stale: boolean;          // фит не снят / снят по снимку ассетов старше 6 ч — уточнится после синхронизации
  loot: RunLoot | null;        // лут забега; null — до точки отсчёта ESI
  consumables?: Consumable[];  // расход зарядов/расходников (при выдаче; только при паре копий трюма)
};
type RunLoot = { isk_loot: number; isk_burned: number; isk_net: number;
  items: { type_id: number; name: string; qty: number; isk: number | null }[]; // qty дробное при split
  burned: { name: string; qty: number; isk: number }[]; mutated: number;
  attribution: "exact" | "split" | "clipboard" | "pending"; runs_in_window: number; late: boolean;
  copy_before: string | null; copy_after: string | null; burn_esi: boolean };

type RoomSummary = { idx: number; started_at: string; duration_s: number; spawn: string; enemies: string[]; dmg_out: number; dmg_in: number;
  enemy_stats: Enemy[];        // у старых забегов — по enemies, попадания/урон 0
  threats: RoomThreat[] };     // угрозы комнаты только из журнала (нейт, скрам, урон)
type Enemy = { name: string; family: string; hits_out: number; hits_in: number;
  dmg_out: number; dmg_in: number; neut_gj: number; scrams: number; // журнал; у старых забегов 0
  abilities: ThreatKind[] };   // по справочнику npc_ref.rs (заполняется при выдаче)
type ThreatKind = "neut" | "scram" | "web" | "paint" | "ecm" | "damp" | "td" | "rep" | "dps";
type RoomThreat = { kind: ThreatKind; source: "log" | "ref"; // log — факт из журнала, ref — по справочнику
  mobs: { name: string; count: number | null;   // count — пока всегда null (журнал не различает корабли одного типа)
          amount: number | null }[] };            // нейт — ГДж за комнату, скрам — попыток, dps — урон по нам; ref — null

type DayStats = {
  date: string; runs: number; completed: number; avg_s: number | null; best_s: number | null; total_s: number;
  isk_in: number | null; isk_out: number | null; isk_net: number | null; // учёт лута (ESI); null — данных нет
  isk_per_hour: number | null;  // isk_net / суммарное время забегов за день
  detail: { loot; burned; estimate; estimate_sold; estimate_stock; estimate_burned; items: ProfitItem[]; // числа
            attributed; attributed_runs; unattributed; pending_runs; baseline_at; snapshot_at } | null; // разбивка «Сегодня»
};

type Stats = {                 // команда get_stats
  total_runs: number; avg_s: number | null; median_s: number | null; best_s: number | null;
  room_avg_s: [number|null, number|null, number|null];
  by_spawn: { spawn: string; rooms: number; avg_s: number; max_s: number }[];
  by_day: { date: string; runs: number; avg_s: number | null; isk: number | null }[]; // isk = итог дня по учёту лута (вкл. history)
  by_weather: { weather: string; level: number | null; runs: number; avg_s: number | null }[];
  by_ship: { ship: string; runs: number; avg_s: number | null; best_s: number | null }[]; // "Неизвестно" — без ESI
  by_tier: { tier: number | null; weather: string | null; runs: number; avg_s: number | null;
             isk_per_hour: number | null }[]; // ISK/ч — доля дневного профита по времени забегов тира
  by_fit: { ship: string; ship_type_id: number | null; fit_hash: string; runs: number; avg_s: number | null;
            best_s: number | null; isk_per_hour: number | null; // как by_tier
            diff: string | null }[]; // «+X −Y» от самого частого фита того же корабля (> 4 отличий — «N отличий»)
  by_mob: { name: string; family: string; rooms: number; rooms_logged: number; // комнат всего / с данными журнала
            neut_avg: number; scram_share: number; dmg_in_avg: number; dmg_out_avg: number; // за комнату, по rooms_logged
            abilities: ThreatKind[]; danger: number }[]; // сортировка: danger = dmg_in_avg + neut_avg; фильтр тира как у всех
  by_consumable: UseStat[];    // расход за забег по (корабль, тир) — по окнам, без схлопывания групп
};

type FitQty = { type_id: number; name: string; qty: number };
type FitModule = { type_id: number; name: string; charge: FitQty | null;
  mutated: { source_type_id: number; source_name: string; mutator_type_id: number; mutator_name: string;
             attrs: [string, number][] } | null }; // ключевые атрибуты (fit::KEY_ATTRS, до 4)
type Fit = {                   // текущий фит корабля (ассеты ESI)
  ship_type_id: number; ship_name: string; ship_item_id: number;
  high: FitModule[]; med: FitModule[]; low: FitModule[]; rig: FitModule[]; subsystem: FitModule[];
  drones: FitQty[];            // DroneBay/FighterBay
  cargo_summary: FitQty[];     // трюм: только заряды/скрипты (категория 8) и Nanite Repair Paste
  fit_hash: string;            // FNV-1a 64 (hex) состава: корабль, модули по группам слотов (порядок слотов не важен;
                               // мутированный — type#item_id), типы дронов; без зарядов и количеств
  taken_at: string;            // UTC снимка ассетов
  eft: string;                 // EFT: [Корабль, Abyss A3F2], низ/середина/верх/риги/подсистемы, дроны и трюм «xN»;
                               // мутированный — базовым типом (абиссальные игра в фит не импортирует)
};

type ProfitItem = { type_id: number; name: string; kind: "loot" | "burn" | "mutated"; qty: number; isk: number | null;
                    source: "exact" | "history" | "stock" | "mixed"; // одна строка на (вид, предмет); stock — склад при подключении
                    parts: { source: "exact" | "history" | "stock"; qty: number; isk: number | null }[] };
type ProfitBreakdown = { sold: number; stock: number; dropped: number; burned: number }; // продано / склад при подключении / выпало (Jita) / сожжено
type FilamentRow = { type_id: number; label: string; tier: number | null; weather: string | null;
  bought_qty: number; bought_isk: number; burned_qty: number; burned_isk: number; // за период
  left_qty: number;              // на складе сейчас
  spare_qty: number; spare_isk: number }; // куплено впрок = max(0, куплено − сожжено) по средней цене покупки
type ProfitDay = {
  date: string; isk_in: number; isk_out: number; isk_net: number;
  runs: number; run_time_s: number; isk_per_hour: number | null; mutated: number; items: ProfitItem[];
  history_share: number;       // доля «до подключения» (история / оценка) в обороте дня, 0..1
  source: "exact" | "history" | "estimate" | "mixed"; // history — целиком «по продажам» (cash), estimate — целиком оценка (earned)
  breakdown: ProfitBreakdown;
};
type IskTotals = { isk_in: number; isk_out: number; isk_net: number };
type Stock = {                 // лут на складе (ассеты) — не доход
  at: string; isk: number;     // UTC снимка; оценка по Jita
  mutated: number; unpriced: number;
  items: { type_id: number; name: string; qty: number; isk: number | null }[];
  filaments: { type_id: number; label: string; tier: number | null; weather: string | null; qty: number }[];
};
type HistoryInfo = { baseline_at: string; deals: number; events: number; days: number; from: string | null; stock_isk: number;
                     stock_items: StockItem[] }; // склад при подключении по предметам ([] у старых — восстанавливается)
type ProfitReport = {          // команда get_profit
  has_data: boolean;           // есть хоть один снимок ассетов
  isk_in: number; isk_out: number; isk_net: number; run_time_s: number; isk_per_hour: number | null;
  mutated: number;             // мутированных модулей, цена не определена
  unpriced: number;            // предметов без цены
  days: ProfitDay[];           // по возрастанию даты
  items: ProfitItem[];         // по убыванию стоимости
  exact: IskTotals;            // точный учёт по снимкам
  history: IskTotals;          // до подключения: cash — история продаж, earned — оценка; isk_* = exact + history
  mode: "earned" | "cash"; breakdown: ProfitBreakdown; filaments: FilamentRow[];
  tier: number | null;         // выбранный тир: суммы дня × доля времени его забегов
  stock: Stock | null;         // склад сейчас (сумма по персонажам)
  stock_baseline: number | null; baseline_at: string | null; // склад в момент подключения
};

type EsiCharacter = { char_id: number; name: string; scopes: string[]; last_sync: string | null; next_sync: string | null; error: string | null;
                      history: HistoryInfo | null;   // загруженная история продаж (первое подключение)
                      last_requests: number | null }; // HTTP-запросов за последнюю синхронизацию
type EsiAppInfo = { builtin_client_id: boolean; default_contact: string }; // команда esi_app_info
type Fitting = { fitting_id: number; name: string; description: string; ship_type_id: number; ship_name: string;
                 items: { type_id: number; name: string; flag: string; quantity: number }[] };
```

## Команды Tauri

- `get_snapshot() -> Snapshot`
- `get_runs({ limit, offset, char_id?, tier? }) -> RunSummary[]`
- `get_stats({ char_id?, days?, tier? }) -> Stats`
- `set_current_filament({ filament: {tier, weather} | null, charId? })` — «сейчас жгу»: в настройки (с `since`),
  закрепляет за идущим забегом персонажа (`charId`) или всех идущих
- `set_run_tier({ runId, tier | null, weather | null })` — ручной тир прошлого забега; `null` — снова авто
- `set_overlay_visible({ visible })`, `overlay_visible() -> bool`; событие `overlay_visible: boolean`
- `set_logs_dir(path)`, `get_settings() -> Settings`, `save_settings(Settings)`
- `next_room(char_id)` — ручная поправка: начать следующую комнату
- `set_click_through(bool)`, `open_main()`, `open_overlay()`
- `export_runs() -> string` — JSON всех забегов (для «поделиться»)
- `get_profit({ days?, charId?, mode?: "earned" | "cash", tier? }) -> ProfitReport` — профит по дням и предметам
  (`mode` по умолчанию `earned`, см. «Профит: режимы»)
- `esi_login() -> EsiCharacter` — вход через EVE SSO в браузере (ждёт до 5 мин)
- `esi_characters() -> EsiCharacter[]`, `esi_logout({ charId })`
- `esi_app_info() -> EsiAppInfo` — встроен ли в сборку Client ID (тогда поля Client ID/контакт — в «Дополнительно»)
- `esi_sync_now() -> EsiCharacter[]` — синхронизировать сейчас (не раньше, чем истечёт кэш ESI)
- `esi_fittings({ charId }) -> Fitting[]` — сохранённые фиты (нет права — `[]`)
- `get_fit({ fitHash }) -> Fit | null` — фит забега по хэшу; `get_current_fit({ charId }) -> Fit | null` — текущий:
  корабль из ESI (не ответил — последний известный по забегам) + последний снимок ассетов. EFT в буфер — из UI
  (`navigator.clipboard`).

Событие `esi_status: EsiCharacter[]` — после каждой фоновой синхронизации.
Событие `main_tab: "now"|"runs"|"stats"|"settings"` — шлёт интерфейс (оверлей после `open_main()`), главное окно переключает вкладку.
Пока ни один персонаж не подключён (или у всех «вход устарел»), на «Сейчас» — карточка «Войти через EVE», в оверлее — строка «EVE API не подключён — открыть».
Событие `cargo_copy: CargoOutcome` — копия трюма обработана: `{ kind: "baseline"|"run"|"no_before"|"in_run", char_id,
char_name, at, run_id, isk_loot, isk_burned, isk_net, items, paired }` (оверлей — уведомление на 5 с).

`Settings = { logs_dir: string|null; overlay_opacity: number; sharing_enabled: boolean; share_anonymous: boolean; share_server: string|null; esi_client_id: string|null; esi_contact: string|null; current_filament: { tier: number; weather: string; since: string|null } | null; cargo_clipboard: boolean /* по умолчанию true */ }`

## Тир забега

Справочник — `crates/abyss-core/src/tiers.rs` (одна таблица): филаменты Tranquil 0 … Cataclysmic 6, типы
Electrical/Dark/Exotic/Firestorm/Gamma, спец-филаменты (Proving) — без тира; Овермайнд Photic 1, Twilit 2, Bathyic 3,
Hadal 4, Benthic 5, Endobenthic 6. Число в `*_weather_N` — сила погоды, не тир.

Источники (приоритет): `manual` (меню/чипы оверлея, правка в «Забегах») > `esi` > `overmind`. Ручной тир повторный
разбор логов не затирает. «Сейчас жгу» применяется к забегам, начавшимся после выбора (`since`), и к закреплённым.
**ESI** (`tier_store.rs`): окно между снимками ассетов с сожжёнными филаментами хранится в `filament_windows`;
филаменты распределяются по забегам персонажа, начавшимся в окне, методом исключения: ручные забирают свои, затем
забег с единственным совместимым видом (тир Овермайнда, тип погоды из логов — он виден только с вортонами) получает
его, и так до неподвижной точки; остальным — `filament_candidates`. Пересчёт — при каждой записи забега в окно.
**Прогноз**: средние по `(тир, спавн)` и `(тир, номер комнаты)`, если по тиру ≥ 3 комнат, иначе общие. Живому
забегу тир: manual → Овермайнд → тир последнего забега персонажа за 2 часа (`recent`, «?» в UI).
Миграция: `PRAGMA user_version=1` — старым забегам тир по Овермайнду.

## EVE ESI

- **SSO v2**, Authorization Code + PKCE без секрета. Client ID — встроенный в сборку (`DEFAULT_ESI_CLIENT_ID`:
  `EVE_CLIENT_ID` при сборке, иначе `src-tauri/esi_client_id.txt`, см. `build.rs`); `Settings.esi_client_id` —
  переопределение (пусто → встроенный). Контакт User-Agent — так же (`DEFAULT_ESI_CONTACT`, `EVE_CONTACT` /
  `esi_contact.txt`); UA: `Abyss Helper/<версия> (contact: …)`. Ранее Client ID — только из настроек, callback `http://localhost:8765/callback`
  (одноразовый сервер на 127.0.0.1:8765 и [::1]:8765). Scopes: `esi-assets.read_assets.v1`,
  `esi-wallet.read_character_wallet.v1`, `esi-location.read_location.v1`, `esi-killmails.read_killmails.v1`,
  `esi-location.read_ship_type.v1`, `esi-fittings.read_fittings.v1`, `esi-fleets.read_fleet.v1` (флот — признак группы).
  Права должны быть добавлены в приложение на developers.eveonline.com. Нет права — соответствующая функция молча выключена.
- **Токены**: `esi_accounts.json` в папке данных; refresh-токен зашифрован DPAPI (Windows), access-токен — только в памяти.
  Ротация refresh-токена учитывается.
- **Синхронизация** (поток `esi-sync`, своё соединение SQLite): раз в час по `Expires` ассетов. 420/429 — пауза из
  `X-ESI-Error-Limit-Reset`/`Retry-After`, 5xx — 2 мин, сеть — 5 мин.
- **Учёт лута** (`crates/abyss-core/src/profit.rs`, группы — константы в начале файла):
  прирост предметов абисс-групп, не объяснённый покупками, — доход по лучшему buy Jita 4-4 (кэш на день, без ордеров —
  средняя цена ESI); выпало и продано между снимками — доход по цене продажи; уменьшение филаментов, не объяснённое
  продажей, — расход (по последней цене покупки за 30 дней, иначе Jita); покупка сама по себе не расход (иначе двойной
  учёт); ушедший без продажи лут (ордер, контракт) 90 дней лежит «в резерве» и при возврате/продаже с ордера доходом
  не считается; мутаплазмида, ушедшая вместе с появлением абиссального модуля, — мутация; новые мутированные модули —
  отдельно, без цены. Сделки дедуплицируются по `transaction_id`.
- **Первое подключение** (нет снимка): история кошелька (ESI ~30 дней; страница 2500 — листаем `from_id`, ≤ 20
  страниц) до точки отсчёта → события `loot_events.source='history'` с `tx_id` (уникальный индекс — одна сделка,
  одно событие): продажа лута/мутаплазмид — доход по цене сделки за вычетом ранее купленного того же типа;
  покупка филаментов — расход за вычетом лежащих на складе в момент отсчёта и перепроданных (самые свежие
  покупки «закрываются» первыми); мутированные модули и прочее — игнор. История никогда не заходит за самую
  раннюю точку отсчёта персонажа (`esi_history.baseline_at`), поэтому сброс снимка/переподключение не задваивает.
  Склад: абисс-лут в ассетах по Jita → `esi_stock` (пересчёт при каждом новом снимке), мутированные и филаменты —
  количеством; оценка на момент отсчёта — `HistoryInfo.stock_isk`. Склад — не доход.
- **Профит: режимы** (`crates/abyss-core/src/report.rs`). «Заработано» (earned, по умолчанию; им же считаются
  `Stats.by_day.isk`, ISK/ч `by_tier`/`by_fit`, `DayStats.isk_*`): до точки отсчёта персонажа — оценка
  = продажи лута из истории + `HistoryInfo.stock_isk` − сожжённые филаменты (куплено в истории − осталось на складе
  при подключении, по цене покупки = history-события `burn`), распределённая по локальным дням пропорционально
  сумме `duration_s` забегов дня в периоде истории (от дня самой старой сделки, без сделок — 30 дней, до точки
  отсчёта); забегов нет — по датам сделок, склад — на день подключения; такие дни `source = "estimate"`. После точки
  отсчёта — точный учёт. «Деньги» (cash) — прежний денежный поток по датам сделок, склад не учитывается.
- **Запросы пачками**: цены — `JitaPrices` (Fuzzwork aggregates `station=60003760`, ≤ 200 типов за запрос, buy.max,
  иначе sell.min → ESI `/markets/prices/` → поштучные ордера ESI только для ≤ 3 типов); справочник — POST
  `/universe/names/` (≤ 1000 ID, неизвестный ID → делим пополам), детали `/universe/types` + `/groups` — только для
  имён со словами из `profit::NAME_HINTS`/`LOOT_NAME_RULES`, в 4 потока, с остановкой при
  `X-ESI-Error-Limit-Remain` ≤ 10; остальные типы — по имени, `Other`. Killmail — детали только новых id.
  Счётчик запросов — `SyncResult.requests` / `EsiCharacter.last_requests`.
- **Таблицы**: `esi_types` (group_id 0 — известно только имя), `esi_groups`, `esi_snapshots`, `wallet_tx`,
  `loot_events` (`run_id` NULL — привязка к забегу позже; `source` exact/history, `tx_id`), `prices`, `killmails`,
  `esi_history` (HistoryInfo по персонажу), `esi_stock` (Stock по персонажу), `fits` (Fit по хэшу),
  `dynamic_items` (мутированные модули по item_id).
- **Killmail**: гибель персонажа во время забега → статус `lost`. **Корабль**: при входе в абисс запрашивается
  `/characters/{id}/ship/` и сохраняется в забег.
- **Фит забега** (`crates/abyss-core/src/fit.rs`): лишних запросов ассетов нет — снимок (`AssetSnapshot.ships`,
  `ship_items`) хранит содержимое кораблей: предметы, чей `location_id` — предмет с чем-то в слотах/дронбее.
  При входе: ship (`ship_item_id`) → содержимое в снимке → `Fit` → таблица `fits(fit_hash, json)`, у забега —
  `fit_hash`. Модуль/заряд в одном слоте — по категории типа (8 — Charge; детали типов — только для неизвестных,
  пулом); мутированные (`Abyssal …`) — `/dogma/dynamic/items/{type}/{item}/` без авторизации, JSON в
  `dynamic_items(item_id)` (неизменен). Корабля в снимке нет или снимок старше 6 ч → `fit_stale`; после каждой
  синхронизации ассетов забегам с этим `ship_item_id` за последние 2 ч фит досохраняется (`SyncResult.fits`),
  идущему забегу — из потока ESI. Повторный разбор логов фит не затирает. Делиться фитами — позже.
- Цены — за трейтом `PriceSource` (`price.rs`: `JitaPrices` — основной, `FuzzworkPrices`, `EsiAveragePrices`,
  `JitaBuyPrices`), чтобы подключить Janice.

## Лут по забегам

- **ESI** (`run_loot.rs`): окна между снимками ассетов (`asset_windows`; для старых — границы из точки отсчёта и
  моментов событий). Лут (drop/sold/mutated) → забегам, **закончившимся** в окне; филаменты → **начавшимся** (как
  тир). Один забег — весь лут ему (`exact`), несколько — лут по длительности (`split`); филамент — ровно один на забег (см. ниже; иначе самый
  частый вид), `split`; нет забегов — не привязывается. Запоздавший лут: окно без закончившихся забегов, а забеги
  прошлого окна без лута — им (`late`). Хранится в `run_loot(run_id, source esi|clipboard)`, `loot_events.run_id` —
  если окно целиком досталось одному забегу. Пересчёт — после каждой синхронизации, новой копии трюма, миграция
  `user_version=2`. Забег после последнего снимка — `pending`.
- **Буфер обмена** (`cargo.rs`, `src-tauri/src/clipboard.rs` — user32/kernel32 без зависимостей): раз в 1 с номер
  изменения буфера; текст читается только при смене и включённой настройке, содержимое не логируется. Копия
  инвентаря EVE: строки через табуляцию, имя — 1-й столбец, количество — первое целое («1 234»/«1,234»), пусто — 1;
  имена → типы по справочнику / `type_aliases`, неизвестные — ESI `POST /universe/ids/?language=ru|en`. Хранятся
  только абисс-классы (лут, мутаплазмиды, мутированные, филаменты) в `cargo_copies`. Активный персонаж — в абиссе,
  иначе с последним забегом. Пара: «до» — последняя копия до старта (≤ 30 мин, без другого забега между), «после» —
  копия ≤ 5 мин после конца; без «до» — предыдущая копия, если между ней и «после» ровно один забег; иначе ESI.
  `clipboard` приоритетнее: его предметы вычитаются из окна ESI, филамент — из копии или по ESI (`burn_esi`).
- **Один забег — один филамент** (`run_loot::pick_burn`, и для копий трюма, и для окна ESI): из убывших видов —
  совпадающий с выбранным филаментом забега (ручной/«сейчас жгу»/ESI) → единственный совместимый с тиром и погодой
  забега из логов (Овермайнд, вортоны) → единственный убывший вид → иначе неизвестно (копия: филамент берётся из
  окна ESI; ESI: самый частый вид). Сжигается 1 шт.; остальная убыль филаментов между копиями — переложены в
  станцию, в ESI — не привязывается (уходит в «не привязано» дня). Убыль лута между копиями игнорируется (продан /
  переложен). Миграция `user_version=3`: сохранённым забегам по копиям оставлен один филамент, привязка ESI
  пересчитана.
- **Подсказки оверлея** (`CharLive.cargo`, не в абиссе): `after` — 5 мин после выхода, пока нет копии; `before` —
  копии после последнего забега нет или она старше 15 мин; иначе «✓ трюм запомнен HH:MM».

## Лут по копиям трюма — сразу в итог дня

- Лут забега по копиям трюма (`run_loot.source='clipboard'`) входит в «Сегодня» (`DayStats.isk_*`, ISK/ч, `detail`),
  `get_profit`, `Stats.by_day`/`by_tier`/`by_fit` сразу, без ожидания ESI: `RunLoot.unconfirmed`/`unconfirmed_burned` —
  часть копии, ещё не пришедшая в событиях учёта; она добавляется к дню (предметы `source: "clipboard"`, метка «трюм»).
- Пересчёт (`run_loot::attribute`): предметы копии забирают свои штуки из пула окна ESI (окно забега, «запоздавшее»
  следующее окно) — подтверждённое убирается из `unconfirmed`, итог дня = события ESI + неподтверждённое. Двойного
  счёта нет; в день добавляется только то, чего в копии не было. Забеги до точки отсчёта ESI не добавляются (оценка).
- `DayDetail.clipboard` / `clipboard_runs` — сколько ещё ждёт ESI. Кэш «Сегодня» (10 с) сбрасывается после копии трюма
  и синхронизации ESI (`Engine::invalidate_today`). `ProfitReport.has_data` — есть снимок ассетов **или** копии трюма.

## Расход зарядов и расходников (`crates/abyss-core/src/supplies.rs`)

- **Что считается** (`consumable_kind`): категория 8 «Charge» (вортон-заряды/Condenser Pack, патроны, ракеты,
  кап-бустеры, скрипты); Nanite Repair Paste — группа 916 (по ESI тоже категория 8), но правило явное, по
  группе/названию (`paste`); бустеры — группа «Booster» (`booster`). Только статистика — в профит не входит.
  Копия трюма хранит и расходники (классы `charge|paste|booster`, `CargoCopy.consumables = true`; у копий прежних
  версий `false` — расход по ним неизвестен, «сколько есть» — из ESI);
  типам, известным только по имени, при копии запрашиваются детали (≤ 60 за копию, дальше — справочник).
- **Расход за забег** — по той же паре копий, что лут (`cargo::pick_pair`): убыль каждого расходника → таблица
  `run_consumables(run_id, json)`. Рост — докуплено/переложено. Убыль лута/филаментов/модулей — не расход.
  Смена заряда: рост заряда, который по фиту забега был в оружии (не больше заряженного), вычитается из убыли
  других зарядов (снятые вернулись в трюм, новые остались в оружии); фит неизвестен — не вычитается.
- **Статистика** (`use_stats`): по (корабль или фит, тир, тип) — среднее, максимум, p90 (nearest-rank), число
  забегов с парой копий (забег без убыли типа — 0). «Статистика → Расход за забег» — по кораблю и тиру.
- **«Сколько есть»**: последняя копия трюма, если она после последнего забега и с расходниками; иначе ESI —
  `ship_items` корабля последнего забега с флагом `Cargo` («по данным API на HH:MM»). Заряжено в оружие —
  `charge.qty` модулей фита забега.
- **Предупреждение** (`check_supply`): статистика по фиту, если по нему ≥ 3 забегов, иначе по кораблю; тир — «сейчас
  жгу», иначе тир последнего забега. Нужно = максимум (при ≥ 5 забегах — min(p90 × 1.1, максимум)) − заряженное
  в оружие (бустеры не вычитаются); в трюме меньше → «⚠ <заряд>: максимум тратил N за забег, в трюме M (+L в
  оружии) — может не хватить». Меньше 3 забегов — «мало данных (N/3)». Показ: чек-лист «Сейчас» и одна строка
  (самая большая доля нехватки) в оверлее у персонажа не в абиссе.
- **Оверлей после забега**: персонаж не в абиссе, последний забег ≤ 15 мин назад — строка «Лут +X · филамент −Y
  · итог +Z» (лут известен) или «ждём копию трюма» / «ждём синхронизацию ESI». Клик по строке комнаты — мобы с
  уроном по нам за комнату (по убыванию), метки скрам/нейт из журнала, ⓘ — справочник, «всего за комнату».

## Групповые забеги (`crates/abyss-core/src/group.rs`)

- **Свои окна**: забеги разных своих персонажей со стартом в пределах 90 с и одной системой перед входом
  (`entry_system`, по Local; неизвестна — только по времени) — группа, `RunSummary.group_id` = id первого забега
  (живые — `LiveRun.group_id`, оверлей: одна карточка, таймер от первого входа, комната — самая дальняя, угрозы/мобы —
  по логам всех окон, список персонажей). `RunSummary.group` (при выдаче): участники, время группы, общий итог,
  `split`. После выхода всех — `Snapshot.asks` `group_split`: «делить на N / у каждого свой» → `set_group_split`,
  выбор запоминается для связки персонажей (`group_prefs`) и подставляется следующим группам.
  В статистике (`stats`, `DayStats`, `ProfitDay.runs/run_time_s`) группа — один забег, время — от первого входа до
  последнего выхода.
- **Другие игроки** (`RunSummary.party: Party`): `rep` — ремонт/перекачка «Корабль [ТИКЕР] [Пилот]» в журнале или скрам
  по такому кораблю (во вторых скобках имя без «*»; свои дроны «Praetor II* [X] [Praetor II*]» не считаются);
  `fleet_chat` — файлы «Флот_…»/«Fleet_…» в Chatlogs (кто писал, шапка «Сеанс начат» ≤ 30 мин до входа);
  `esi_fleet` — `/characters/{id}/fleet/` при входе (право `esi-fleets.read_fleet.v1`; нет права — выключено),
  командиру — число участников `/fleets/{id}/members/`. Свои персонажи из `others` исключаются. Вопрос `party_size`
  «сколько человек делили лут» (30 мин после забега) → `set_run_share({ runId, size })` (`party.size`, и всей группе).
- **Доля**: `RunLoot.isk_mine` = (общий итог группы / окон при `split`, иначе свой) × свои окна / `party.size`;
  `share_label` «1/3». Разница с `isk_net` — поправка дня (`ProfitBreakdown.shared`, `DayDetail.share_adjust`) в
  «Сегодня», `get_profit`, `by_day`, ISK/ч по тирам/фитам. В «Забегах» — переключатель группы и «Делили лут: 1…5».
- Команды: `set_group_split({ groupId, mode: "split"|"own"|null, remember? })`, `set_run_share({ runId, size|null })`.

## Угрозы комнаты («кто что делает»)

- **Из журнала (факт)**, `parse.rs`: нейт — «N ГДж энергии нейтрализовано <моб>» / «N GJ energy neutralized <моб>»;
  скрам — «Попытка варп-глушения: источник <моб>, цель вы!» / «Warp scramble|disruption attempt from <моб> to you!»
  (по другим целям флота — не наше); урон по нам — обычные попадания. Копится по мобу в комнате (`Enemy.neut_gj`,
  `scrams`, `dmg_in`, `dmg_out`), переживает пересборку комнат. Перегрев и ремонт в журнал не пишутся — не учитываем.
- **По справочнику** (`crates/abyss-core/src/npc_ref.rs`, точное имя NPC → способности; источники — Signal Cartel
  wiki «Abyssal Enemies» и EVE University «Possible rooms in Abyssal Deadspace», URL в файле): сетки, пейнтеры,
  дампы, дизрапторы, ремонт своих — их журнал не пишет; нейт/скрам — пока моб ещё не отработал. Нет уверенных
  данных — моба в таблице нет (Scylla Tyrannos — три варианта с одним именем, только журнал).
- `LiveRun.room_threats`: журнал + справочник (только то, чего журнал ещё не показал), по приоритету
  скрам > сетка > нейт > ECM > дамп > дизраптор > пейнтер > ремонт > урон (dps — двое самых больных).
  `RoomSummary.threats` — только журнал. Оверлей: под строкой комнаты до 4 строк («🔒 скрам», «🕸 сетка», «⚡ нейтрят
  … ГДж», «📡 дампы/дизрапторы», «🎯 пейнтер», «✚ чинят своих», «💥 бьют сильнее всех»), справочное — курсивом с «ⓘ»;
  только урон — блок не показывается. Клик по строке комнаты — полный список мобов с метками способностей.
- «Статистика → По мобам» (`Stats.by_mob`): комнат, средний урон по нам / нейт / наш урон за комнату, доля комнат
  со скрамом, способности по справочнику; по убыванию `dmg_in_avg + neut_avg`.

## Обмен результатами (заложено, выключено)

У каждого забега стабильный uuid (v5 от char_id + время входа). `export_runs` отдаёт JSON по схеме RunSummary.
Синхронизация с сервером — отдельный модуль позже; в UI в «Настройках» переключатель (disabled, «скоро»).

## Логи

Папка логов содержит `Chatlogs/` (UTF-16 LE) и `Gamelogs/` (UTF-8). По умолчанию `Documents\EVE\logs`;
у пользователя логи могут лежать в другом месте — путь настраивается. ID персонажа — суффикс имени файла.
