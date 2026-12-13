import { intlLocale } from '../i18n';

/** Целое число в локали интерфейса (урон в секунду). */
export const fmtNum = (n: number) => new Intl.NumberFormat(intlLocale(), { maximumFractionDigits: 0 }).format(n);
