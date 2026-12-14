// Мультибокс: настройки по умолчанию, порядок круга, горячие клавиши (как в Rust: abyss-core/src/multibox.rs).
// Программа НИКОГДА не отправляет в клиенты EVE ввод: горячая клавиша или клик по миниатюре — максимум одно
// переключение активного окна.
import type { MultiboxChar, MultiboxSettings } from '../types';

export const DEFAULT_MULTIBOX: MultiboxSettings = {
  enabled: false, opacity: 0.9, always_on_top: true, locked: false,
  hide_active: false, hide_inactive: true, keep_ratio: true, show_login: false, labels: true,
  width: 320, height: 210, order: [], chars: [],
  hotkey_next: null, hotkey_prev: null, hotkey_hit: null,
};

/** Настройки мультибокса с недостающими полями по умолчанию. */
export const normalizeMb = (m: Partial<MultiboxSettings> | null | undefined): MultiboxSettings => ({ ...DEFAULT_MULTIBOX, ...(m ?? {}) });

export const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

export function charOf(m: MultiboxSettings, name: string): MultiboxChar {
  return m.chars.find((c) => sameName(c.name, name)) ?? { name, show: true, hotkey: null };
}

/** Изменить настройки персонажа (добавить, если не было). */
export function withChar(m: MultiboxSettings, name: string, patch: Partial<MultiboxChar>): MultiboxSettings {
  const cur = charOf(m, name);
  const rest = m.chars.filter((c) => !sameName(c.name, name));
  return { ...m, chars: [...rest, { ...cur, ...patch, name: cur.name }] };
}

/** Порядок круга: имена из настроек, которые есть среди окон, затем остальные по алфавиту (как в Rust). */
export function cycleList(order: string[], present: string[]): string[] {
  const out: string[] = [];
  for (const n of order) {
    const p = present.find((x) => sameName(x, n));
    if (p && !out.some((o) => sameName(o, p))) out.push(p);
  }
  const rest = present.filter((p) => !out.some((o) => sameName(o, p)))
    .sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  return [...out, ...rest.filter((x, i) => rest.indexOf(x) === i)];
}

const MOD_CODES = new Set(['ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight', 'AltLeft', 'AltRight', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight']);
const OK_CODE = /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Numpad([0-9]|Add|Subtract|Multiply|Divide|Decimal)|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Insert|Delete|Home|End|PageUp|PageDown|Arrow(Up|Down|Left|Right)|Pause|ScrollLock)$/;

/** Сочетание из нажатия в поле записи: «ctrl+shift+F1» (клавиша — KeyboardEvent.code). Только модификатор — null. */
export function hotkeyFromEvent(e: Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>): string | null {
  if (MOD_CODES.has(e.code) || !OK_CODE.test(e.code)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('ctrl');
  if (e.altKey) parts.push('alt');
  if (e.shiftKey) parts.push('shift');
  if (e.metaKey) parts.push('super');
  parts.push(e.code);
  return parts.join('+');
}

/** Для показа: «ctrl+shift+KeyA» → «Ctrl+Shift+A», Digit1 → 1, Numpad1 → Num1. */
export function prettyHotkey(h: string | null | undefined): string {
  if (!h) return '';
  return h.split('+').map((p) => {
    const l = p.toLowerCase();
    if (l === 'ctrl') return 'Ctrl';
    if (l === 'alt') return 'Alt';
    if (l === 'shift') return 'Shift';
    if (l === 'super') return 'Win';
    return p.replace(/^Key/, '').replace(/^Digit/, '').replace(/^Numpad/, 'Num').replace(/^Arrow/, '');
  }).join('+');
}

/** Зарезервированы оверлеем (Ctrl+Shift+A — клики сквозь, Ctrl+Shift+O — показать/скрыть). */
export const RESERVED_HOTKEYS = ['ctrl+shift+KeyA', 'ctrl+shift+KeyO'];
