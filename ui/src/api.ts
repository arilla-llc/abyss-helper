// Обёртка над Tauri: в приложении — invoke/listen, в браузере — мок.
// Аргументы команд отправляются и в camelCase (по умолчанию Tauri 2), и в snake_case —
// лишние ключи Tauri игнорирует, так что подойдут обе сигнатуры на стороне Rust.

import type { RouteDone, RouteInfo, ShareBlocks, ShareMode, SharePreview, SystemHit, SystemHours, SystemsQuery, SystemsView, CargoOutcome, CurrentFilament, CustomSound, EsiAppInfo, EsiCharacter, Fit, MbState, ProfitMode, ProfitReport, RunSummary, Settings, ShareAnswer, ShareInfo, SharingSettings, ShareStatus, Snapshot, Stats } from './types';
import { MockBackend, mockMode } from './mock';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let mock: MockBackend | null = null;
const getMock = () => (mock ??= new MockBackend(mockMode()));

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export async function getSnapshot(): Promise<Snapshot> {
  return isTauri ? call('get_snapshot') : getMock().snapshot();
}

/** Подписка на событие `snapshot` (раз в секунду). Возвращает функцию отписки. */
export function subscribeSnapshot(cb: (s: Snapshot) => void): () => void {
  if (!isTauri) {
    const m = getMock();
    cb(m.snapshot());
    const t = setInterval(() => { m.step(); cb(m.snapshot()); }, 1000);
    return () => clearInterval(t);
  }
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  getSnapshot().then((s) => !cancelled && cb(s)).catch(console.error);
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<Snapshot>('snapshot', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

export async function getRuns(limit = 200, offset = 0, charId?: number, tier?: number): Promise<RunSummary[]> {
  if (!isTauri) return getMock().runs(limit, offset, charId, tier);
  return call('get_runs', { limit, offset, charId: charId ?? null, char_id: charId ?? null, tier: tier ?? null });
}

export async function getStats(charId?: number, days?: number, tier?: number): Promise<Stats> {
  if (!isTauri) return getMock().stats(charId, days, tier);
  return call('get_stats', { charId: charId ?? null, char_id: charId ?? null, days: days ?? null, tier: tier ?? null });
}

/** «Сейчас жгу». С charId — закрепить и за идущим забегом этого персонажа, без — за всеми идущими. null — сбросить. */
export async function setCurrentFilament(f: Pick<CurrentFilament, 'tier' | 'weather'> | null, charId?: number): Promise<void> {
  if (!isTauri) return getMock().setCurrentFilament(f, charId);
  await call('set_current_filament', { filament: f, charId: charId ?? null, char_id: charId ?? null });
}

/** Ручной тир прошлого забега; tier = null — вернуть автоматический. */
export async function setRunTier(runId: string, tier: number | null, weather: string | null): Promise<void> {
  if (!isTauri) return getMock().setRunTier(runId, tier, weather);
  await call('set_run_tier', { runId, run_id: runId, tier, weather });
}

/** Лут группы своих окон: split — делить поровну, own — у каждого свой; remember — для этой связки персонажей. */
export async function setGroupSplit(groupId: string, mode: 'split' | 'own' | null, remember = true): Promise<void> {
  if (!isTauri) return getMock().setGroupSplit(groupId, mode);
  await call('set_group_split', { groupId, group_id: groupId, mode, remember });
}

/** Сколько человек делили лут забега (вместе с тобой): доля 1/N; null — сбросить. */
export async function setRunShare(runId: string, size: number | null): Promise<void> {
  if (!isTauri) return getMock().setRunShare(runId, size);
  await call('set_run_share', { runId, run_id: runId, size });
}

/** Показать/скрыть оверлей (крестик, кнопка в главном окне). */
export async function setOverlayVisible(visible: boolean): Promise<void> {
  if (!isTauri) { getMock().overlayVisible = visible; return; }
  await call('set_overlay_visible', { visible });
}

export async function overlayVisible(): Promise<boolean> {
  if (!isTauri) return getMock().overlayVisible;
  return call('overlay_visible');
}

/** Событие `overlay_visible`. Возвращает функцию отписки. */
export function subscribeOverlayVisible(cb: (v: boolean) => void): () => void {
  if (!isTauri) return () => {};
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<boolean>('overlay_visible', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

export async function getSettings(): Promise<Settings> {
  return isTauri ? call('get_settings') : { ...getMock().settings };
}

export async function saveSettings(settings: Settings): Promise<void> {
  if (!isTauri) return getMock().saveSettings(settings);
  await call('save_settings', { settings });
}

/** Сегодняшняя локальная дата YYYY-MM-DD (в демо — дата мок-данных): «Считать с сегодня». */
export function todayDate(): string {
  if (!isTauri) return getMock().now().slice(0, 10);
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Изменить часть настроек поверх актуальных (не затирая чужие поля устаревшей копией). */
export async function patchSettings(patch: Partial<Settings>): Promise<Settings> {
  const next = { ...(await getSettings()), ...patch };
  await saveSettings(next);
  return next;
}

/** Скрыть/показать персонажа в оверлее и «Сейчас» (пока не в абиссе). */
export async function setCharHidden(charId: number, hidden: boolean): Promise<number[]> {
  const cur = (await getSettings()).hidden_chars ?? [];
  const next = hidden ? [...new Set([...cur, charId])] : cur.filter((x) => x !== charId);
  await patchSettings({ hidden_chars: next });
  return next;
}

export async function setLogsDir(path: string): Promise<void> {
  if (!isTauri) {
    const m = getMock();
    return m.saveSettings({ ...m.settings, logs_dir: path });
  }
  await call('set_logs_dir', { path });
}

/** Диалог выбора папки логов (в Rust); null — отмена. Применить — `setLogsDir`. */
export async function pickLogsDir(): Promise<string | null> {
  if (!isTauri) return 'D:\\Games\\EVE\\logs';
  return call('pick_logs_dir');
}

export async function nextRoom(charId: number): Promise<void> {
  if (!isTauri) return getMock().nextRoom(charId);
  await call('next_room', { charId, char_id: charId });
}

export async function setClickThrough(enabled: boolean): Promise<void> {
  if (!isTauri) { getMock().clickThrough = enabled; return; }
  await call('set_click_through', { enabled, value: enabled });
}

/** Показать главное окно; tab — сразу переключить на вкладку (событие `main_tab` из окна-источника). */
export async function openMain(tab?: 'now' | 'runs' | 'stats' | 'settings'): Promise<void> {
  if (!isTauri) { location.hash = tab ? `#/main/${tab}` : '#/main'; return; }
  await call('open_main');
  if (tab) {
    const { emit } = await import('@tauri-apps/api/event');
    await emit('main_tab', tab).catch(() => {});
  }
}

/** Событие `main_tab` — оверлей просит главное окно открыть вкладку. Возвращает функцию отписки. */
export function subscribeMainTab(cb: (tab: string) => void): () => void {
  if (!isTauri) return () => {};
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<string>('main_tab', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

export async function openOverlay(): Promise<void> {
  if (!isTauri) { location.hash = '#/overlay'; return; }
  await call('open_overlay');
}

// ── свои звуки ──

/** Выбрать свой звук (диалог в Rust: WAV/MP3/OGG ≤ 2 МБ, копия в app_data/sounds). null — отмена.
 *  Ошибка — код 'too_big' | 'bad_type' (или текст ОС). */
export async function pickSoundFile(): Promise<CustomSound | null> {
  if (!isTauri) return getMock().pickSound();
  return call('pick_sound_file');
}

/** Байты своего звука (сырой ответ IPC) — для decodeAudioData. */
export async function readSound(id: string): Promise<ArrayBuffer> {
  if (!isTauri) return getMock().readSound(id);
  return call('read_sound', { id });
}

export async function deleteSound(id: string): Promise<void> {
  if (!isTauri) return getMock().deleteSound(id);
  await call('delete_sound', { id });
}

export async function exportRuns(): Promise<string> {
  if (!isTauri) return JSON.stringify(getMock().runs(100000, 0), null, 2);
  return call('export_runs');
}

// ── EVE ESI ──

/** Профит: mode «earned» (по умолчанию) — заработано по дням игры, «cash» — денежный поток по датам сделок. */
export async function getProfit(days?: number, charId?: number, mode: ProfitMode = 'earned', tier?: number): Promise<ProfitReport> {
  if (!isTauri) return getMock().profit(days, charId, mode, tier);
  return call('get_profit', { days: days ?? null, charId: charId ?? null, char_id: charId ?? null, mode, tier: tier ?? null });
}

/** Вход через EVE SSO: открывает браузер и ждёт до 5 минут. */
export async function esiLogin(): Promise<EsiCharacter> {
  if (!isTauri) return getMock().esiLogin();
  return call('esi_login');
}

/** Встроен ли в сборку Client ID EVE SSO (тогда вход — одной кнопкой). */
export async function esiAppInfo(): Promise<EsiAppInfo> {
  if (!isTauri) return getMock().esiAppInfo();
  return call('esi_app_info');
}

export async function esiCharacters(): Promise<EsiCharacter[]> {
  if (!isTauri) return getMock().esiChars();
  return call('esi_characters');
}

/** Нужен вход: никого не подключено или у всех вход устарел (нужно войти заново). */
export function esiNeedsLogin(chars: EsiCharacter[]): boolean {
  return chars.length === 0 || chars.every((c) => !!c.error && /устарел|заново/i.test(c.error));
}

export async function esiLogout(charId: number): Promise<void> {
  if (!isTauri) return getMock().esiLogout(charId);
  await call('esi_logout', { charId, char_id: charId });
}

/** «Обновить сейчас» — не чаще, чем позволяет кэш ESI (~1 ч). */
export async function esiSyncNow(): Promise<EsiCharacter[]> {
  if (!isTauri) return getMock().esiSyncNow();
  return call('esi_sync_now');
}

/** Фит по хэшу (у забега — `fit_hash`). */
export async function getFit(fitHash: string): Promise<Fit | null> {
  if (!isTauri) return getMock().fit(fitHash);
  return call('get_fit', { fitHash, fit_hash: fitHash });
}

/** Текущий фит персонажа: последний корабль (ESI) + последний снимок ассетов. */
export async function getCurrentFit(charId: number): Promise<Fit | null> {
  if (!isTauri) return getMock().currentFit(charId);
  return call('get_current_fit', { charId, char_id: charId });
}

/** Скопировать текст в буфер обмена (EFT). */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // запасной путь для окружений без Clipboard API
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
  }
}

/** Событие `esi_status` после фоновой синхронизации. Возвращает функцию отписки. */
export function subscribeEsi(cb: (chars: EsiCharacter[]) => void): () => void {
  if (!isTauri) return () => {};
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<EsiCharacter[]>('esi_status', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

/** Событие `cargo_copy` — копия трюма (Ctrl+C) обработана. Возвращает функцию отписки. */
export function subscribeCargo(cb: (o: CargoOutcome) => void): () => void {
  if (!isTauri) {
    const t = window.setTimeout(() => { const o = getMock().cargoToast(); if (o) cb(o); }, 700);
    return () => window.clearTimeout(t);
  }
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<CargoOutcome>('cargo_copy', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

// ── обмен результатами (все запросы к серверу — в Rust; ошибки — коды, см. shareError) ──

export const DEFAULT_SHARING: SharingSettings = { enabled: false, server_url: '', mode: 'ask', blocks: { combat: true, fit: true, loot: true }, display_name: null };
/** Настройки обмена с недостающими полями по умолчанию. */
export function sharingOf(s: Settings | null | undefined): SharingSettings {
  const x = s?.sharing;
  return { ...DEFAULT_SHARING, ...(x ?? {}), blocks: { ...DEFAULT_SHARING.blocks, ...(x?.blocks ?? {}) }, mode: x?.mode === 'always' || x?.mode === 'off' ? x.mode : 'ask' };
}

export async function shareInfo(): Promise<ShareInfo> {
  if (!isTauri) return getMock().share.info();
  return call('share_info');
}

/** Подключение к серверу: access-токен персонажа уходит на сервер один раз → свой API-ключ.
 *  mode — режим после подключения (выбранный в «Настройках»; `off` — подключение из ручной отправки). */
export async function shareConnect(charId: number, mode?: ShareMode): Promise<ShareInfo> {
  if (!isTauri) return getMock().share.connect(charId, mode);
  return call('share_connect', { charId, char_id: charId, mode: mode ?? null });
}

/** Предпросмотр ручной отправки: пакет забега с выбранными блоками (без сети, подключение не нужно). */
export async function sharePreview(runId: string, blocks: ShareBlocks): Promise<SharePreview> {
  if (!isTauri) return getMock().share.preview(runId, blocks);
  return call('share_preview', { runId, run_id: runId, blocks });
}

/** Ручная отправка забегов с блоками именно для них (настройки не меняются). */
export async function shareSend(runIds: string[], blocks: ShareBlocks): Promise<void> {
  if (!isTauri) return getMock().share.send(runIds, blocks);
  await call('share_send', { runIds, run_ids: runIds, blocks });
}

export async function shareDisconnect(): Promise<void> {
  if (!isTauri) return getMock().share.disconnect();
  await call('share_disconnect');
}

/** Отображаемое имя; null — снова псевдоним. Ошибки: name_taken, name_invalid: …. */
export async function shareSetName(name: string | null): Promise<ShareInfo> {
  if (!isTauri) return getMock().share.setName(name);
  return call('share_set_name', { name });
}

/** «Что хранится» — GET /v1/me. */
export async function shareMe(): Promise<Record<string, unknown>> {
  if (!isTauri) return getMock().share.me();
  return call('share_me');
}

/** «Удалить мои данные на сервере». */
export async function shareDeleteMe(): Promise<void> {
  if (!isTauri) return getMock().share.deleteMe();
  await call('share_delete_me');
}

/** Ответ на «Поделиться забегом?» / кнопка «Поделиться» в «Забегах». */
export async function shareAnswer(runIds: string[], answer: ShareAnswer): Promise<void> {
  if (!isTauri) return getMock().share.answer(runIds, answer);
  await call('share_answer', { runIds, run_ids: runIds, answer });
}

export async function shareStatuses(): Promise<Record<string, ShareStatus>> {
  if (!isTauri) return getMock().share.statuses();
  return call('share_statuses');
}

/** «Посмотреть общую статистику» — сайт сервера в браузере (открывает Rust). */
export async function shareOpenSite(): Promise<void> {
  if (!isTauri) { getMock().share.siteOpened = true; return; }
  await call('share_open_site');
}

/** Событие `share_changed` (очередь обмена изменилась). В демо — изменения мока. Возвращает функцию отписки. */
export function subscribeShare(cb: () => void): () => void {
  if (!isTauri) return getMock().share.subscribe(cb);
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen('share_changed', () => cb()).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

// ── «Поддержать ISK» ──

export type DonateInfo = { character_name: string | null; boosty_url: string | null; github_sponsors_url: string | null };

/** Имя персонажа для донатов (сборка или /v1/site сервера) и ссылки; нет имени — кнопка скрыта. */
export async function donateInfo(): Promise<DonateInfo> {
  if (!isTauri) return getMock().donateInfo();
  return call('donate_info');
}

/** «Открыть в игре» (ESI): без права esi-ui.open_window.v1 — сначала вход EVE с этим правом. true — понадобился вход. */
export async function donateOpenInGame(charId: number): Promise<boolean> {
  if (!isTauri) return getMock().donateOpen(charId);
  return call('donate_open_in_game', { charId, char_id: charId });
}

export async function donateOpenLink(kind: 'boosty' | 'github'): Promise<void> {
  if (!isTauri) { getMock().donateLinks.push(kind); return; }
  await call('donate_open_link', { kind });
}

// ── мультибокс (только Windows) ──────────────────────────────────────────
// Программа НИКОГДА не отправляет в клиенты EVE клавиши/клики/курсор — только живые миниатюры (DWM) и смена
// активного окна по нажатию пользователя (хоткей или клик по миниатюре): одно нажатие — одно переключение.

export async function mbState(): Promise<MbState> {
  return isTauri ? call('mb_state') : getMock().mbState();
}

/** Событие `mb_state` (когда изменилось). В браузере — мок раз в секунду. */
export function subscribeMbState(cb: (s: MbState) => void): () => void {
  if (!isTauri) {
    const m = getMock();
    cb(m.mbState());
    const t = setInterval(() => { m.mbTick++; cb(m.mbState()); }, 1000);
    return () => clearInterval(t);
  }
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  mbState().then((s) => !cancelled && cb(s)).catch(console.error);
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen<MbState>('mb_state', (e) => cb(e.payload)).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}

/** «Перейти»: сделать окно EVE активным. */
export async function mbActivate(id: number): Promise<void> {
  if (!isTauri) return getMock().mbActivate(id);
  await call('mb_activate', { id });
}

export async function mbResetLayout(): Promise<void> {
  if (!isTauri) { getMock().mbResets++; return; }
  await call('mb_reset_layout');
}

/** Окно-миниатюра: где DWM рисует картинку окна EVE (физ. px от левого верхнего угла окна). */
export async function mbThumbSlot(r: { x: number; y: number; w: number; h: number }): Promise<void> {
  if (!isTauri) { (window as unknown as { __mbSlot?: unknown }).__mbSlot = r; return; }
  await call('mb_thumb_slot', r);
}

/** Клик по миниатюре — активировать её окно EVE. */
export async function mbThumbClick(label: string): Promise<void> {
  if (!isTauri) return getMock().mbThumbClick(label);
  await call('mb_thumb_click');
}

export async function mbThumbDrag(): Promise<void> {
  if (!isTauri) { getMock().mbDrags++; return; }
  await call('mb_thumb_drag');
}

export async function mbThumbResize(): Promise<void> {
  if (!isTauri) { getMock().mbDrags++; return; }
  await call('mb_thumb_resize');
}

// ── «Системы» (0.5.0): всё локально; карта вшита, активность — публичный ESI (2 запроса в час, из Rust) ──

/** Автодополнение базы по имени. */
export async function systemsSearch(query: string): Promise<SystemHit[]> {
  return isTauri ? call('systems_search', { query }) : getMock().systemsSearch(query);
}

/** Таблица систем вокруг базы. */
export async function systemsView(query: SystemsQuery): Promise<SystemsView> {
  return isTauri ? call('systems_view', { query }) : getMock().systemsView(query);
}

/** «Тихие часы» системы — по часам суток (UTC). */
export async function systemHours(systemId: number): Promise<SystemHours | null> {
  return isTauri ? call('system_hours', { systemId, system_id: systemId }) : getMock().systemHours(systemId);
}

/** «Маршрут в игре»: кому можно поставить маршрут и кто выбран по умолчанию. */
export async function systemsRouteInfo(): Promise<RouteInfo> {
  return isTauri ? call('systems_route_info') : getMock().routeInfo();
}

/** «Маршрут в игре»: проложить маршрут до системы в клиенте EVE персонажа (один запрос ESI; без права — вход EVE). */
export async function systemsRoute(systemId: number, charId: number): Promise<RouteDone> {
  return isTauri ? call('systems_route', { systemId, system_id: systemId, charId, char_id: charId }) : getMock().route(systemId, charId);
}

/** Событие `systems_changed` — сохранён новый почасовой снимок. В браузере — ничего. */
export function subscribeSystems(cb: () => void): () => void {
  if (!isTauri) return () => {};
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  import('@tauri-apps/api/event').then(({ listen }) =>
    listen('systems_changed', () => cb()).then((u) => {
      if (cancelled) u(); else unlisten = u;
    }),
  );
  return () => { cancelled = true; unlisten?.(); };
}
