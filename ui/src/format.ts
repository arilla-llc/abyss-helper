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

/** 1 234 567 — неразрывные узкие пробелы. */
export function fmtNum(n: number | null | undefined): string {
  if (n == null || !isFinite(n)) return '—';
  const sign = n < 0 ? '−' : '';
  const int = Math.round(Math.abs(n)).toString();
  return sign + int.replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
}

/** Со знаком: +12,3 млн / −845 тыс. */
export function fmtIskSigned(n: number | null | undefined): string {
  if (n == null) return '—';
  return (n > 0 ? '+' : n < 0 ? '−' : '') + fmtIsk(Math.abs(n));
}

/** 12,3 млн / 845 тыс. */
export function fmtIsk(n: number | null | undefined): string {
  if (n == null) return '—';
  if (Math.abs(n) >= 1e9) return (n / 1e9).toFixed(2).replace('.', ',') + ' млрд';
  if (Math.abs(n) >= 1e6) return (n / 1e6).toFixed(1).replace('.', ',') + ' млн';
  if (Math.abs(n) >= 1e3) return fmtNum(n / 1e3) + ' тыс.';
  return fmtNum(n);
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

export function fmtTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = parseLocal(iso);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

export function fmtDate(iso: string): string {
  const d = parseLocal(iso);
  return `${d.getDate()} ${MONTHS[d.getMonth()]}`;
}

export function fmtDayShort(date: string): string {
  const d = parseLocal(date.length <= 10 ? date + 'T12:00:00' : date);
  return `${String(d.getDate()).padStart(2, '0')}.${String(d.getMonth() + 1).padStart(2, '0')}`;
}

export function fmtWeekday(date: string): string {
  const d = parseLocal(date.length <= 10 ? date + 'T12:00:00' : date);
  return WD[d.getDay()];
}

/** «5 мин назад», «2 ч назад», «вчера». */
export function fmtAgo(iso: string | null | undefined, nowIso: string): string {
  if (!iso) return '—';
  const diff = (parseLocal(nowIso).getTime() - parseLocal(iso).getTime()) / 1000;
  if (diff < 60) return 'только что';
  if (diff < 3600) return `${Math.floor(diff / 60)} мин назад`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} ч назад`;
  const days = Math.floor(diff / 86400);
  return days === 1 ? 'вчера' : `${days} дн. назад`;
}

export function plural(n: number, one: string, few: string, many: string): string {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return one;
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return few;
  return many;
}

export const STATUS_LABEL: Record<string, string> = {
  completed: 'Пройден',
  single_room: 'Одна комната',
  unclear: 'Неясно',
  active: 'Идёт',
  lost: 'Корабль потерян',
};

export const VERDICT_LABEL: Record<string, string> = {
  ok: 'успеваешь',
  tight: 'впритык',
  danger: 'не успеваешь',
  unknown: 'нет прогноза',
};
