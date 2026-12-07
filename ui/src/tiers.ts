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
export const tierSure = (src: string | null | undefined) => src === 'manual' || src === 'esi';

export const TIER_SOURCE_RU: Record<string, string> = {
  manual: 'выбран вручную',
  esi: 'по сожжённым филаментам (ESI)',
  overmind: 'по Овермайнду в комнате — проверьте',
  recent: 'вероятно: как у прошлого забега',
};
