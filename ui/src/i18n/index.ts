// Маленький i18n без библиотек: словари по ключам (src/i18n/locales/<код>.ts — один файл на язык),
// t(key, params), плюрализация через Intl.PluralRules, числа и даты — через Intl с локалью языка.
// Новый язык: скопировать locales/en.ts в locales/<код>.ts, перевести строки — он сам появится в «Настройках».
import { createElement, Fragment, useSyncExternalStore, type ReactNode } from 'react';

/** Формы для плюрализации (категории Intl.PluralRules). Нет нужной — берётся `other`. */
export type Plural = Partial<Record<Intl.LDMLPluralRule, string>>;
export type Entry = string | Plural;
export type Dict = Record<string, Entry>;
export type Locale = {
  code: string;          // 'en', 'ru', 'zh', …
  name: string;          // название на самом языке: «Deutsch»
  intl?: string;         // тег для Intl, если отличается от code ('zh-CN')
  machine?: boolean;     // машинный перевод — правки приветствуются
  dict: Dict;
};

const mods = import.meta.glob<{ default: Locale }>('./locales/*.ts', { eager: true });
const ORDER = ['en', 'ru'];
export const LOCALES: Locale[] = Object.values(mods).map((m) => m.default)
  .sort((a, b) => (ORDER.indexOf(a.code) + 1 || 99) - (ORDER.indexOf(b.code) + 1 || 99) || a.code.localeCompare(b.code));
const byCode = new Map(LOCALES.map((l) => [l.code, l]));
const EN = byCode.get('en')!;

let cur: Locale = EN;
const subs = new Set<() => void>();
const pluralCache = new Map<string, Intl.PluralRules>();

/** Язык по настройке: `auto` (или пусто) — язык системы, если он есть, иначе английский. */
export function resolveLang(setting: string | null | undefined): string {
  if (setting && setting !== 'auto' && byCode.has(setting)) return setting;
  const prefs = typeof navigator !== 'undefined' ? (navigator.languages?.length ? navigator.languages : [navigator.language]) : [];
  for (const l of prefs) {
    const base = (l ?? '').toLowerCase().split(/[-_]/)[0];
    if (byCode.has(base)) return base;
  }
  return 'en';
}

export function setLang(code: string) {
  const next = byCode.get(code) ?? EN;
  document.documentElement.lang = next.intl ?? next.code;
  if (next === cur) return;
  cur = next;
  subs.forEach((f) => f());
}

export const getLang = () => cur.code;
/** Тег локали для Intl (числа, даты, плюрализация). */
export const intlLocale = () => cur.intl ?? cur.code;

/** Хук: текущий язык; компонент перерисуется при смене. */
export function useLang(): string {
  return useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, getLang, getLang);
}

function pick(e: Entry, n: number | undefined): string {
  if (typeof e === 'string') return e;
  let rules = pluralCache.get(intlLocale());
  if (!rules) { rules = new Intl.PluralRules(intlLocale()); pluralCache.set(intlLocale(), rules); }
  const cat = n == null ? 'other' : rules.select(n);
  return e[cat] ?? e.other ?? e.many ?? e.one ?? '';
}

function lookup(key: string, n: number | undefined): string {
  const e = cur.dict[key] ?? EN.dict[key];
  if (e == null) {
    if (import.meta.env.DEV) console.warn(`i18n: нет ключа ${key}`);
    return key;
  }
  // плюральные формы ищем в словаре языка; нет — английские правила/формы не подойдут, берём что есть
  return pick(e, n);
}

export type Params = Record<string, string | number | null | undefined>;

/** Перевод: `{name}` — подстановка, `n` — число для выбора формы множественного числа. */
export function t(key: string, params?: Params): string {
  const n = typeof params?.n === 'number' ? params.n : undefined;
  const s = lookup(key, n);
  return params ? s.replace(/\{(\w+)\}/g, (m, k) => (params[k] != null ? String(params[k]) : m)) : s;
}

/** Есть ли ключ (в текущем языке или английском). */
export const hasKey = (key: string) => key in cur.dict || key in EN.dict;

type Tags = Record<string, (children: ReactNode) => ReactNode>;
const DEFAULT_TAGS: Tags = {
  b: (c) => createElement('b', null, c),
  i: (c) => createElement('i', null, c),
  kbd: (c) => createElement('kbd', null, c),
  code: (c) => createElement('code', null, c),
  muted: (c) => createElement('span', { className: 'muted' }, c),
};

function subst(s: string, params: Record<string, ReactNode> | undefined, key: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  s.replace(/\{(\w+)\}/g, (m, k: string, at: number) => {
    if (at > last) out.push(s.slice(last, at));
    const v = params?.[k];
    out.push(v == null ? (k in (params ?? {}) ? '' : m) : typeof v === 'object' ? createElement(Fragment, { key: `${key}${at}` }, v) : String(v));
    last = at + m.length;
    return m;
  });
  if (last < s.length) out.push(s.slice(last));
  return out;
}

/**
 * Перевод с разметкой: `<b>…</b>`, `<kbd>…</kbd>`, `<code>…</code>`, `<muted>…</muted>` (и свои теги через `tags`),
 * `{x}` — строка, число или React-узел. Вложенные теги не поддерживаются (не нужны).
 */
export function rich(key: string, params?: Record<string, ReactNode>, tags?: Tags): ReactNode {
  const n = typeof params?.n === 'number' ? (params.n as number) : undefined;
  const s = lookup(key, n);
  const all = tags ? { ...DEFAULT_TAGS, ...tags } : DEFAULT_TAGS;
  const out: ReactNode[] = [];
  const re = /<(\w+)>([\s\S]*?)<\/\1>/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(s))) {
    if (m.index > last) out.push(...subst(s.slice(last, m.index), params, `${i++}`));
    const f = all[m[1]];
    const inner = subst(m[2], params, `${i++}`);
    out.push(f ? createElement(Fragment, { key: `t${i++}` }, f(inner)) : m[0]);
    last = m.index + m[0].length;
  }
  if (last < s.length) out.push(...subst(s.slice(last), params, `${i++}`));
  return createElement(Fragment, null, ...out);
}
