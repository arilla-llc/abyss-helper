# Abyss Helper — спецификация

Десктоп-приложение для Windows (Tauri 2 + React + TypeScript, ядро на Rust). Ставится на игровой комп,
читает логи EVE в реальном времени и показывает таймер абисса, текущую комнату, прогноз и статистику.
Интерфейс многоязычный (en — основной, ru, de, fr, es, ja, ko, zh), см. «Язык интерфейса».

## Структура репозитория

```
crates/abyss-core/   — ядро на Rust (разбор логов, забеги, комнаты, SQLite, прогноз). Без Tauri.
src-tauri/           — приложение Tauri 2: окна, опрос логов, команды, события.
ui/                  — фронтенд React + Vite + TS (оба окна: overlay и main).
.github/workflows/   — сборка Windows-установщика (tauri-action).
docs/                — BUILD.md / BUILD.ru.md (сборка, тесты, ручные чек-листы) и скриншоты для README.
```

## Окна

- `overlay` — маленькое, прозрачное, без рамки, всегда поверх, ~340×(авто) px. URL `index.html#/overlay`.
  Карточка на каждого персонажа, который сейчас в абиссе или был активен последние 30 мин.
  Двойной клик / кнопка «развернуть» → открывает `main`.
  Ctrl+Shift+A — переключить «клики сквозь окно» (`set_click_through`).
  Кнопка «×» в шапке, пункт трея «Показать/Скрыть оверлей», кнопка «Оверлей: показать/скрыть» в главном окне и
  Ctrl+Shift+O — показать/скрыть (`set_overlay_visible`); видимость хранится в `overlay.json` (`{x, y, hidden}`).
- `main` — главное окно (`index.html#/main`, вкладка «Сейчас»). С 0.2.1 **показывается при запуске** (show + focus);
  `Settings.start_minimized` («Запускать свёрнутым в трей») — только оверлей и трей. Самый первый запуск (нет
  `settings.json`) — всегда главное окно и `first_run = true`: на «Сейчас» блок «первый запуск» (логи найдены/нет +
  выбор папки `pick_logs_dir`, «Войти через EVE», подсказки Ctrl+Shift+A/O, трей), скрывается «Понятно»
  (`first_run = false`). Повторный запуск exe (single-instance) — показать и сфокусировать главное окно.
  Кнопка звука в шапке — вкл/выкл звуковых уведомлений (`sounds.enabled`). Кнопка «T5 Эл» в шапке — меню «Сейчас жгу» (тир 0–6 × тип, «Сбросить»). Первые 60 с забега в карточке — ряд
  из 2–4 чипов «филамент?» (выбранный, недавние, из ассетов ESI); клик — для этого забега и дальше.
- `main` — большое окно 1100×720, обычное. URL `index.html#/main`. Вкладки: «Сейчас», «Забеги», «Статистика»,
  «Системы» (0.5.0, см. «Системы»), «Мультибокс» (0.4.0), «Настройки».
- `mbthumb-<hwnd hex>` (0.4.0, только Windows) — окна-миниатюры мультибокса, по одному на окно EVE: без рамки,
  прозрачные, поверх (опция), без панели задач, создаются/удаляются Rust. URL `index.html#/thumb?label=…`.
  См. «Мультибокс».
  «Сейчас» — экран между забегами (не дубль оверлея): персонаж в абиссе — одна строка «в абиссе, комната 2/3 · см.
  оверлей»; «Готов к заходу?» по каждому персонажу не в абиссе (`CharLive.ready`): ✓/✗ трюм скопирован после
  последнего забега, ✓/✗ филамент («сейчас жгу») и сколько таких (копия трюма / ассеты ESI), ✓/✗ EVE API, корабль ·
  фит (раскрывается «Фит» со слотами и «Копировать EFT»), ⚠ хватит ли зарядов (см. «Расход зарядов»); «Последний
  забег» — итог (лут / филамент / итог, источник), полоски времени комнат, кто скрамил/нейтил (`RoomSummary.threats`),
  расход за забег, фит; «Сегодня» (пять плиток, отдельная крупная «ISK в час»); «Забеги»: «Ishtar · фит A3F2», в
  деталях — фит; «Статистика»: «По фитам». Подвал оверлея: «Сегодня: N забегов · ср. 10:31 · +37,1 млн · 41 млн/ч».
  «Статистика» (ESI): «Начало учёта» и переключатель оценки (см. «Учёт»); переключатель «Заработано» (по
  умолчанию) / «Деньги» — только при включённой оценке; плитки ISK в час (первая, крупно) / Профит (подпись «продано · на складе ·
  выпало · филаменты −») / Лут (продано + склад при подключении + выпало) / Филаменты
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
  share_ask?: ShareAsk | null; // «Поделиться забегом?» (заполняет оболочка, см. «Обмен результатами»)
};

type CharLive = {
  char_id: number;
  name: string;                // "Test Pilot" или "#90000001"
  system: string | null;       // текущая система, null = абисс
  run: LiveRun | null;         // null — не в абиссе
  last_run: RunSummary | null; // последний завершённый (с loot)
  cargo: { last_copy_at: string | null; need: "before" | "after" | null } | null; // подсказки про копии трюма
  ready: Readiness | null;     // «Готов к заходу?» — только не в абиссе (кэш 10 с)
  combat: CharCombat | null;   // 0.4.0: бой «сейчас» (журнал, в абиссе и вне) — подписи мультибокса; null — боя не было 20 с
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
  supply_group: "fit" | "ship" | "any_ship" | "any" | null; supply_group_label: string | null; // по какой группе статистика
  runs_7d: number; copy_runs_7d: number;             // забегов персонажа за 7 дней / из них с копиями до и после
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
  room_avg_s: number | null;   // обычная длительность текущей комнаты (спавн, иначе номер комнаты; по тиру) — статична;
                               // оверлей «3:53 из ~5:02», превысил — «5:40 · дольше обычного на 0:38» (жёлтым).
                               // room_plan_s[0] = room_elapsed + max(avg − elapsed, 0.15·avg) — динамика для прогноза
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
type RunLoot = { isk_loot: number; isk_burned: number; isk_supplies: number; isk_net: number; // net = лут − филамент − расходники
  items: { type_id: number; name: string; qty: number; isk: number | null; mutated?: boolean }[]; // qty дробное при split
  supplies: { type_id: number; name: string; kind: string; qty: number; isk: number | null }[]; // расходники по копиям (Jita)
  partial: boolean;            // копии трюма 0.1.0: хранили только абисс-классы — прочий лут неизвестен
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
  isk_per_hour: number | null;  // точный учёт дня (без оценки) / время забегов дня с известным лутом
  detail: { loot; burned; estimate; estimate_sold; estimate_stock; estimate_burned; items: ProfitItem[]; // числа
            attributed; attributed_runs; unattributed; pending_runs; baseline_at; snapshot_at;
            supplies; exact_net } | null; // разбивка «Сегодня»; supplies — расходники по копиям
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

type ProfitItem = { type_id: number; name: string; kind: "loot" | "burn" | "mutated" | "supply"; qty: number; isk: number | null;
                    source: "exact" | "history" | "stock" | "mixed"; // одна строка на (вид, предмет); stock — склад при подключении
                    parts: { source: "exact" | "history" | "stock"; qty: number; isk: number | null }[] };
type ProfitBreakdown = { sold: number; stock: number; dropped: number; burned: number; supplies: number }; // продано / склад при подключении / выпало (Jita) / сожжено / расходники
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
  exact_net: number;           // только точный учёт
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
```

## Команды Tauri

- `get_snapshot() -> Snapshot`
- `get_runs({ limit, offset, char_id?, tier? }) -> RunSummary[]`
- `get_stats({ char_id?, days?, tier? }) -> Stats`
- `set_current_filament({ filament: {tier, weather} | null, charId? })` — «сейчас жгу»: в настройки (с `since`),
  закрепляет за идущим забегом персонажа (`charId`) или всех идущих
- `set_run_tier({ runId, tier | null, weather | null })` — ручной тир прошлого забега; `null` — снова авто
- `set_overlay_visible({ visible })`, `overlay_visible() -> bool`; событие `overlay_visible: boolean`
- `set_logs_dir(path)`, `get_settings() -> Settings`, `save_settings(Settings)` — применяет и тему окна `main`
- `next_room(char_id)` — ручная поправка: начать следующую комнату
- `pick_logs_dir() -> string | null` — диалог выбора папки логов (из Rust)
- `pick_sound_file() -> { id, name } | null` — свой звук: диалог в Rust (права `dialog` у JS нет), WAV/MP3/OGG
  ≤ 2 МБ, проверка расширения и сигнатуры (RIFF/WAVE, OggS, ID3/кадр MP3), копия в `<app_data>/sounds/<32 hex>.<ext>`;
  ошибки `too_big` / `bad_type`. В `sounds.custom` id добавляет UI.
- `read_sound({ id }) -> ArrayBuffer` — байты своего звука сырым ответом IPC (`tauri::ipc::Response`), в UI —
  `decodeAudioData` и Web Audio (без asset protocol, CSP не ослаблен); `delete_sound({ id })`. id строго
  `^[0-9a-f]{32}\.(wav|mp3|ogg)$` (`src-tauri/src/sounds.rs`), иначе `bad_id`.
- `set_click_through(bool)`, `open_main()`, `open_overlay()`
- Мультибокс (0.4.0, только Windows; на других ОС `supported = false` / ошибка `not_supported`): `mb_state() -> MbState`,
  `mb_activate({ id })` (кнопка «Перейти»; id проверяется — только окно клиента EVE, иначе `not_eve`),
  `mb_reset_layout()`; только из окон `mbthumb-*`: `mb_thumb_slot({ x, y, w, h })`, `mb_thumb_click()`,
  `mb_thumb_drag()`, `mb_thumb_resize()` (закреплено — `locked`). Событие `mb_state: MbState` — когда изменилось.
- «Системы» (0.5.0): `systems_search({ query }) -> SystemHit[]` (автодополнение базы, ≤ 12, без сети),
  `systems_view({ query: SystemsQuery }) -> SystemsView`, `system_hours({ systemId }) -> SystemHours | null`.
  Событие `systems_changed` (без данных) — сохранён новый почасовой снимок. См. «Системы».
  «Маршрут в игре» (0.6.0): `systems_route_info() -> RouteInfo`, `systems_route({ systemId, charId }) -> RouteDone`.
- `export_runs() -> string` — JSON всех забегов (резервная копия)
- `share_info`, `share_connect`, `share_disconnect`, `share_set_name`, `share_me`, `share_delete_me`, `share_answer`,
  `share_preview`, `share_send` (0.6.0), `share_statuses`, `share_open_site` — см. «Обмен результатами»; `donate_info`, `donate_open_in_game`,
  `donate_open_link` — см. «Поддержать ISK»
- `get_profit({ days?, charId?, mode?: "earned" | "cash", tier? }) -> ProfitReport` — профит по дням и предметам
  (`mode` по умолчанию `earned`, см. «Профит: режимы»)
- `esi_login() -> EsiCharacter` — вход через EVE SSO в браузере (ждёт до 5 мин)
- `esi_characters() -> EsiCharacter[]`, `esi_logout({ charId })`
- `esi_app_info() -> EsiAppInfo` — встроен ли в сборку Client ID (тогда поля Client ID/контакт — в «Дополнительно»)
- `esi_sync_now() -> EsiCharacter[]` — синхронизировать сейчас (не раньше, чем истечёт кэш ESI)
- `get_fit({ fitHash }) -> Fit | null` — фит забега по хэшу; `get_current_fit({ charId }) -> Fit | null` — текущий:
  корабль из ESI (не ответил — последний известный по забегам) + последний снимок ассетов. EFT в буфер — из UI
  (`navigator.clipboard`).

Событие `esi_status: EsiCharacter[]` — после каждой фоновой синхронизации.
События `sound_cmd: {type:"status"}|{type:"test",alert,cfg,only?:"voice"}` (главное окно → оверлей; `cfg` — громкость,
пресет и настройки голоса) и
`sound_status: {audio:"running"|"suspended"|"unsupported", voice:"yes"|"no"|"unsupported", voiceName}` (оверлей → главное).
Событие `main_tab: "now"|"runs"|"stats"|"settings"` — шлёт интерфейс (оверлей после `open_main()`), главное окно переключает вкладку.
Пока ни один персонаж не подключён (или у всех «вход устарел»), на «Сейчас» — карточка «Войти через EVE», в оверлее — строка «EVE API не подключён — открыть».
Событие `cargo_copy: CargoOutcome` — копия трюма обработана: `{ kind: "baseline"|"run"|"no_before"|"in_run", char_id,
char_name, at, run_id, isk_loot, isk_burned, isk_supplies, isk_net, items, paired }` (оверлей — уведомление на 5 с).

`Settings = { logs_dir: string|null; overlay_opacity: number; sharing: SharingSettings /* см. «Обмен результатами» */; esi_client_id: string|null; esi_contact: string|null; current_filament: { tier: number; weather: string; since: string|null } | null; cargo_clipboard: boolean /* по умолчанию true */; stats_from: string|null /* «начало учёта» YYYY-MM-DD */; include_estimate: boolean /* оценка по истории продаж, по умолчанию false */; theme: "dark"|"light"|"system" /* по умолчанию dark */; language: "auto"|string /* код языка, по умолчанию auto */; sounds: SoundSettings; start_minimized: boolean /* false */; first_run: boolean /* false; true — после самого первого запуска */; multibox: MultiboxSettings /* 0.4.0, см. «Мультибокс» */; systems: SystemsSettings /* 0.5.0, см. «Системы» */ }`

`SoundSettings = { enabled: boolean /* true */; volume: number /* 0..1, 0.7 */; voice: boolean /* true; false — «только сигнал» */; preset: "soft"|"alarm"|"siren"|"klaxon"|"radar" /* soft */; voice_name: string|null /* null — лучший для языка */; voice_rate: number /* 0.5..2, 1 */; voice_pitch: number /* 0..2, 1 */; custom: { id: string; name: string }[]; alerts: { kind: "time_left"|"forecast_danger"|"room_over_avg"|"run_end_copy"|"supply_low"; enabled: boolean; minutes?: number; percent?: number; sound?: string /* пресет или "custom:<id>"; нет — общий */ }[] }`
— по умолчанию time_left 10/5/2/1 (вкл), forecast_danger (вкл), room_over_avg 50 % (выкл), run_end_copy (выкл), supply_low (выкл).
Все новые поля — `#[serde(default)]`: settings.json 0.1.x и 0.2.0 читаются; неизвестные поля уведомления сохраняются (`extra`).
UI нормализует список (`normalizeSounds`: недостающие виды добавляются, неизвестные отбрасываются).

**Учёт** (`ReportOpts` из `Settings`, `Engine::set_report_opts`; «Статистика» и «Настройки → Учёт»): `stats_from` —
все отчёты (`get_stats`, `get_profit`, ISK/ч, `by_*`) берут только дни/забеги с этой локальной даты, ничего не
удаляется («Считать с сегодня» / «Сбросить — всё время»); «Сегодня» не затрагивается. `include_estimate = false`
(по умолчанию) — история продаж и склад при подключении не входят никуда (переключатель «Заработано / Деньги»
скрыт), лут по копиям трюма до точки отсчёта ESI — входит. **ISK/ч** везде — только точный учёт: итог без оценки /
время забегов с известным лутом (после точки отсчёта ESI персонажа или с лутом по копиям трюма); дни, целиком
оценённые, не входят. Раньше «оценка» (продажи + весь склад при подключении, накопленный за месяцы) делилась
по времени в абиссе за ~30 дней или ложилась на день подключения — отсюда «лярды» в ISK/ч по тирам/фитам и в итоге.

## Тема, язык, звук (0.2.0–0.2.2)

**Тема** — только главное окно: `data-theme="dark|light"` на `<html>`, CSS-переменные в `:root[data-theme="dark"]`
(медиазапросов `prefers-color-scheme` нет); `system` — `matchMedia('(prefers-color-scheme: dark)')` с подпиской.
Оверлей всегда `dark`. Тема окна Windows (заголовок/рамка) — из Rust: `WebviewWindow::set_theme` при старте и в
`save_settings` (`Settings::window_dark()`: dark → Dark, light → Light, system → None), без новых прав JS.
Применение в UI — `prefs.ts::applyPrefs` до первой отрисовки (`main.tsx`) и при сохранении в «Настройках».

**Язык интерфейса** (`ui/src/i18n/`): свой модуль без библиотек — `t(key, params)`, `rich(key, params, tags)`
(теги `<b> <kbd> <code> <muted>` и свои), плюрализация `Intl.PluralRules` (`{ one, few, many, other }`, нет формы —
`other`), числа/даты — `Intl` с локалью языка (`format.ts`; русский — прежний формат «12,3 млн», «8 дек»). Словари —
`locales/<код>.ts` (один файл на язык, подхватываются `import.meta.glob`; en — эталон и запасной, ru — полный,
de/fr/es/ja/ko/zh — машинный перевод, `machine: true`). `auto` = первый поддерживаемый из `navigator.languages`,
иначе en. Смена языка перерисовывает окно (`<App key={lang}>`); оверлей перечитывает настройки раз в секунду.
Термины EVE (корабли, предметы, фракции, типы погоды, ISK, T5, Overmind) не переводятся. Тексты ядра на Rust
остаются как есть; подписи-коды переводятся на стороне UI (`rust.ts`: `share_label` «1/k общего лута группы»,
`supply_group_label` по `supply_group`, «N отличий»/«(мут.)» в `by_fit.diff`, атрибуты мутированных модулей
`fit::KEY_ATTRS`, корабль «Неизвестно», ошибка ESI «вход устарел/войдите заново»; исходный текст — в `title`,
свободный текст ошибки помечается `data-raw`). Язык интерфейса не влияет на разбор логов (русский и английский
клиент EVE). Трей и ошибки из Rust — по-русски (не переведены).

**Звук** (`ui/src/sound/`). Источник — только окно оверлея (`useSoundPlayer`): уведомления считаются по событию
`snapshot` (не по таймерам — троттлинг скрытой страницы не мешает; Tauri прячет окно, WebView2 остаётся
«видимым»). `checkAlerts(snapshot, settings, seen)`: «карточки» как в оверлее (группа своих окон — одна, таймер от
первого входа); `time_left` — `left ≤ N·60` и `> N·60 − 45 с` (досрочка на запоздавший снимок); `forecast_danger` —
вердикт danger, раз за комнату; `room_over_avg` — `room_elapsed > room_avg·(1+N%)`, раз за комнату; `run_end_copy` —
не в абиссе, `cargo.need == "after"`, ≤ 5 мин после выхода, раз за забег; `supply_low` — `ready.warning`, раз за
последний забег и тип. Ключи сработавших (`<run|group id>:t10`…) — в localStorage на 6 ч (перезагрузка окна не
повторяет). Имя персонажа/группы в голосе — если карточек в абиссе > 1 (вне абисса — персонажей > 1).
Звук (0.2.1): синтез Web Audio, без чужих файлов и звуков EVE. Пресеты (`engine.ts`): «Мягкий» (`soft`, как в 0.2.0),
«Тревога» (`alarm`, двухтоновый высокий–низкий, квадрат через фильтр, 3 повтора), «Сирена» (`siren`, нарастающий
свип пилой), «Клаксон» (`klaxon`, две расстроенные пилы → waveshaper (tanh) → peaking 1,4 кГц, 2–3 гудка), «Радар»
(`radar`, быстрые писки). Уровни важности: info / warn / danger — длиннее (больше повторов) и громче (`levelGain`
0.55 / 0.75 / 1, применяется после компрессора); `time_left` ≤ 1 мин и `forecast_danger` — danger, ≤ 5 мин и
`room_over_avg`/`supply_low` — warn, остальное — info. Цепочка `masterChain`: компрессор (−18 dB, 4:1) → makeup →
лимитер (−3 dB, 20:1, атака 1 мс) → `volume·levelGain·0.85` (пики < 1, не клиппит). Пресет — общий (`preset`) или
свой у уведомления (`alert.sound`). Свой файл (`custom:<id>`) играется вместо сигнала **и** голоса (байты —
`read_sound`, декодированное кэшируется). Затем голос `speechSynthesis`: `voice_name` (если есть в системе) или
лучший для языка интерфейса (локальный предпочтительнее), `voice_rate`/`voice_pitch`; нет голоса — только сигнал
(в «Настройках» тогда показано «Только сигнал» и подсказка, как установить голоса Windows). Автовоспроизведение: wry по умолчанию запускает WebView2 с
`--autoplay-policy=no-user-gesture-required`, AudioContext стартует сразу; иначе (браузер) — «разблокировка»
первым кликом/клавишей по окну (`armUnlock`). Главное окно звук не играет: «Проверить» и статус —
событиями `sound_cmd` → оверлей → `sound_status` (`core:event:default`, новых прав нет); вне Tauri играет само.
Оверлей: кнопка звука в шапке = `sounds.enabled`. Журнал сыгранного — `window.__abyssSounds` (e2e).

Звук (0.2.2): пресет «Abyss Rock» (`rock`, по умолчанию) — музыкальные фрагменты `ui/public/sounds/rock-{info,warning,danger}.ogg`
(Suno, автор проекта; MIT, `CREDITS.md`). Загрузка `fetch('/sounds/…')` same-origin (CSP `connect-src 'self'`) →
`decodeAudioData`, кэш `AudioBuffer`, предзагрузка в оверлее. Цепочка `fileChain`: лимитер (−1 dB) → `volume`, без
компрессора и `levelGain` (файлы уже выровнены: danger −14 LUFS, warn −16, info −18). Фрагмент один раз (длина — из
буфера); новый фрагмент плавно обрывает предыдущий. Голос — через 1,2 с (фрагмент короче — после него), музыка на время
фразы приглушается до 35 % (ducking по `onend`). Не загрузился/не декодировался — синтез `soft` того же уровня
(в журнале `source: 'synth:soft', fallback: true`; иначе `source: 'file:rock-…'`). Выключение звука (кнопка оверлея или
настройки) — `stopAll`: обрывает фрагмент, синтез, голос и отложенные шаги. Миграция: `sounds.rev` (2); до 0.2.2 `soft`
писался всегда и неотличим от выбора → `rock`; другие пресеты не трогаются (serde `from` в ядре + `normalizeSounds`).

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
  (одноразовый сервер на 127.0.0.1:8765 и [::1]:8765). Scopes (`esi::SCOPES`, только чтение):
  `esi-assets.read_assets.v1` (снимки ассетов → лут/филаменты, фит на входе), `esi-wallet.read_character_wallet.v1`
  (рыночные сделки → цена купленных филаментов, история продаж при первом подключении), `esi-killmails.read_killmails.v1`
  (потеря корабля в забеге), `esi-location.read_ship_type.v1` (корабль забега), `esi-fleets.read_fleet.v1` (флот — признак
  группы). Опциональные (`esi::OPTIONAL_SCOPES`), каждое — инкрементальный вход при первом нажатии своей кнопки:
  `esi-ui.open_window.v1` — только «Поддержать ISK → Открыть в игре»; `esi-ui.write_waypoint.v1` (0.6.0) — только
  «Системы → Маршрут в игре»: единственное право на запись, умеет лишь поставить точку маршрута. **Не запрашиваются** (не нужны): `esi-fittings.read_fittings.v1` (блок
  сохранённых фитов удалён, фит забега — из ассетов), `esi-location.read_location.v1`.
  **Описание для игрока** — `ui/src/main/EsiScopes.tsx` (`EsiScopesInfo`, ключи `esi.sc.*`): до входа (первый запуск,
  `EsiConnectCard`, настройки ESI без персонажей) — по строке на право сразу + раскрывающиеся подробности (право → что
  даёт → зачем; только чтение (исключения — два опциональных права по кнопке); токены зашифрованы только на этом ПК; третьим лицам — только «Обмен результатами», если
  включён, со ссылкой на карточку обмена); после входа — свёрнутый блок «Какие данные читаем и зачем». Список в UI
  сверяется с `SCOPES`/`OPTIONAL_SCOPES` тестом `crates/abyss-core/tests/esi_scopes_ui.rs`.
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
  идущему забегу — из потока ESI. Повторный разбор логов фит не затирает. Фиты уходят в обмен результатами (блок «фит»).
- Опциональные права (`OPTIONAL_SCOPES`): `esi-ui.open_window.v1` — только по «Поддержать ISK → Открыть в игре»;
  `esi-ui.write_waypoint.v1` — только по «Маршрут в игре» (`EsiService::grant_optional_scope` — общий механизм:
  основной набор + уже выданные права персонажа + одно опциональное).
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
  все строки (`CargoCopy.full`; класс `loot|filament|mutated|charge|paste|booster|other`, строка без типа — псевдо-id
  `cargo::pseudo_id` < 0) в `cargo_copies`. Активный персонаж — в абиссе,
  иначе с последним забегом. Пара: «до» — последняя копия до старта (≤ 60 мин, без другого забега между), «после» —
  копия ≤ 5 мин после конца; без «до» — предыдущая копия, если между ней и «после» ровно один забег; иначе ESI.
  `clipboard` приоритетнее: его предметы вычитаются из окна ESI, филамент — из копии или по ESI (`burn_esi`).
- **Лут по паре копий** (`cargo::run_loot_of`): всё, что прибавилось в трюме; расходники (заряды/паста/бустеры) —
  по свежести пары (0.5.1, `cargo::fresh_pair`, порог `FRESH_BEFORE_S` = 15 мин): настоящая копия «до» не раньше 15 мин
  до входа, «после» ≤ 5 мин после выхода, между ними не начинался и не кончался другой забег — перезарядиться было
  негде, их рост тоже лут по Jita (заряд — минус вернувшийся из оружия при смене заряда, не больше заряженного по
  фиту, как в `supplies::consumption`), `RunLoot.fresh = true`; иначе (копия «до» старше 15 мин или сравнение с
  предыдущей копией) их рост — перезарядка/переложено, не лут. UI: подпись источника лута «свежая копия до входа…» /
  «…перезарядка, не лут». Миграция `user_version=4` пересчитывает по старому правилу (без свежести); филамент — сожжён ровно один (выбор — среди видов, что были в трюме «до», иначе среди
  убывших), для его вида выпало = прирост + 1 (сгорел и выпал такой же — лут +1), рост других видов — лут;
  мутированные, чертежи, книги, материалы, прочее — по Jita (пакетно, `PriceSource`), без цены — в списке «без
  цены», в сумму 0. Убыль расходников (`supplies::consumption`) по Jita — `RunLoot.supplies`, минус в итоге забега,
  «Сегодня», профите и статистике (ESI их не видит — входят всегда). Классификация абисс-групп для копий не
  нужна (для окон ESI — как раньше). Миграция `user_version=4`: забеги по копиям пересчитаны по этому правилу; у
  копий 0.1.0 (только абисс-классы + расходники) — филаменты и расходники, прочий лут неизвестен (`partial`); цены —
  из прежнего лута забега и кэша `prices` (без сети).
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
  счёта нет; в день добавляется только то, чего в копии не было. Забеги до точки отсчёта ESI не добавляются, только если
  включена оценка по истории (она покрывает этот период). Расходники забега — всегда (ESI их не видит).
- `DayDetail.clipboard` / `clipboard_runs` — сколько ещё ждёт ESI. Кэш «Сегодня» (10 с) сбрасывается после копии трюма
  и синхронизации ESI (`Engine::invalidate_today`). `ProfitReport.has_data` — есть снимок ассетов **или** копии трюма.

## Расход зарядов и расходников (`crates/abyss-core/src/supplies.rs`)

- **Что считается** (`consumable_kind`): категория 8 «Charge» (вортон-заряды/Condenser Pack, патроны, ракеты,
  кап-бустеры, скрипты); Nanite Repair Paste — группа 916 (по ESI тоже категория 8), но правило явное, по
  группе/названию (`paste`); бустеры — группа «Booster» (`booster`). Тип известен только по имени (группа 0, детали
  не получены) — по названию (`consumable_kind_by_name`: Nanite Repair Paste, Cap Booster, «… Condenser Pack/Ultra/
  Charge S|M|L», ракеты/торпеды, «… Script» — заряды; «… Booster», «… Dose», «… Pill» — бустеры). По Jita —
  минус в итоге забега («расходники −X»).
  Копия трюма хранит и расходники (классы `charge|paste|booster`, `CargoCopy.consumables = true`; у копий прежних
  версий `false` — расход по ним неизвестен, «сколько есть» — из ESI);
  типам, известным только по имени, при копии запрашиваются детали (≤ 60 за копию, дальше — справочник).
- **Расход за забег** — по той же паре копий, что лут (`cargo::pick_pair`): убыль каждого расходника → таблица
  `run_consumables(run_id, json)`. Рост — не расход (при свежей паре — лут, см. «Лут по паре копий», иначе
  докуплено/переложено). Убыль лута/филаментов/модулей — не расход.
  Смена заряда: рост заряда, который по фиту забега был в оружии (не больше заряженного), вычитается из убыли
  других зарядов (снятые вернулись в трюм, новые остались в оружии); фит неизвестен — не вычитается.
- **Статистика** (`use_stats`): по (корабль или фит, тир, тип) — среднее, максимум, p90 (nearest-rank), число
  забегов с парой копий (забег без убыли типа — 0). «Статистика → Расход за забег» — по кораблю и тиру.
- **«Сколько есть»**: последняя копия трюма, если она после последнего забега и с расходниками; иначе ESI —
  `ship_items` корабля последнего забега с флагом `Cargo` («по данным API на HH:MM»). Заряжено в оружие —
  `charge.qty` модулей фита забега.
- **Предупреждение** (`check_supply`): группа с откатом — фит → корабль (ESI, иначе из фита) → любой корабль этого
  тира → все забеги с копиями: первая, где ≥ 3 забегов, иначе с наибольшим числом; `Readiness.supply_group(_label)`,
  на «Сейчас» под зарядами — «по N забегам с копиями до/после (группа) · за 7 дней с копиями X из M». Тир — «сейчас
  жгу», иначе тир последнего забега. (0.1.0: при неизвестном корабле последнего забега — ESI `/ship/` не ответил
  или нет права — статистика не считалась вовсе, всегда «мало данных (0/3)».) Нужно = максимум (при ≥ 5 забегах — min(p90 × 1.1, максимум)) − заряженное
  в оружие (бустеры не вычитаются); в трюме меньше → «⚠ <заряд>: максимум тратил N за забег, в трюме M (+L в
  оружии) — может не хватить». Меньше 3 забегов — «мало данных (N/3)». Показ: чек-лист «Сейчас» и одна строка
  (самая большая доля нехватки) в оверлее у персонажа не в абиссе.
- **Оверлей после забега**: персонаж не в абиссе, последний забег ≤ 15 мин назад — строка «Лут +X · филамент −Y
  · расходники −S · итог +Z» (лут известен) или «ждём копию трюма» / «ждём синхронизацию ESI». Клик по строке комнаты — мобы с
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
  **Не больше 3** (`model::MAX_PARTY`, 0.6.0): в абисс входит максимум три корабля (фрегаты — до 3, эсминцы — до 2,
  крейсер — 1). `set_run_share` приводит значение к 1..=3 (`clamp_party`); `party.size` > 3 из старых данных при
  чтении становится 3 (`deserialize_with`), так же считаются доля и `group_size` пакета обмена. Оверлей — кнопки 1 2 3.
- **Доля**: `RunLoot.isk_mine` = (общий итог группы / окон при `split`, иначе свой) × свои окна / `party.size`;
  `share_label` «1/3». Разница с `isk_net` — поправка дня (`ProfitBreakdown.shared`, `DayDetail.share_adjust`) в
  «Сегодня», `get_profit`, `by_day`, ISK/ч по тирам/фитам. В «Забегах» — переключатель группы и «Делили лут: 1 2 3».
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

## Обмен результатами (0.3.0)

По желанию, анонимно, по умолчанию выключен. Сервер — Abyss Helper Server (закрытый), API v1. **Все запросы к серверу —
из Rust** (`src-tauri/src/share.rs`; CORS приватных маршрутов закрыт, сетевых прав у JS нет).

- `Settings.sharing = { enabled: bool /* false */, server_url: string /* "" — встроенный */, mode: "ask"|"always"|"off"
  /* ask */, blocks: { combat, fit, loot } /* все true */, display_name: string|null }`, serde default (старые поля
  `sharing_enabled/share_anonymous/share_server` отбрасываются). `enabled`/`display_name` ставит Rust (подключение, имя).
  Формат с 0.3.0 не менялся. **Режим в интерфейсе (0.6.0)** — три радиокарточки: «Не делиться» (`off`, и всегда,
  пока сервер не подключён: `enabled = false` ⇒ ничего не уходит, какой бы `mode` ни был записан), «Спрашивать после
  каждого забега» (`ask`), «Автоматически» (`always`). `enabled` по-прежнему значит «ключ сервера выдан»; при `off` и
  подключённом сервере работает только ручная отправка. Блоки `blocks` («Что входит в отправку») выбираются
  независимо от режима и подключения.
- Адрес: `server_url`, иначе встроенный `SHARE_SERVER_URL` (build.rs; env или `src-tauri/share_server_url.txt`).
  Только `https://`, `http://` — только 127.0.0.1/localhost; без логина/запроса/якоря; перенаправления не выполняются.
- **Подключение** `share_connect({charId, mode?})` — при первом выборе режима, отличного от «Не делиться» (`mode` —
  выбранный), или при первой ручной отправке (`mode: "off"` — подключение само ничего не включает); до вызова UI
  показывает текст «что произойдёт» (`ShareConnectBox`: токен один раз → ключ сервера → псевдоним → что будет дальше в
  этом режиме). `mode` (если задан: `off|ask|always`) записывается в `sharing.mode` вместе с `enabled = true`. Access-токен персонажа (`EsiService::access_token`, с обновлением) уходит
  **один раз** в `POST /v1/auth/eve` → `api_key` + псевдоним. Ключ — `share_key.json` в app_data, `protect`/`unprotect`
  из `esi/tokens.rs` (DPAPI), привязан к адресу сервера (другой адрес — «не подключено»). Прежний ключ отзывается;
  `created` или другой персонаж — локальные отметки очереди сбрасываются. `share_disconnect` — `DELETE /v1/auth/key`,
  `share_set_name({name|null})` — `PATCH /v1/me` (409 → `name_taken`, 422 → `name_invalid: …`), `share_me` —
  `GET /v1/me`, `share_delete_me` — `DELETE /v1/me` (+ ключ и очередь локально), `share_open_site` — сайт (opener).
  Ошибки — коды: `no_server`, `bad_server_url`, `not_connected`, `unauthorized: …`, `forbidden`, `rate_limited`,
  `unavailable`, `network: …`, `server: HTTP n …`, `esi: …`, `not_shareable` (UI переводит, хвост — `data-raw`).
- **Пакет** — `abyss_core::share::build_packet(run, fit, blocks)` / `Store::share_packet(run_id, blocks)`: `run_uuid`
  = id, `started_hour` = начало вниз до часа (`…T14:00:00Z`), `duration_s` (≤ 1500), `status` (`active` — не
  отправляется), `tier`, `weather` (5 типов) / `weather_level`, `ship_type_id`, `ship_name`; `rooms` ≤ 3: `idx`,
  `spawn`, `duration_s`, бой (если блок и в комнате есть урон): `dmg_out/in`, `neut_gj`/`scrams` (сумма по NPC),
  `threats` (известные виды, ≤ 16/32: факты журнала `source=log` — как в `RoomSummary.threats` — **плюс, с 0.6.1,
  по справочнику `npc_ref` (`source=ref`)** для врагов комнаты (`enemy_stats` + `enemies`): сетки, дампы, дизрапторы,
  пейнтеры, ремонт своих и скрам/нейт мобов, не попавших в журнал; в истории забега справочных строк нет — их
  добавляет `share::threats` при сборке пакета; порядок — `npc_ref::PRIORITY`, журнал раньше справочника),
  `enemies` (≤ 64, только NPC); `fit` (блок, `fit_hash` забега, тот же корабль):
  модули/заряды/мутированные (≤ 8 атрибутов), дроны, трюм, EFT («[Корабль, Abyss XXXX]»); `loot` (блок, attribution ≠
  pending): предметы с type_id > 0 (псевдо-id строк копии без типа не уходят), ISK лута/филамента/расходников, `source`;
  `group_size` = max(ответ «сколько делили», свои окна), `share` — доля (с лутом). **Достоверность тира (0.6.1)**:
  `tier_source` — откуда тир: `cargo` | `esi` | `log` (Овермайнд в журнале) | `manual` | `recent` | null, и
  `filament_type_id` — type_id филамента по таблице `tiers::FILAMENT_TYPE_IDS` (7 тиров × 5 погод), если филамент
  забега известен (см. «Достоверность тира» ниже). **Группа (0.6.1)**: у
  группового забега (`group_size` 2–3) — ещё `group_uuid` и `group_known`; у соло этих полей в пакете нет. `group_uuid` — случайный UUID v4
  (`Store::group_uuid(key)`, таблица `group_uuids(key PK, uuid)`): ключ — `group_id` группы своих окон (один на
  все окна забега; заводится в `regroup`, при смене `group_id` — окно с более ранним входом записано позже —
  переезжает на новый ключ) или id забега, если свой персонаж один в чужой группе (ответ «Делили лут: 2/3»).
  Ни из персонажей, ни из времени не выводится, хранится локально — пересборка пакета его не меняет.
  `group_known` — сколько участников группы — свои окна в этой программе (1..=`group_size`). Больше 3 своих окон,
  вошедших разом (несколько флотов), — `group_size` > 3 без `group_uuid`: сервер в групповую статистику не берёт.
  **Лут группы не задваивается**: `loot` каждого окна — только его собственный трюм/ESI (`isk_loot`, `isk_burned`,
  `isk_supplies`, предметы — как есть, без деления); «делить поровну» (`group_split`) и доля меняют только `isk_mine`
  в программе и в пакет не попадают. Филамент — у того окна, которое его сожгло. `share` = свои окна /
  `party.size` (одинаковая у всех своих окон; только при чужих игроках в группе и с лутом) — «какая часть лута,
  лежащего в своих трюмах, осталась пользователю». Сервер складывает лут окон одного `group_uuid` одного аккаунта.
  Если лут прислали не все свои окна (у окна ещё «ждём синхронизацию»), сервер оценивает лут флота как сумму ×
  своих окон / окон с лутом и помечает оценкой. Из-за справочных угроз пакеты забегов с боем от 0.6.0 отличаются:
  после обновления забеги последних 48 ч (`REFRESH_HOURS`) один раз переотправятся — сервер заменит их целиком.
  Имена чистятся как на сервере
  (строгий набор символов, не `[]()<>{}|@*`, не похоже на систему/станцию/регион) + исключаются имена своих
  персонажей, `party.others`, система входа. Никогда: `entry_system`, `char_*`, `party`, `ship_item_id`, `taken_at`,
  корпорации. `client_version` добавляет оболочка при отправке.
- **Очередь** `share_queue(run_uuid PK, payload, attempts, last_error, status queued|sent|error|declined, blocks,
  next_at, updated_at, sent_at)`. Поток `share-sync` (своё соединение SQLite) раз в 30 с / по `wake`: `always` —
  ставит забеги, закончившиеся ≤ 60 мин назад и не решённые; пересобирает пакеты строк за 48 ч по их блокам — изменился
  (лут pending → exact/clipboard, досохранён фит, тир, доля) → снова `queued` целиком; отправка `POST /v1/runs`
  (Bearer), ≤ 20 за проход: 2xx → `sent` (если пакет не пересобрали за время отправки), 429 → `Retry-After`, 5xx/404/
  сеть → бэкофф 30 с·2ⁿ ≤ 1 ч (проход прерывается), 400/413/422 → `error` без повтора, 401 → «нужно переподключить
  обмен» (`ShareInfo.reconnect`), 403 → `forbidden`. Событие `share_changed`.
- **Вопрос** (режим `ask`, ключ действует): `Snapshot.share_ask = { run_ids, chars, ended_at, duration_s, ship_name,
  tier, weather }` — забеги персонажей не в абиссе, закончившиеся ≤ 120 с назад, без строки в очереди (свои окна —
  одним вопросом). Оверлей: «Поделиться забегом? [Всё] [Без лута] [Нет] [Всегда]» → `share_answer({ runIds, answer:
  "all"|"noloot"|"no"|"always" })` (`no` — `declined`; `always` — ещё и режим); 2 мин без ответа или вопрос пропал —
  «Нет». «Забеги»: значок ↑✓/↑…/↑!/↑· (отправлен / в очереди / ошибка / не отправлялся — `declined` тоже;
  `share_statuses() → { run_id: { status, error, sent } }`) — только при подключённом сервере.
- **Ручная отправка (0.6.0)**: в деталях завершённого забега — «Поделиться…» / «Повторить…» / «Отправить заново…»
  (всегда, в любом режиме) → окно `ShareRunDialog` (`ui/src/main/ShareRun.tsx`): галочки блоков именно для этого
  забега (по умолчанию `sharing.blocks`, настройки не меняются), предпросмотр — `share_preview({ runId, blocks }) →
  { packet }` (тот же `Store::share_packet` + `client_version`; без сети и без подключения; `not_shareable` — забег
  идёт): строка по каждому блоку (данные / «не входит» / «нет данных») и раскрываемый JSON пакета; «Отправить» —
  `share_send({ runIds, blocks })` (`share_enqueue` с этими блоками: они запоминаются в `share_queue.blocks` и
  действуют при пересборке; `not_connected` / `no_server` / `not_shareable`), «Отмена». Сервер не подключён — в окне
  блок подключения («Подключить и отправить», `share_connect(charId, "off")` → `share_send`). Уже отправленный забег
  отправляется заново — сервер заменяет его целиком. **Отзыва одного забега нет**: в API сервера есть только
  `DELETE /v1/me` (всё) и `DELETE /v1/auth/key` — в клиент не добавлялся.
- «Настройки → Обмен результатами»: «Когда делиться» (три карточки, `role="radio"`), блок подключения при первом
  выборе, «Что входит в отправку» (галочки + «уходит всегда» + «никогда не уходит: системы, имена, флот, точное
  время»), при подключённом сервере — «Вы на сервере как Pilot-7F3A», имя, счётчики, «Посмотреть общую статистику»,
  «Что хранится», «Отключить от сервера», «Удалить мои данные на сервере» (подтверждение); экспорт JSON. Адрес
  сервера — только встроенный в сборку, поля для него нет.
- Предпросмотр (`ShareRunDialog`): у группового забега — «группа: N (своих окон здесь: K)» (`share-preview-group`),
  `group_uuid`/`group_known` видны в JSON пакета.
- Проверки: `cargo test -p abyss-core --test share` (пакет без систем/имён, блоки, очередь, поздний лут, ручная
  отправка с блоками забега = предпросмотр; группа: один случайный `group_uuid` на все окна, `group_known`, лут
  каждого окна свой, стабильность при пересборке, один участник чужой группы, у соло полей нет); `ui/e2e/share.spec.ts` (три режима, подключение, ручная отправка);
  `src-tauri/tests/share-e2e.sh` — сквозная против настоящего сервера (временная база, тестовый JWKS по HTTP).

## «Поддержать ISK» (0.3.0)

Ненавязчиво: ссылка внизу боковой панели главного окна (`DonateLink`) и строка внизу «Настроек» (`DonateRow`); не в
оверлее, без всплывающих окон и напоминаний. `donate_info() → { character_name, boosty_url, github_sponsors_url }`:
константы сборки (`src-tauri/build.rs`: имя персонажа для донатов, ссылки Boosty / GitHub Sponsors), чего нет —
из `GET /v1/site` сервера обмена (если адрес задан; кэш на сеанс); ссылки только https; нет имени — ничего не
показывается. Панель: «Поддержать проект ISK: перевод персонажу <Имя> в игре. Хочешь анонимно — напиши в причине
anon», «Открыть в игре» — `donate_open_in_game({charId})`: id по имени `POST /universe/ids/` (кэш), `POST
/ui/openwindow/information/?target_id=` с токеном персонажа; права `esi-ui.open_window.v1` (`OPTIONAL_SCOPES`, не в
основном входе) нет — сначала инкрементальный вход EVE SSO (текущие права + основной набор + это), ответ `true`;
ошибки `not_in_game: …`, `need_scope`, `not_found`; «Скопировать имя» (`navigator.clipboard`); Boosty/GitHub —
`donate_open_link({kind})` (адрес из Rust, не из JS).

## Мультибокс (0.4.0, только Windows)

Аналог EVE-O Preview для полёта в абисс несколькими окнами EVE на одном ПК (например, тремя Нергалами).

**ЖЁСТКОЕ ПРАВИЛО (бан от CCP).** Программа НИКОГДА не отправляет в клиенты EVE клавиши, клики, движение курсора,
не использует SendInput / keybd_event / mouse_event / PostMessage / SendMessage с вводом в окна EVE, не применяет
«трюки» с имитацией нажатий для смены фокуса и не повторяет действия в нескольких окнах. Разрешено только:
живые миниатюры окон (DWM: `DwmRegisterThumbnail` / `DwmUpdateThumbnailProperties` — только картинка) и, по нажатию
пользователя (его глобальная горячая клавиша или клик по миниатюре), сделать окно активным (`ShowWindow(SW_RESTORE)`
для свёрнутого + `SetForegroundWindow`) — смена фокуса окна, не ввод в игру. **Одно нажатие пользователя — максимум
одно переключение окна** (`multibox::switch_to` — единственное место; защита от дребезга 120 мс). Правило
продублировано в комментариях `src-tauri/src/multibox/{mod,win32}.rs`, в разделе UI и в README; тест
`crates/abyss-core/tests/multibox_no_input.rs` проверяет, что в коде оболочки нет API ввода.

**Устройство.**
- Ядро `crates/abyss-core/src/multibox.rs` (без Win32, тесты на любой ОС): `parse_title` («EVE - Имя» → персонаж,
  «EVE» → экран входа, остальное — не клиент), `link_windows` (окно ↔ персонаж логов по имени без учёта регистра),
  `CombatLog` (журнал боя персонажа за 30 с — ведётся в `Tracker` всегда, не только в абиссе; облака погоды и маяки
  не считаются), `mark_other_target`, `most_hit`, `cycle_list` / `cycle_next`, `fit_rect` / `snap_height` /
  `default_rect`, `norm_hotkey`.
- Оболочка `src-tauri/src/multibox/`: `win32.rs` (cfg(windows), без типов Tauri; `windows-sys` 0.59: EnumWindows,
  заголовок/класс `trinityWindow`/процесс `exefile.exe`, IsIconic, GetForegroundWindow, SetForegroundWindow,
  ShowWindow, GetClientRect, DWM), `stub.rs` (не Windows — «не поддерживается»), `mod.rs` — поток `multibox`
  (150 мс): окна EVE, связь с персонажами и бой (`Engine::combat_now`, без базы; движок занят — прошлые данные),
  какие миниатюры нужны, создание/удаление окон-хостов, свойства DWM, видимость (`SW_SHOWNOACTIVATE` — не отбирать
  фокус у игры), событие `mb_state`. Окна Tauri создаются/двигаются без блокировки состояния мультибокса (иначе
  взаимная блокировка с главным потоком).
- Окно-хост — окно Tauri без рамки на миниатюру. DWM рисует миниатюру поверх своей области окна (её сообщает HTML,
  `mb_thumb_slot`, физ. px; окно EVE вписывается с сохранением пропорций), поэтому подписи — в полосах сверху (имя,
  «скрам»/«нейт», −урон по нему/с, свой урон/с) и снизу («⌖ цель · N с», «другая цель»), рамка — вокруг (активное
  — акцент, бьют/скрам/нейт — красная). Мышь получает HTML: клик без сдвига — `mb_thumb_click`, сдвиг > 4 px —
  `mb_thumb_drag` (`start_dragging`), уголок — `mb_thumb_resize` (`start_resize_dragging`). Права JS: только
  `core:event:default` (`capabilities/thumb.json`, окна `mbthumb-*`).
- Место/размер (0.4.1): `mb::arrange` — сохранённое место персонажа или авто-раскладка рядом сверху основного монитора
  правее оверлея (`default_rect`) **в порядке круга**; от опций (поверх, закрепить, подписи, прозрачность, пропорции,
  скрывать…) не зависит (тест `options_do_not_move_thumbs`). `multibox_layout.json` (`{ "<имя в нижнем регистре>":
  {x, y, w, h} }`, физ. px экрана — `GetWindowRect`, процесс per-monitor DPI aware) пишет только Rust и только то, что
  двигал пользователь: через 500 мс после последнего перемещения/ресайза; окно стоит ровно там, куда его поставила
  программа (`rect_set`), — не запоминается; «закреплено» и экран входа — возвращаются на место. С `keep_ratio` высота
  подгоняется (`snap_height`). Монитор отключён — авто-место. Смена порядка (те же окна) — `mb::reorder_layout`
  (по текущим местам): i-я по новому порядку встаёт на место i-й по старому (обмен двух окон — обмен миниатюр); никто
  не двигался вручную — так же меняются авто-слоты (`mb::reorder_slots`). Номер в порядке — `EveWindow.order` (на
  миниатюре и в списке).
- Без прыжков (0.5.1): `mb::place(items, saved, prev_slots)` — у миниатюры без сохранённого места свой **авто-слот**
  (`Inner.slots`, метка окна → номер слота `default_rect`), он держится, пока миниатюра есть; новая — первый свободный
  слот по порядку (не занятый и не перекрытый сохранённым местом показанной миниатюры). Окна экрана входа / загрузки
  («EVE») миниатюрой не показываются (`MultiboxSettings.show_login`, по умолчанию `false`, «Показывать окна экрана
  входа и загрузки»): окно получило имя — миниатюра создаётся сразу на сохранённом месте персонажа или в свободном
  слоте. С опцией — миниатюра экрана входа занимает слот, при входе (та же метка, HWND) переезжает только на
  сохранённое место персонажа, иначе остаётся в своём слоте. «Сбросить расположение» — слоты заново по порядку.
- Авто-раскладка (`default_rect`, 0.5.1): рабочая область основного монитора (`work_area`, без панели задач), колонки
  правее оверлея (`OVERLAY_W` = 420; не помещается ни одна — от левого края), ряды сверху вниз; сетка заполнена —
  следующий слой той же сетки со сдвигом `CASCADE` в пределах свободного места; миниатюра не выходит за рабочую
  область. Число миниатюр не ограничено (тест `many_thumbs_stay_on_screen`: 10 окон на 5 мониторах × 4 размера).
- После создания окном-хостом управляет только Win32 (`set_rect`, `set_topmost` — `SetWindowPos` с
  `SWP_ASYNCWINDOWPOS|SWP_NOACTIVATE`, видимость — `ShowWindowAsync`); сеттеры tao (`set_position`, `set_size`,
  `set_always_on_top`, `set_resizable`, `show`/`hide`) не вызываются: tao считает окно скрытым (видимость наша) и в
  `apply_diff` делает `ShowWindow(SW_HIDE)` — в 0.4.0 так миниатюры пропадали/«улетали» при смене «Всегда поверх» /
  «Закрепить» до перевключения. Стиль окна (resizable) после создания не меняется: «закреплено» — отказ команд
  перетаскивания/размера, нет уголка, сдвиг возвращается. Тест `thumb_hosts_are_not_touched_by_tao_setters`.
- «Всегда поверх» (0.4.1): окно-хост без родителя/владельца (`detach_owner` снимает, если вдруг есть) — сворачивание
  или скрытие главного окна в трей его не уводит. `set_topmost` (`HWND_TOPMOST`, `SWP_NOACTIVATE|SWP_NOMOVE|
  SWP_NOSIZE|SWP_NOOWNERZORDER|SWP_ASYNCWINDOWPOS`) — каждому видимому хосту после показа, при смене переднего окна,
  после выхода из системного окна и раз в ~0,6 с (опрос вместо SetWinEventHook — у потока нет цикла сообщений).
  Системные окна (`mb::SHELL_TRANSIENT_CLASSES`: Shell_TrayWnd, NotifyIconOverflowWindow, `#32768`,
  MultitaskingViewFrame, XamlExplorerHostIslandWindow, TaskSwitcherWnd, «Пуск»…) и «нет окна» — `shell`: видимость не
  меняется (не мигают), «поверх» пока не переустанавливается (не перекрывать меню трея и Alt+Tab).
- Видимость: миниатюра есть у каждого найденного окна EVE с `show` (по умолчанию да; `hidden_chars` оверлея не
  влияют); скрыта, если `hide_active` и это активное окно, или `hide_inactive` (по умолчанию) и на переднем плане не
  EVE и не окно Abyss Helper.
- Горячие клавиши: tauri-plugin-global-shortcut, регистрирует Rust (права JS не нужны) при запуске и при изменении в
  `save_settings`. Формат — модификаторы `ctrl`/`alt`/`shift`/`super` + `KeyboardEvent.code` («ctrl+shift+Digit1»,
  «F1», «Numpad3»). Ошибки (`MbState.hotkey_errors`): `invalid`, `reserved` (Ctrl+Shift+A/O оверлея), `duplicate`,
  `taken: …` (занята другой программой). Действия: персонаж — его окно; `next`/`prev` — по кругу (`order`, затем
  остальные по алфавиту; активно не EVE — первое/последнее); `hit` — больший урон за 5 с, никого не бьют — скрам/нейт,
  иначе ничего. Уже активное окно не переключается.
- Подписи (`CharCombat`, всё из Gamelogs): `hit` — урон по персонажу за 5 с (`in_dps` = урон/5), `scram`/`neut` — за
  12 с (сообщения раз в цикл модуля), `out_dps` — свой урон за 10 с; цель — серия попаданий одним оружием по одному
  имени, пауза > 8 с или другая цель — новая серия; «стреляет сейчас» — последнее попадание ≤ 6 с назад; основное
  оружие — больше урона за 10 с (дроны по другой цели не сбивают серию дезинтеграторов); `other_target` — у
  большинства (≥ 2, без ничьей) одна цель, у этого другая. Журнал не различает одноимённых NPC — «одна цель» по имени.

```ts
type CharCombat = { in_dps: number; hit: boolean; scram: boolean; neut: boolean; target: string | null;
  target_s: number; out_dps: number; other_target: boolean };
type EveWindow = { id: number /* HWND */; title: string; name: string | null /* null — экран входа */;
  char_id: number | null /* логи персонажа */; minimized: boolean; active: boolean;
  thumb: string | null /* метка окна-миниатюры */; combat: CharCombat | null };
type MbState = { supported: boolean; enabled: boolean; windows: EveWindow[]; foreground: "eve" | "ours" | "other";
  opacity: number; labels: boolean; locked: boolean;
  hotkey_errors: { hotkey: string; action: string /* char:<имя> | next | prev | hit */; error: string }[] };
type MultiboxSettings = { enabled: boolean /* false */; opacity: number /* 0.9, 0.2..1 — DWM opacity */;
  always_on_top: boolean /* true */; locked: boolean /* false */; hide_active: boolean /* false */;
  hide_inactive: boolean /* true */; keep_ratio: boolean /* true */; labels: boolean /* true */;
  show_login: boolean /* false — 0.5.1: миниатюры окон экрана входа/загрузки */;
  width: number; height: number /* 320×210 — новая миниатюра, физ. px */; order: string[];
  chars: { name: string; show: boolean /* true */; hotkey: string | null }[];
  hotkey_next: string | null; hotkey_prev: string | null; hotkey_hit: string | null };
```

Вкладка «Мультибокс» (`ui/src/multibox/MultiboxTab.tsx`): правило, «Окна EVE» (подпись «Порядок — для переключения
по кругу и расстановки миниатюр», номер и порядок ↑↓, персонаж и «логи найдены /
логов нет — только имя / экран входа», чипы активно/свёрнуто/миниатюра/бьют, цель, «показывать миниатюру», своя
клавиша, «Перейти»), «Миниатюры» (опции, непрозрачность, «Сбросить расположение»), «Горячие клавиши» (запись:
клик → сочетание; Esc — отмена, Backspace/Delete — очистить; Ctrl+Shift+A/O и повтор отклоняются сразу). Миниатюра —
`ui/src/multibox/Thumb.tsx`. Мок: `?mb=on|calm|unsupported`, окна Main/Alt/Third Pilot + экран входа; в
`window.__mbSwitches` — переключения, `window.__mbSlot` — область миниатюры.

Не проверено автоматически (только Windows, руками — [docs/BUILD.ru.md](docs/BUILD.ru.md), «Ручная проверка на Windows → Мультибокс»): поиск окон,
DWM-миниатюры поверх прозрачного окна WebView2, смена переднего окна (Windows разрешает её процессу, получившему
последний ввод пользователя, — наш хоткей/клик), позиции на нескольких мониторах и с масштабом ≠ 100 %.

## Системы (0.5.0, `crates/abyss-core/src/systems.rs`, `ui/src/main/SystemsTab.tsx`)

Вкладка «Системы»: спокойные хайсек-системы для абисса вокруг базы. Всё — только локально; в обмен не уходит
(пакет забега `entry_system` не содержит — `share.rs` не менялся).

- **Карта** — вшита: `crates/abyss-core/data/map.json` (`include_str!`, разбор один раз, `systems::map()`).
  Генератор `tools/gen_map.py` (построчный разбор YAML SDE: `universe/eve/**/solarsystem.yaml` — id, security,
  звёздные врата → соседи; `constellation.yaml`/`region.yaml`; имена — `bsd/invNames.yaml`; станции —
  `bsd/staStations.yaml`). Источник — SDE CCP «Uprising V21.03» из npm `eve-online-sde@126.6.18` (поле `source` и
  дата `generated` в файле). Формат: `{source, generated, regions{id:name}, constellations{id:name},
  systems:[[id, name, sec, region_id, constellation_id, flags, [соседи]]]}`, flags: 1 — NPC-станция, 2 — Pochven.
  Только k-space: без вормхолов/абисса, Jove-регионы без врат отброшены, Pochven помечен (в поиск и таблицу не попадает).
  Сетевой фолбэк карты не нужен — ни одного запроса за картой.
- **Security**: `display_sec` — округление до 0.1 (с допуском, 0.45 → 0.5), 0.0 < sec < 0.05 → 0.1; хайсек —
  отображаемый ≥ 0.5. Цвета — как на карте EVE (`ui/src/systemsModel.ts`).
- **Расстояние** — BFS по вратам от базы до `radius` (1..15); `highsec_route` — соседи только хайсек (база может быть любой).
- **Активность** — ESI без авторизации: `GET /universe/system_jumps/` (`ship_jumps`), `GET /universe/system_kills/`
  (`ship_kills`, `pod_kills`, `npc_kills`) — по всем системам за последний час; отсутствующая в ответе система = 0.
  Поток `systems-sync` (src-tauri, своё соединение SQLite) раз в минуту вызывает `systems::sync`: вид запрашивается,
  когда наступил `sys_poll.next_at`; следующий — `max(Expires + 30 с, сейчас + 60 мин)` → в любом окне 60 мин не
  больше 2 запросов. Тот же `Last-Modified`, что у последнего снимка, не сохраняется. Ошибка — повтор не раньше чем
  через 15 мин. `Settings.systems.collect = false` — не опрашивается. Тест бюджета — `tests/request_budget.rs`
  (`request_budget_systems`: 6 часов опроса раз в минуту → 12 запросов, по 2 в час; карта — 0 запросов).
- **Хранение** (миграция `PRAGMA user_version = 5`): `sys_hours(kind 'jumps'|'kills', hour = Last-Modified UTC,
  fetched_at, data BLOB)` — LE: jumps `(id u32, jumps u32)…`, kills `(id u32, ship u32, pod u32, npc u32)…`; только
  хай/лоу (отображаемый sec ≥ 0.1), только ненулевые; хранится 30 дней (чистка при записи). `sys_poll(kind,
  last_modified, expires, next_at, last_at, error)`.
- **Агрегаты** (`History`, снимки за 7 дней): «за час» — самый свежий снимок, если ему ≤ 2 ч (иначе `null`);
  прыжки — среднее в час по снимкам за 24 ч / 7 дней; суда — сумма за 24 ч / 7 дней; капсулы, NPC — за 24 ч.
  `Coverage` — сколько часов накоплено (UI: «Данные за 3 ч из 24 · за 7 дней — N ч»).
- **Оценка спокойствия** `calm = clamp(100 − J/2 − 5·K − 2·P, 0, 100)`, округлено; J — прыжки/ч (среднее 24 ч, нет —
  последний час), K/P — суда/капсулы за 24 ч (сумма по накопленным часам); NPC не штрафуются; нет J → `null`.
- **Свои забеги** — `runs.json.entry_system` (система входа из логов) → число забегов по имени системы (★N в таблице).
- **Тихие часы** `system_hours` — за 30 дней по часу UTC начала окна (`Last-Modified − 1 ч`): среднее прыжков,
  уничтожений (суда + капсулы) и NPC; UI переводит в местное время, зелёным — 3 самых тихих часа.
- **«Пилоты в космосе / на станциях»** через ESI недоступны — в UI не обещаются; подсказка: ориентир — прыжки.

```ts
type SystemsQuery = { base: number | null; radius: number /* 5 */; only_highsec: boolean /* true */; min_sec: number | null;
  only_station: boolean; highsec_route: boolean };
type SystemsSettings = SystemsQuery & { collect: boolean /* true */; route_char: number | null /* 0.6.0: кому ставить маршрут */ };   // Settings.systems (плоский JSON)
type SystemHit = { id: number; name: string; sec: number /* отображаемый */; region: string };
type SystemRow = { id; name; sec; sec_raw; region; constellation; jumps_from_base; station: boolean;
  jumps_1h; jumps_avg_24h; jumps_avg_7d; ships_1h; ships_24h; ships_7d; pods_1h; pods_24h; npc_1h; npc_24h; // number | null
  calm: number | null; my_runs: number };
type SystemsView = { base: SystemHit | null; rows: SystemRow[];
  coverage: { jumps_24h; jumps_7d; kills_24h; kills_7d; jumps_30d; first_at: string | null; fresh_jumps: boolean; fresh_kills: boolean };
  poll: { kind: "jumps" | "kills"; last_modified; expires; next_at; last_at; error: string | null }[]; // UTC ISO
  map_source: string; map_generated: string };
type SystemHours = { id; name; total: number /* часов истории */;
  hours: { hour: number /* UTC */; jumps; kills; npc: number | null; samples; kill_samples: number }[] };
```

UI: база (поиск, стрелки/Enter), радиус, «только хайсек», мин. sec, «только со станцией», «маршрут только через
хайсек», «собирать активность»; таблица с сортировкой по любой колонке (пустые — в конце); клик — мини-график по
часам суток. Мок: `?sys=fresh|none`, карта — кусок вокруг Dodixie (`ui/src/mockMap.ts`). e2e — `ui/e2e/systems.spec.ts`.

**«Маршрут в игре» (0.6.0).** Кнопка в строке таблицы (значок, `sys-route`) и в раскрытой карточке (`sys-route-detail`).
`systems_route({ systemId, charId }) -> RouteDone { logged, char_id, char_name, system }`: система — только из вшитой
карты (`bad_system`); нет права `esi-ui.write_waypoint.v1` — инкрементальный вход EVE SSO (как у «Поддержать ISK»,
`logged = true`; маршрут ставится тому персонажу, которым вошли); затем **ровно один запрос** `POST
/ui/autopilot/waypoint/?destination_id=<id>&clear_other_waypoints=true&add_to_beginning=false` с токеном персонажа
(`abyss_core::esi::set_waypoint`, без повторов). Коды ошибок: `need_scope` (401/403), `not_in_game: HTTP n` (клиент
игры не ответил), `bad_system: HTTP n` (400/404/422), `rate_limited` (420/429), `network: …`, `esi: …` (токен) —
интерфейс переводит, хвост показывает как есть. ESI не всегда сообщает, что персонаж не в игре, — в тексте успеха
есть оговорка. Права ещё нет — интерфейс сначала объясняет и спрашивает («Продолжить» / «Отмена»), запроса до этого
нет. `systems_route_info() -> RouteInfo { chars: [{ char_id, name, granted }], default_id }` — персонажи с
действующим входом; по умолчанию (`esi::pick_route_char`): запомненный выбор `Settings.systems.route_char` → персонаж
активного / последнего активного окна EVE (`multibox::last_eve_char`, только Windows) → чей клиент последним писал
логи (`Engine::chars_last_seen`) → первый. Несколько персонажей — выбор «Маршрут ставить» (сохраняется в
`systems.route_char`; после удачного запроса его пишет и Rust). Тесты: `crates/abyss-core/tests/route_waypoint.rs`
(адрес, один запрос, коды ошибок, выбор персонажа), мок `?route=fail|net|noscope`, `?esi=two`.

## Логи

Папка логов содержит `Chatlogs/` (UTF-16 LE) и `Gamelogs/` (UTF-8). По умолчанию `Documents\EVE\logs`;
у пользователя логи могут лежать в другом месте — путь настраивается. ID персонажа — суффикс имени файла.

## Достоверность тира и погоды (0.6.1)

Чтобы общую статистику нельзя было исказить выставленным вручную тиром, программа определяет тир и погоду сама везде,
где это возможно, и достоверный источник **перекрывает ручной выбор**. `RunSummary.tier_source`, по убыванию
достоверности (`tiers::source_rank`):

1. `cargo` — копии трюма до/после забега (`cargo::run_loot_of`): между копиями убыл филамент **ровно одного вида** —
   сожжён он, что бы ни было выбрано в «сейчас жгу» / тире забега (`RunLoot.burn_exact`; этот же филамент идёт в
   `burned` лута). Убыли нет (сгорел и выпал такой же) или убыло несколько видов — трюм ничего не доказывает, работает
   прежний выбор по подсказке, источник не меняется. `Store::apply_cargo_tier` ставит тир и погоду по названию
   филамента.
2. `esi` — окно между снимками ассетов (`tier_store::assign`): забег с заявленным филаментом (ручной выбор) забирает
   свой вид, если он в окне есть, — источник становится `esi` (подтверждён); вида в окне нет, а сожжён один
   подходящий — тир по ESI вместо ручного; видов несколько — ручной выбор остаётся (варианты).
3. `overmind` — Овермайнд в журнале боя (у каждого тира свой): тир — его; ручной выбор того же тира даёт погоду и
   филамент (источник остаётся `overmind`), выбор другого тира отбрасывается (трекер, живой забег и запись забега).
4. `manual` — «сейчас жгу» / правка забега; `recent` — только у живого забега.

Правка вручную (`Store::set_run_tier` → `false`, если отказано): тир по сожжённому филаменту (`cargo`/`esi`) не
меняется и не сбрасывается; по Овермайнду — можно выбрать только погоду того же тира. UI («Забеги» → тир): у
`cargo`/`esi` вместо сетки филаментов — «Тир и погода определены по сожжённому филаменту — вручную не меняются»
(`runs.fil_locked`), у Овермайнда — подсказка `runs.fil_log_lock`. Повторный разбор логов (`upsert_run`) более
достоверный сохранённый тир не затирает.

Группа своих окон: филамент сжёг один персонаж — его тир и погода (`cargo`/`esi`) переходят на все окна группы с
более слабым источником (`Store::propagate_group_tier`; при объединении забегов позже — `sync_group_tier` из
`regroup`); окно ESI персонажа, который филамент не жёг, тир группы не сбрасывает.

Пакет обмена: `tier_source` (`overmind` уходит как `log`) и `filament_type_id`; предпросмотр показывает «тир определён
по сожжённому филаменту: трюм / ESI», «подтверждён журналом боя» или «выбран вручную — на сайте не подтверждён».
Сервер считает подтверждёнными `cargo`/`esi`/`log`; при `STATS_ALLOW_UNVERIFIED_TIER=false` в разбивках и фильтрах
по тиру/погоде участвуют только они. Это защита от случайных и «в один клик» искажений: клиент открытый, и тот, кто
пересоберёт его или соберёт пакет вручную, может заявить любой источник — от этого на сервере остаются k-анонимность,
пороги правдоподобия и бан по персонажу.
