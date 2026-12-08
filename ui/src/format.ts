import { getLang, intlLocale, t } from './i18n';

/** mm:ss, а от часа — h:mm:ss. Отрицательные — с минусом. */
export function fmtDur(s: number | null | undefined): string {
  if (s == null || !isFinite(s)) return '—';
  const neg = s < 0;
  let t = Math.round(Math.abs(s));
  const h = Math.floor(t / 3600);
  t -= h * 3600;
  const m = Math.floor(t / 60);
  const sec = t % 60;
  const ss = String(sec).padStart(2, '0');
  const body = h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${String(m).padStart(2, '0')}:${ss}`;
  return (neg ? '−' : '') + body;
}

/** Короткая форма без ведущего нуля минут: 7:30 */
export function fmtShort(s: number | null | undefined): string {
  const v = fmtDur(s);
  return v.replace(/^(−?)0(\d:)/, '$1$2');
}

const ru = () => getLang() === 'ru';
const nfCache = new Map<string, Intl.NumberFormat>();
function nf(opts: Intl.NumberFormatOptions): Intl.NumberFormat {
  const k = intlLocale() + JSON.stringify(opts);
  let f = nfCache.get(k);
  if (!f) { f = new Intl.NumberFormat(intlLocale(), opts); nfCache.set(k, f); }
  return f;
}

/** 1 234 567 — по правилам языка (русский: узкие неразрывные пробелы). Минус — «−». */
export function fmtNum(n: number | null | undefined): string {
  if (n == null || !isFinite(n)) return '—';
  const sign = n < 0 ? '−' : '';
  if (ru()) {
    const int = Math.round(Math.abs(n)).toString();
    return sign + int.replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
  }
  return sign + nf({ maximumFractionDigits: 0 }).format(Math.round(Math.abs(n)));
}

/** Дробное число с `digits` знаками после запятой (разделитель — по языку). */
export function fmtDec(n: number, digits: number): string {
  if (ru()) return n.toFixed(digits).replace('.', ',');
  return nf({ minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
}

/** Целое/дробное количество: до `max` знаков, без лишних нулей. */
export function fmtQtyNum(n: number, max = 2): string {
  if (ru()) return n.toLocaleString('ru-RU', { maximumFractionDigits: max });
  return nf({ maximumFractionDigits: max }).format(n);
}

/** Со знаком: +12,3 млн / −845 тыс. */
export function fmtIskSigned(n: number | null | undefined): string {
  if (n == null) return '—';
  return (n > 0 ? '+' : n < 0 ? '−' : '') + fmtIsk(Math.abs(n));
}

const CJK = new Set(['ja', 'ko', 'zh']);

/** 12,3 млн / 845 тыс. — в других языках компактная запись Intl (12.3M, 12,3 Mio., 1230万). */
export function fmtIsk(n: number | null | undefined): string {
  if (n == null) return '—';
  const a = Math.abs(n);
  if (ru()) {
    if (a >= 1e9) return (n / 1e9).toFixed(2).replace('.', ',') + ' млрд';
    if (a >= 1e6) return (n / 1e6).toFixed(1).replace('.', ',') + ' млн';
    if (a >= 1e3) return fmtNum(n / 1e3) + ' тыс.';
    return fmtNum(n);
  }
  if (a < 1e3) return fmtNum(n);
  const digits = CJK.has(getLang()) ? (a >= 1e8 ? 2 : 0) : a >= 1e9 ? 2 : a >= 1e6 ? 1 : 0;
  const s = nf({ notation: 'compact', compactDisplay: 'short', minimumFractionDigits: digits, maximumFractionDigits: digits }).format(a);
  return (n < 0 ? '−' : '') + s;
}

/** Подпись оси графика: 50м / 1,2млрд (коротко). */
export function fmtAxisIsk(v: number): string {
  const a = Math.abs(v), sign = v < 0 ? '−' : '';
  if (ru()) {
    if (a >= 1e9) return `${sign}${String(+(a / 1e9).toFixed(1)).replace('.', ',')}млрд`;
    if (a >= 1e6) return `${sign}${Math.round(a / 1e6)}м`;
    if (a >= 1e3) return `${sign}${Math.round(a / 1e3)}т`;
    return `${sign}${a}`;
  }
  if (a < 1e3) return `${sign}${a}`;
  return sign + nf({ notation: 'compact', compactDisplay: 'short', maximumFractionDigits: 1 }).format(a).replace(/\s/g, '');
}

const MONTHS = ['янв', 'фев', 'мар', 'апр', 'мая', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек'];
const WD = ['вс', 'пн', 'вт', 'ср', 'чт', 'пт', 'сб'];

/**
 * Время в логах EVE — UTC. Ядро отдаёт ISO без зоны, поэтому дату-время читаем как UTC,
 * а показываем в часовом поясе компьютера. Голую дату (YYYY-MM-DD) ядро уже считает локальной.
 */
export function parseLocal(iso: string): Date {
  if (iso.length <= 10) return new Date(iso + 'T12:00:00');
  return new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(iso) ? iso : iso + 'Z');
}

/** Локальная дата YYYY-MM-DD для группировки. */
export function localDay(iso: string): string {
  const d = parseLocal(iso);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Время HH:MM (24 часа во всех языках — как в EVE). */
export function fmtTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = parseLocal(iso);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

const dfCache = new Map<string, Intl.DateTimeFormat>();
function df(opts: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const k = intlLocale() + JSON.stringify(opts);
  let f = dfCache.get(k);
  if (!f) { f = new Intl.DateTimeFormat(intlLocale(), opts); dfCache.set(k, f); }
  return f;
}

/** «8 дек» / «Dec 8». */
export function fmtDate(iso: string): string {
  const d = parseLocal(iso);
  if (ru()) return `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return df({ day: 'numeric', month: 'short' }).format(d);
}

/** «08.12» / «12/08». */
export function fmtDayShort(date: string): string {
  const d = parseLocal(date.length <= 10 ? date + 'T12:00:00' : date);
  if (ru()) return `${String(d.getDate()).padStart(2, '0')}.${String(d.getMonth() + 1).padStart(2, '0')}`;
  return df({ day: '2-digit', month: '2-digit' }).format(d);
}

export function fmtWeekday(date: string): string {
  const d = parseLocal(date.length <= 10 ? date + 'T12:00:00' : date);
  if (ru()) return WD[d.getDay()];
  return df({ weekday: 'short' }).format(d);
}

/** «5 мин назад», «2 ч назад», «вчера». */
export function fmtAgo(iso: string | null | undefined, nowIso: string): string {
  if (!iso) return '—';
  const diff = (parseLocal(nowIso).getTime() - parseLocal(iso).getTime()) / 1000;
  if (diff < 60) return t('ago.now');
  if (diff < 3600) return t('ago.min', { n: Math.floor(diff / 60) });
  if (diff < 86400) return t('ago.h', { n: Math.floor(diff / 3600) });
  const days = Math.floor(diff / 86400);
  return days === 1 ? t('ago.yesterday') : t('ago.days', { n: days });
}

/** Подпись статуса забега. */
export const statusLabel = (s: string) => t(`status.${s}`);
/** Вердикт прогноза: успеваешь / впритык / не успеваешь / нет прогноза. */
export const verdictLabel = (v: string) => t(`verdict.${v}`);
