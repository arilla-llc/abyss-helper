// Контракт данных Rust → UI. Строго по SPEC.md.

export type Verdict = 'ok' | 'tight' | 'danger' | 'unknown';
export type RunStatus = 'completed' | 'single_room' | 'unclear' | 'active' | 'lost';

export type Snapshot = {
  now: string; // ISO локальное время логов
  chars: CharLive[];
  today: DayStats;
  logs_dir: string | null;
  logs_ok: boolean; // папка найдена и читается
  esi_sync?: EsiSyncInfo | null; // синхронизация ESI (последняя / ближайшая); null — не подключён
  asks?: Ask[]; // вопросы после забега: делить ли лут группы своих окон, сколько человек делили лут
  share_ask?: ShareAsk | null; // «Поделиться забегом?» (обмен включён, режим «спрашивать», ≤ 2 мин после выхода)
};

/** «Поделиться забегом?» — свои окна, вышедшие одновременно, одним вопросом. chars — только для показа. */
export type ShareAsk = {
  run_ids: string[]; chars: string[]; ended_at: string; duration_s: number;
  ship_name: string | null; tier: number | null; weather: string | null;
};
export type ShareAnswer = 'all' | 'noloot' | 'no' | 'always';
export type ShareMode = 'ask' | 'always' | 'off'; // off — не делиться (только вручную), ask — спрашивать, always — автоматически
export type ShareBlocks = { combat: boolean; fit: boolean; loot: boolean };
/** Обмен результатами (Settings.sharing). enabled ставит/снимает Rust (подключение/отключение). */
export type SharingSettings = {
  enabled: boolean;
  server_url: string; // переопределение адреса сервера; пусто — встроенный в сборку
  mode: ShareMode; // ask — спросить после забега (по умолчанию), always — сам, off — только вручную
  blocks: ShareBlocks;
  display_name: string | null; // копия отображаемого имени на сервере
};
export type ShareCounts = { queued: number; sent: number; error: number };
/** Команда share_info. */
export type ShareInfo = {
  builtin_server: string; server_url: string | null; server_error: string | null;
  connected: boolean; pseudonym: string | null; display_name: string | null; public_name: string | null;
  char_id: number | null; char_name: string | null; connected_at: string | null;
  reconnect: boolean; forbidden: boolean; counts: ShareCounts; last_error: string | null; last_sent_at: string | null;
};
/** Команда share_preview: пакет забега (схема сервера RunPacket) с выбранными блоками — ровно то, что уйдёт. */
export type SharePreview = { packet: Record<string, unknown> };
/** Статус забега в очереди обмена; нет записи — «не отправлялся». */
export type ShareStatus = { status: 'queued' | 'sent' | 'error' | 'declined'; error: string | null; sent: boolean };

/** Вопрос оверлея после забега. group_split — забег несколькими своими окнами: делить лут поровну или у каждого свой;
 *  party_size — похоже, был в группе с другими игроками: сколько человек делили лут. */
export type Ask = {
  kind: 'group_split' | 'party_size';
  key: string; // group_id или id забега — для ответа
  run_ids: string[];
  chars: string[]; // свои персонажи забега/группы
  others: string[]; // кого видно из других игроков (ремонт, чат флота); пусто — только факт флота
  n: number; // своих окон в группе
  ended_at: string;
};

/** Признаки группы с другими игроками и ответ «сколько делили лут». */
export type Party = {
  others: string[]; // пилоты-игроки (не свои): ремонт/перекачка, скрам по ним, чат флота
  sources: ('rep' | 'fleet_chat' | 'esi_fleet')[];
  fleet_role?: string | null; // ESI: роль во флоте
  fleet_size?: number | null; // ESI: участников (только командиру флота)
  size?: number | null; // ответ: сколько человек делили лут (вместе с пользователем)
};

/** Групповой забег своими окнами (при выдаче). */
export type RunGroup = {
  id: string; run_ids: string[]; chars: string[];
  started_at: string; duration_s: number; // от первого входа до последнего выхода
  split: 'split' | 'own' | null; // общий лут делится поровну / у каждого свой (не выбрано — как own)
  isk_net: number | null; // итог группы — по окнам, у которых лут известен
  loot_known?: number; // сколько окон учтено в isk_net
  isk_loot?: number; isk_burned?: number; isk_supplies?: number; // из чего сложился isk_net (те же окна)
  missing?: GroupLootGap[]; // окна без данных о луте — итог группы без них неполный
  per_pilot?: number | null; // split: доля каждого окна (итог / окон × доля), есть и у окна без своих данных
  outsiders?: boolean; // во флоте были чужие игроки (не свои окна)
};

/** Окно группы без данных о луте: pending — ждём синхронизацию ESI; no_esi — нет копии трюма, ESI не подключён;
 *  before_esi — забег до подключения ESI; no_copy — нет копии трюма. */
export type GroupLootGap = { run_id: string; char_name: string; reason: 'pending' | 'no_esi' | 'before_esi' | 'no_copy' };

export type EsiSyncInfo = { last_sync: string | null; next_sync: string | null }; // UTC ISO

/** Копии трюма (Ctrl+C) — подсказки в оверлее: before — «перед заходом скопируй трюм»,
 *  after — «скопируй трюм, чтобы посчитать лут», null — трюм запомнен. */
export type CargoStatus = { last_copy_at: string | null; need: 'before' | 'after' | null };

/** Событие `cargo_copy` после копии трюма. */
export type CargoOutcome = {
  kind: 'baseline' | 'run' | 'no_before' | 'in_run';
  char_id: number; char_name: string; at: string; run_id: string | null;
  isk_loot: number; isk_burned: number; isk_net: number; items: number;
  isk_supplies?: number; // расходники за забег (входят в isk_net со знаком минус)
  paired: boolean; // была копия «до входа» (иначе — сравнение с предыдущей копией)
};

export type CharLive = {
  char_id: number;
  name: string; // "Test Pilot" или "#90000001"
  system: string | null; // текущая система, null = абисс
  run: LiveRun | null; // null — не в абиссе
  last_run: RunSummary | null; // последний завершённый
  cargo?: CargoStatus | null;
  ready?: Readiness | null; // «Готов к заходу?» — только не в абиссе
  combat?: CharCombat | null; // бой «сейчас» (журнал) — подписи миниатюр мультибокса; null — боя не было 20 с
};

/** Бой персонажа «сейчас» — из игрового журнала (ничего с сервера). */
export type CharCombat = {
  in_dps: number;        // урон по нему за последние 5 с, ед./с
  hit: boolean;          // бьют (урон за 5 с)
  scram: boolean;        // скрамят (12 с)
  neut: boolean;         // нейтят (12 с)
  target: string | null; // по кому стреляет сейчас (основное оружие)
  target_s: number;      // сколько секунд подряд по этой цели (смена цели сбрасывает)
  out_dps: number;       // свой урон в секунду за 10 с
  other_target: boolean; // двое из группы бьют одну цель, а этот — другую
};

/** Окно клиента EVE (мультибокс, только Windows). */
export type EveWindow = {
  id: number;            // HWND
  title: string;
  name: string | null;   // персонаж из заголовка «EVE - Имя»; null — экран входа
  char_id: number | null; // персонаж из логов с тем же именем; null — логов нет (подписи — только имя)
  minimized: boolean;
  active: boolean;
  thumb: string | null;  // метка окна-миниатюры (mbthumb-…), если показана
  combat?: CharCombat | null;
  order?: number | null; // номер в порядке круга (1, 2, 3…): клавиши «следующее/предыдущее» и расстановка миниатюр
};

export type HotkeyError = { hotkey: string; action: string; error: string }; // error: invalid | reserved | duplicate | taken: …
export type MbState = {
  supported: boolean;    // только Windows
  enabled: boolean;
  windows: EveWindow[];
  foreground: 'eve' | 'ours' | 'other' | '';
  opacity: number; labels: boolean; locked: boolean;
  hotkey_errors: HotkeyError[];
};

export type MultiboxChar = { name: string; show: boolean; hotkey: string | null };
/** Мультибокс: программа НИКОГДА не отправляет в EVE ввод — только миниатюры и смена активного окна по нажатию. */
export type MultiboxSettings = {
  enabled: boolean; opacity: number; always_on_top: boolean; locked: boolean;
  hide_active: boolean; hide_inactive: boolean; keep_ratio: boolean; labels: boolean;
  show_login: boolean; // 0.5.1: миниатюры окон экрана входа/загрузки (по умолчанию нет)
  width: number; height: number;
  order: string[]; chars: MultiboxChar[];
  hotkey_next: string | null; hotkey_prev: string | null; hotkey_hit: string | null;
};

/** Расходник, потраченный за забег (по паре копий трюма): статистика расхода; по цене Jita — минус в итоге забега. */
export type Consumable = { type_id: number; name: string; kind: ConsumableKind; qty: number };
/** charge — категория Charge (вортон-заряды, патроны, ракеты, кап-бустеры, скрипты); paste — Nanite Repair Paste; booster — бустеры. */
export type ConsumableKind = 'charge' | 'paste' | 'booster';

/** Расход за забег по группе забегов (корабль или фит, тир). */
export type UseStat = {
  ship_type_id: number | null; ship: string; fit_hash: string | null; tier: number | null;
  type_id: number; name: string; kind: ConsumableKind;
  runs: number; // забегов с парой копий трюма
  avg: number; max: number; p90: number;
};

/** Хватит ли расходника: ok / short (может не хватить) / few (мало данных) / unknown (не знаем, сколько в трюме). */
export type SupplyCheck = {
  type_id: number; name: string; kind: ConsumableKind; status: 'ok' | 'short' | 'few' | 'unknown';
  runs: number; avg: number; max: number; p90: number;
  need: number; // нужно в трюме: максимум (или p90×1.1 при ≥5 забегах) минус заряженное в оружие
  have: number | null; // в трюме сейчас
  loaded: number | null; // заряжено в оружие по фиту; null — неизвестно (не вычитали)
};

/** Чек-лист «Готов к заходу?» между забегами. */
export type Readiness = {
  cargo_copy_at: string | null; // UTC ISO последней копии трюма
  cargo_ok: boolean; // копия после последнего забега есть
  filament: string | null; // «сейчас жгу»; null — не выбран
  filament_qty: number | null; filament_src: 'copy' | 'esi' | null; filament_at?: string | null;
  ship_type_id: number | null; ship_name: string | null; fit_hash: string | null; // корабль и фит последнего забега
  tier: number | null;
  supplies: SupplyCheck[];
  supply_runs: number; // забегов с парой копий (меньше 3 — мало данных)
  supply_src: 'copy' | 'esi' | null; supply_at: string | null;
  warning: SupplyCheck | null; // самое критичное «может не хватить»
  // по какой группе забегов статистика: fit → ship → any_ship (любой корабль этого тира) → any (все забеги с копиями)
  supply_group?: 'fit' | 'ship' | 'any_ship' | 'any' | null;
  supply_group_label?: string | null; // «фит A3F2», «Gila», «любой корабль · T5», «все забеги»
  runs_7d?: number; copy_runs_7d?: number; // забегов за 7 дней / из них с копиями трюма до и после
};

export type Enemy = {
  name: string; family: string; hits_out: number; hits_in: number;
  dmg_out?: number; dmg_in?: number; // наш урон по нему / его по нам (журнал)
  neut_gj?: number; // нейтрализовано нашего капа, ГДж
  scrams?: number; // попыток варп-глушения по нам
  abilities?: ThreatKind[]; // по справочнику (npc_ref.rs)
};

/** Вид угрозы: нейт, скрам, сетка, пейнтер, ECM, дамп, дизраптор наведения, ремонт своих, урон по нам. */
export type ThreatKind = 'neut' | 'scram' | 'web' | 'paint' | 'ecm' | 'damp' | 'td' | 'rep' | 'dps';
/** amount: нейт — ГДж за комнату, скрам — попыток, урон — HP; null — по справочнику. */
export type ThreatMob = { name: string; count?: number | null; amount?: number | null };
/** «Кто что делает»: log — факт из журнала, ref — по справочнику (журнал этого не пишет / ещё не было). */
export type RoomThreat = { kind: ThreatKind; source: 'log' | 'ref' | 'maybe'; mobs: ThreatMob[] };

export type LiveRun = {
  id: string;
  started_at: string;
  elapsed_s: number;
  left_s: number; // 1200 - elapsed (может быть < 0)
  room: number; // 1..3
  room_elapsed_s: number;
  spawn: string | null;
  spawn_avg_s: number | null;
  room_avg_s?: number | null; // обычная длительность текущей комнаты (тир/спавн) — не растёт, если комната затянулась
  predicted_left_s: number | null; // запас на выходе: 1200 − время выхода по прогнозу (может быть < 0)
  exit_in_s: number | null; // через сколько секунд ожидается выход
  room_starts_s: number[]; // секунды от входа, когда началась каждая комната
  room_plan_s: number[]; // ожидаемая длительность текущей комнаты целиком и следующих
  rooms_total: number; // 3 или 1 (однокомнатный)
  verdict: Verdict;
  weather: string | null;
  weather_level: number | null;
  dmg_out: number;
  dmg_in: number;
  enemies: Enemy[]; // текущая комната
  room_threats?: RoomThreat[]; // угрозы текущей комнаты по приоритету (скрам > сетка > нейт > ECM/дампы > пейнтер > ремонт > урон)
  tier: number | null; // 0–6
  tier_source: TierSource | null; // recent — тир прошлого забега за 2 часа («вероятно»)
  filament: string | null; // «Chaotic Electrical»
  filament_choices: FilamentChoice[]; // быстрый выбор: текущий, недавние, из ассетов
  ship_type_id?: number | null; // корабль на входе (ESI)
  ship_name?: string | null;
  ship_item_id?: number | null;
  fit_hash?: string | null; // фит на входе — get_fit(fit_hash)
  fit_stale?: boolean; // фит не снят / по старому снимку ассетов — уточнится после синхронизации
  entry_system?: string | null; // система перед входом (Local)
  group_id?: string | null; // группа своих окон (старт в пределах 90 с из одной системы)
  party?: Party | null; // признаки группы с другими игроками
};

/** Источник тира по убыванию достоверности: трюм (убыл филамент) > ESI > Овермайнд в журнале > вручную > «как в прошлый раз». */
export type TierSource = 'cargo' | 'esi' | 'overmind' | 'manual' | 'recent';
export type FilamentChoice = { tier: number; weather: string; label: string; current: boolean };
export type CurrentFilament = { tier: number; weather: string; since?: string | null };

export type RunSummary = {
  id: string;
  char_id: number;
  char_name: string;
  started_at: string;
  ended_at: string | null;
  duration_s: number;
  status: RunStatus;
  weather: string | null;
  weather_level: number | null;
  rooms: RoomSummary[];
  dmg_out: number;
  dmg_in: number;
  loot_isk: number | null;
  ship_type_id: number | null; // корабль на входе (ESI); null — ESI не подключён
  ship_name: string | null;
  tier: number | null; // 0–6; null — неизвестен
  tier_source: TierSource | null; // cargo | esi | overmind | manual
  filament: string | null; // «Chaotic Electrical»
  filament_candidates: string[]; // ESI: несколько видов за окно — варианты для выбора
  ship_item_id?: number | null; // item_id корабля (ESI)
  fit_hash?: string | null; // фит на входе (таблица fits); null — не снят
  fit_stale?: boolean; // фит не снят или снят по снимку ассетов старше 6 ч
  loot?: RunLoot | null; // лут и расходы забега; null — нет данных (до подключения ESI)
  entry_system?: string | null;
  group_id?: string | null; // группа своих окон
  group_split?: 'split' | 'own' | null;
  party?: Party | null;
  group?: RunGroup | null;
  consumables?: Consumable[] | null; // расход за забег (только при паре копий трюма)
};

/** exact — единственный забег в окне между снимками ассетов; split — окно поделено на runs_in_window забегов;
 *  clipboard — точно по копиям трюма; pending — после последнего снимка, ждём синхронизацию ESI. */
export type LootAttribution = 'exact' | 'split' | 'clipboard' | 'pending';
export type RunLoot = {
  isk_loot: number; isk_burned: number; isk_net: number; // итог = лут − филамент − расходники
  isk_supplies?: number; // расходники за забег (по копиям трюма, Jita)
  supplies?: RunSupply[];
  partial?: boolean; // копии трюма прежней версии: прочий лут (чертежи, книги…) неизвестен
  items: { type_id: number; name: string; qty: number; isk: number | null; mutated?: boolean }[]; // qty дробное при split
  burned: { name: string; qty: number; isk: number }[];
  attribution: LootAttribution;
  mutated: number;
  runs_in_window: number;
  late?: boolean; // лут пришёл в следующем снимке
  copy_before?: string | null; // UTC ISO копии трюма «до входа»
  copy_after?: string | null; // … «после выхода»
  burn_esi?: boolean; // у забега по копиям филамент — по ESI
  fresh?: boolean; // 0.5.1: копия «до» ≤ 15 мин до входа — рост зарядов/пасты/бустеров вошёл в лут
  unconfirmed?: { type_id: number; name: string; qty: number; isk: number | null }[]; // по копии, ESI ещё не подтвердил
  unconfirmed_burned?: { name: string; qty: number; isk: number }[];
  share?: number | null; // доля пользователя (группа с другими игроками)
  isk_mine?: number | null; // итог с учётом доли / общего лута группы
  share_label?: string | null; // «1/3», «1/2 общего лута группы»
};

/** Потраченный за забег расходник: заряды, паста, бустеры (isk null — без цены). */
export type RunSupply = { type_id: number; name: string; kind: ConsumableKind; qty: number; isk: number | null };

export type RoomSummary = {
  idx: number;
  started_at: string;
  duration_s: number;
  spawn: string;
  enemies: string[];
  dmg_out: number;
  dmg_in: number;
  enemy_stats?: Enemy[]; // враги по именам: семья, попадания наши / по нам
  threats?: RoomThreat[]; // угрозы комнаты из журнала (нейт, скрам, урон)
};

export type DayStats = {
  date: string;
  runs: number;
  completed: number;
  avg_s: number | null;
  best_s: number | null;
  total_s: number;
  isk_in: number | null; // учёт лута по ESI; null — данных нет
  isk_out: number | null;
  isk_net: number | null;
  isk_per_hour: number | null; // isk_net / время в абиссе за день
  detail?: DayDetail | null; // разбивка итога дня
};

/** Разбивка «Сегодня +X ISK». */
export type DayDetail = {
  loot: number; burned: number; // точный учёт: выпало / сожжено филаментов
  estimate: number; estimate_sold: number; estimate_stock: number; estimate_burned: number; // оценка по истории (до подключения)
  items: ProfitItem[]; // точный учёт по предметам
  attributed: number; attributed_runs: number; // привязано к забегам
  unattributed: number; // не привязано (контракты, окна без забегов, лишние филаменты)
  pending_runs: number; // забеги после последнего снимка
  baseline_at: string | null; snapshot_at: string | null;
  clipboard?: number; clipboard_runs?: number; // по копиям трюма, ESI ещё не подтвердил (входит в loot/burned), за вычетом филаментов
  clipboard_loot?: number; // из loot — лут по копиям трюма, ещё не подтверждённый ESI; loot − clipboard_loot — по данным ESI
  share_adjust?: number; // поправка на доли (группа с другими игроками), обычно минус
  supplies?: number; // потрачено расходников (по копиям трюма) — входит в итог со знаком минус
  exact_net?: number; // итог дня только по точному учёту — по нему ISK/ч
};

export type Stats = {
  total_runs: number;
  avg_s: number | null;
  median_s: number | null;
  best_s: number | null;
  room_avg_s: [number | null, number | null, number | null];
  by_spawn: { spawn: string; rooms: number; avg_s: number; max_s: number }[];
  by_day: { date: string; runs: number; avg_s: number | null; isk: number | null }[];
  by_weather: { weather: string; level: number | null; runs: number; avg_s: number | null }[];
  by_ship: { ship: string; runs: number; avg_s: number | null; best_s: number | null }[];
  by_tier: { tier: number | null; weather: string | null; runs: number; avg_s: number | null; isk_per_hour: number | null }[];
  by_fit?: FitRow[]; // по фитам (ESI): только забеги с известным фитом
  by_mob?: MobRow[]; // по мобам, по убыванию «опасности» (урон по нам + нейт за комнату)
  by_consumable?: UseStat[]; // расход зарядов/расходников за забег по кораблю и тиру
};

/** Строка «По фитам»: ISK/ч — доля дневного профита по времени (как by_tier). */
export type FitRow = {
  ship: string;
  ship_type_id: number | null;
  fit_hash: string;
  runs: number;
  avg_s: number | null;
  best_s: number | null;
  isk_per_hour: number | null;
  diff: string | null; // отличия от самого частого фита того же корабля: «+Stasis Webifier II −Warp Disruptor II»
};

export type Settings = {
  logs_dir: string | null;
  overlay_opacity: number;
  sharing?: SharingSettings; // обмен результатами (с 0.3.0)
  esi_client_id: string | null; // свой Client ID (переопределение); пусто — встроенный в сборку
  esi_contact: string | null; // контакт для User-Agent (переопределение); пусто — встроенный
  current_filament: CurrentFilament | null; // «сейчас жгу»
  hidden_chars?: number[]; // скрыты из оверлея и «Сейчас», пока не в абиссе
  cargo_clipboard?: boolean; // читать трюм из буфера обмена (Ctrl+C) — по умолчанию да
  stats_from?: string | null; // «начало учёта» YYYY-MM-DD: отчёты с этой даты; null — всё время
  include_estimate?: boolean; // учитывать оценку по истории продаж (до подключения ESI); по умолчанию нет
  theme?: Theme; // тема главного окна; по умолчанию dark (оверлей всегда тёмный)
  language?: string; // 'auto' — язык системы, если поддерживается, иначе английский; или код ('en', 'ru', …)
  sounds?: SoundSettings; // звуковые уведомления (играет оверлей)
  start_minimized?: boolean; // запускать свёрнутым в трей (по умолчанию — показывать главное окно)
  first_run?: boolean; // показывать блок «первый запуск» на «Сейчас» (true только после самого первого запуска)
  multibox?: MultiboxSettings; // мультибокс (0.4.0, только Windows)
  systems?: SystemsSettings; // «Системы» (0.5.0): база, радиус, фильтры, сбор активности — только локально
};

// ── «Системы» (0.5.0) ────────────────────────────────────────────────────
// Карта (SDE) вшита в сборку; активность — публичный ESI /universe/system_jumps|system_kills, 2 запроса в час,
// почасовые снимки 30 дней. «Сколько пилотов в космосе / на станциях» ESI не отдаёт — ориентир: прыжки.
export type SystemsQuery = {
  base: number | null;      // система отсчёта; null — не выбрана
  radius: number;           // прыжков, 1..15 (по умолчанию 5)
  only_highsec: boolean;    // отображаемый sec ≥ 0.5 (по умолчанию да)
  min_sec: number | null;   // минимальный отображаемый sec
  only_station: boolean;    // только с NPC-станцией
  highsec_route: boolean;   // расстояние — только через хайсек
};
export type SystemsSettings = SystemsQuery & { collect: boolean; route_char?: number | null }; // collect — собирать активность (ESI); route_char — кому ставить маршрут
/** «Маршрут в игре» (systems_route_info): подключённые персонажи и кому ставить по умолчанию. granted — право уже выдано. */
export type RouteInfo = { chars: { char_id: number; name: string; granted: boolean }[]; default_id: number | null };
/** Ответ systems_route: logged — понадобился вход EVE (право выдано сейчас). */
export type RouteDone = { logged: boolean; char_id: number; char_name: string; system: string };
export type SystemHit = { id: number; name: string; sec: number; region: string }; // sec — как в игре
export type SysStats = {
  jumps_1h: number | null; jumps_avg_24h: number | null; jumps_avg_7d: number | null;
  ships_1h: number | null; ships_24h: number | null; ships_7d: number | null;
  pods_1h: number | null; pods_24h: number | null;
  npc_1h: number | null; npc_24h: number | null;
};
export type SystemRow = SysStats & {
  id: number; name: string; sec: number; sec_raw: number; region: string; constellation: string;
  jumps_from_base: number; station: boolean;
  calm: number | null;      // 100 − прыжки/ч ÷ 2 − 5 × судов за 24 ч − 2 × капсул за 24 ч (0..100)
  my_runs: number;          // своих забегов из этой системы (по логам)
};
export type SysCoverage = {
  jumps_24h: number; jumps_7d: number; kills_24h: number; kills_7d: number; jumps_30d: number;
  first_at: string | null; fresh_jumps: boolean; fresh_kills: boolean;
};
export type SysPoll = { kind: 'jumps' | 'kills'; last_modified: string | null; expires: string | null; next_at: string | null; last_at: string | null; error: string | null };
export type SystemsView = {
  base: SystemHit | null; rows: SystemRow[]; coverage: SysCoverage; poll: SysPoll[];
  map_source: string; map_generated: string;
};
export type HourBucket = { hour: number /* UTC */; jumps: number | null; kills: number | null; npc: number | null; samples: number; kill_samples: number };
export type SystemHours = { id: number; name: string; hours: HourBucket[]; total: number };

export type Theme = 'dark' | 'light' | 'system';

/** Виды звуковых уведомлений: осталось N минут; прогноз «не успеваешь»; комната дольше обычного на N %;
 *  после выхода — «скопируй трюм»; перед заходом не хватает зарядов. */
export type AlertKind = 'time_left' | 'forecast_danger' | 'room_over_avg' | 'run_end_copy' | 'supply_low';
/** sound — свой звук уведомления: id пресета ('alarm', …) или 'custom:<id>'; нет — общий пресет. */
export type SoundAlert = { kind: AlertKind; enabled: boolean; minutes?: number; percent?: number; sound?: string };
/** Свой звук: id — файл в app_data/sounds, name — исходное имя файла. */
export type CustomSound = { id: string; name: string };
/** rock — музыкальные фрагменты «Abyss Rock» (по умолчанию с 0.2.2), остальные — синтез. */
export type SoundPreset = 'rock' | 'soft' | 'alarm' | 'siren' | 'klaxon' | 'radar';
export type SoundSettings = {
  rev?: number; // ревизия настроек звука (2 — с 0.2.2; миграция пресета по умолчанию)
  enabled: boolean; volume: number;
  voice: boolean; // false — «только сигнал»
  preset: SoundPreset; // общий пресет сигнала
  voice_name: string | null; // имя голоса speechSynthesis; null — лучший для языка
  voice_rate: number; voice_pitch: number;
  custom: CustomSound[];
  alerts: SoundAlert[];
};

// ── профит (ESI) ──
export type ProfitItem = {
  type_id: number;
  name: string;
  kind: 'loot' | 'burn' | 'mutated' | 'supply'; // выпало / сожжённые филаменты / мутированные модули без цены / расходники
  qty: number;
  isk: number | null;
  // по составу: exact — точный учёт по снимкам; history — по истории продаж до подключения;
  // stock — лежал на складе в момент подключения («Заработано»); mixed — несколько (см. parts)
  source: ProfitSource | 'mixed';
  parts: { source: ProfitSource; qty: number; isk: number | null }[]; // одна строка на предмет — части по источникам
};

export type ProfitSource = 'exact' | 'history' | 'stock' | 'clipboard'; // clipboard — по копиям трюма, ESI ещё не подтвердил
/** earned — «Заработано» (до подключения — оценка по времени в абиссе), cash — «Деньги» (по датам сделок). */
export type ProfitMode = 'earned' | 'cash';
/** Из чего сложился профит. */
export type ProfitBreakdown = {
  sold: number; // продано: история продаж + выпало и продано между снимками
  stock: number; // лут на складе в момент подключения (только earned)
  dropped: number; // выпало по Jita (точный учёт)
  burned: number; // сожжено филаментов
  shared?: number; // поправка на доли группы (минус — отдано)
  supplies?: number; // потрачено расходников (по копиям трюма)
};
/** Филаменты за период по видам. */
export type FilamentRow = {
  type_id: number; label: string; tier: number | null; weather: string | null;
  bought_qty: number; bought_isk: number; burned_qty: number; burned_isk: number;
  left_qty: number; // на складе сейчас
  spare_qty: number; spare_isk: number; // куплено впрок: max(0, куплено − сожжено), по цене покупки
};
export type IskTotals = { isk_in: number; isk_out: number; isk_net: number };

/** Лут на складе (ассеты) по цене Jita — не доход. */
export type Stock = {
  at: string; // UTC ISO снимка, на который сделана оценка
  isk: number;
  mutated: number; // мутированных модулей, шт. (без цены)
  unpriced: number;
  items: { type_id: number; name: string; qty: number; isk: number | null }[];
  filaments: { type_id: number; label: string; tier: number | null; weather: string | null; qty: number }[];
};

/** История кошелька, загруженная при первом подключении персонажа. */
export type HistoryInfo = {
  baseline_at: string; // UTC ISO — точка отсчёта точного учёта
  deals: number; // сделок до точки отсчёта
  events: number; // из них учтено (продажи лута, покупки филаментов)
  days: number;
  from: string | null;
  stock_isk: number; // склад в момент подключения
  stock_items?: { type_id: number; name: string; qty: number; isk: number | null }[]; // он же по предметам
};

export type ProfitDay = {
  date: string;
  isk_in: number;
  isk_out: number;
  isk_net: number;
  runs: number;
  run_time_s: number;
  isk_per_hour: number | null;
  mutated: number;
  items: ProfitItem[];
  history_share: number; // доля «до подключения» (история продаж / оценка) в обороте дня, 0..1
  // history — день целиком по продажам до подключения (cash); estimate — целиком оценка (earned)
  source: 'exact' | 'history' | 'estimate' | 'mixed';
  breakdown: ProfitBreakdown;
  exact_net?: number; // только точный учёт
};

export type ProfitReport = {
  has_data: boolean; // есть ли хоть один снимок ассетов
  isk_in: number;
  isk_out: number;
  isk_net: number;
  run_time_s: number;
  isk_per_hour: number | null;
  mutated: number;
  unpriced: number;
  days: ProfitDay[];
  items: ProfitItem[]; // по убыванию стоимости
  exact: IskTotals; // точный учёт по снимкам ассетов
  history: IskTotals; // до подключения: cash — история продаж, earned — оценка (isk_* = exact + history)
  mode: ProfitMode;
  breakdown: ProfitBreakdown;
  filaments: FilamentRow[]; // куплено / сожжено / осталось по видам, по убыванию тира
  tier: number | null; // выбранный тир: суммы дня — доля по времени забегов тира
  stock: Stock | null; // лут на складе сейчас — не доход
  stock_baseline: number | null; // склад в момент подключения
  baseline_at: string | null;
};

export type EsiCharacter = {
  char_id: number;
  name: string;
  scopes: string[];
  last_sync: string | null; // UTC ISO
  next_sync: string | null; // UTC ISO — раньше ESI отдаст тот же кэш
  error: string | null;
  history: HistoryInfo | null; // null — первой синхронизации ещё не было
  last_requests: number | null; // HTTP-запросов за последнюю синхронизацию
};

/** Команда `esi_app_info`: встроен ли в сборку Client ID. */
export type EsiAppInfo = { builtin_client_id: boolean; default_contact: string };


// ── текущий фит корабля (ассеты ESI) ──
export type FitQty = { type_id: number; name: string; qty: number };
export type FitMutated = {
  source_type_id: number; source_name: string; mutator_type_id: number; mutator_name: string;
  attrs: [string, number][]; // ключевые атрибуты (название, значение)
};
export type FitModule = { type_id: number; name: string; charge: FitQty | null; mutated: FitMutated | null };
export type Fit = {
  ship_type_id: number;
  ship_name: string;
  ship_item_id: number;
  high: FitModule[];
  med: FitModule[];
  low: FitModule[];
  rig: FitModule[];
  subsystem: FitModule[];
  drones: FitQty[];
  cargo_summary: FitQty[]; // заряды/скрипты/паста — количеством
  fit_hash: string; // стабильный хэш состава модулей (без зарядов и количеств)
  taken_at: string; // UTC ISO снимка ассетов
  eft: string; // экспорт EFT («Импорт из буфера» в игре)
};

/** Статистика по мобу: средние за комнату по комнатам с данными журнала (rooms_logged). */
export type MobRow = {
  name: string; family: string; rooms: number; rooms_logged: number;
  neut_avg: number; scram_share: number; dmg_in_avg: number; dmg_out_avg: number;
  abilities: ThreatKind[]; danger: number;
};
