// Подписи, которые ядро на Rust отдаёт по-русски, но по сути это коды/шаблоны: переводим на стороне UI.
// Свободный текст из Rust (ошибки ESI, сети) показывается как есть.
import { t } from './i18n';

/** «1/3» как есть; «1/2 общего лута группы» → по языку. */
export function shareLabel(s: string | null | undefined): string {
  if (!s) return '';
  const m = s.match(/^1\/(\d+) общего лута группы$/);
  return m ? t('rust.share_group', { k: m[1] }) : s;
}

/** Группа статистики расхода: `fit` «фит A3F2», `ship` — имя корабля, `any_ship` «любой корабль · T5», `any` «все забеги». */
export function supplyGroupLabel(code: string | null | undefined, label: string | null | undefined): string | null {
  if (!label) return null;
  switch (code) {
    case 'fit': { const m = label.match(/([0-9A-F]{4})$/i); return m ? t('rust.grp.fit', { h: m[1].toUpperCase() }) : label; }
    case 'any_ship': { const m = label.match(/T(\d)/); return m ? t('rust.grp.any_ship', { tier: m[1] }) : label; }
    case 'any': return t('rust.grp.any');
    default: return label;
  }
}

/** Отличия фитов: «+X −Y» как есть, «N отличий» и «(мут.)» — по языку. */
export function fitDiff(s: string): string {
  const m = s.match(/^(\d+) отличий$/);
  if (m) return t('rust.diff_n', { n: Number(m[1]) });
  return s.replace(/ \(мут\.\)/g, ` (${t('rust.mut_short')})`);
}

/** Корабль «Неизвестно» (без ESI). */
export const shipName = (s: string | null | undefined) => (!s || s === 'Неизвестно' ? t('common.unknown_ship') : s);

const ATTRS: Record<string, string> = {
  'Скорость': 'speed', 'Оптимал': 'optimal', 'Фоллоф': 'falloff', 'Урон ×': 'dmg_mult', 'Скорострельность ×': 'rof_mult',
  'Урон ракет ×': 'missile_dmg', 'Урон дронов': 'drone_dmg', 'Щит за цикл': 'shield_cycle', 'HP щита': 'shield_hp',
  'Броня за цикл': 'armor_cycle', 'HP брони': 'armor_hp', 'Нейтрализация': 'neut', 'Перекачка капы': 'cap_transfer',
  'Сигнатура': 'sig', 'Цикл, мс': 'cycle_ms', 'Масса': 'mass', 'Капа за цикл': 'cap_cycle',
};
/** Ключевой атрибут мутированного модуля (fit::KEY_ATTRS). */
export const attrLabel = (s: string) => (ATTRS[s] ? t(`rust.attr.${ATTRS[s]}`) : s);

/** Ошибка ESI персонажа: «вход устарел / войдите заново» — по языку, остальное как есть. */
export function esiError(s: string): { text: string; raw: boolean } {
  if (/устарел|заново/i.test(s)) return { text: t('esi.err.relogin'), raw: false };
  return { text: s, raw: true };
}
