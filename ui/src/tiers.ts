import { t } from './i18n';
// Тиры абисса (как crates/abyss-core/src/tiers.rs): слово в названии филамента → тир.

export const TIER_WORDS = ['Tranquil', 'Calm', 'Agitated', 'Fierce', 'Raging', 'Chaotic', 'Cataclysmic'];
export const WEATHER_TYPES = ['Electrical', 'Dark', 'Exotic', 'Firestorm', 'Gamma'];

/** (5, Electrical) → «Chaotic Electrical». */
export function filamentLabel(tier: number, weather: string | null | undefined): string {
  const w = TIER_WORDS[tier] ?? `T${tier}`;
  return weather ? `${w} ${weather}` : w;
}

/** «Chaotic Electrical» → { tier: 5, weather: 'Electrical' }; спец-филамент — null. */
export function parseFilament(label: string): { tier: number; weather: string | null } | null {
  const words = label.split(/\s+/);
  if (words.includes('Proving')) return null;
  const tier = TIER_WORDS.findIndex((w) => words.includes(w));
  if (tier < 0) return null;
  return { tier, weather: WEATHER_TYPES.find((w) => words.includes(w)) ?? null };
}

/** Источник тира, которому можно верить без пометки «?». */
export const tierSure = (src: string | null | undefined) => src === 'manual' || src === 'esi' || src === 'cargo';

/** Тир определён по сожжённому филаменту (трюм / ESI) — ручная правка такого забега недоступна. */
export const tierByFilament = (src: string | null | undefined) => src === 'cargo' || src === 'esi';

/** Откуда тир: «выбран вручную», «по Овермайнду — проверьте»… */
export const tierSourceLabel = (src: string | null | undefined) =>
  src && ['cargo', 'manual', 'esi', 'overmind', 'recent'].includes(src) ? t(`tier.src.${src}`) : '';
