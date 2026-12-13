// «Системы»: правила, общие для интерфейса и мока (те же, что в crates/abyss-core/src/systems.rs).
import type { SysStats, SystemsSettings } from './types';

export const DEFAULT_SYSTEMS: SystemsSettings = {
  collect: true, base: null, radius: 5, only_highsec: true, min_sec: null, only_station: false, highsec_route: false,
};

export const normalizeSystems = (s: Partial<SystemsSettings> | null | undefined): SystemsSettings => ({ ...DEFAULT_SYSTEMS, ...(s ?? {}) });

/** Отображаемый в игре security: до 0.1, но 0.0 < sec < 0.05 — как 0.1. */
export function displaySec(sec: number): number {
  if (sec > 0 && sec < 0.05) return 0.1;
  const v = Math.round(sec * 10 + (sec >= 0 ? 1e-9 : -1e-9)) / 10;
  return v === 0 ? 0 : v;
}

/** Хайсек — отображаемый sec ≥ 0.5. */
export const isHighsec = (sec: number) => displaySec(sec) >= 0.5 - 1e-9;

/** Цвет security как на карте EVE (по отображаемому значению). */
export function secColor(display: number): string {
  if (display >= 1) return '#2fefef';
  if (display >= 0.9) return '#48f0c0';
  if (display >= 0.8) return '#00ef47';
  if (display >= 0.7) return '#00f000';
  if (display >= 0.6) return '#8fef2f';
  if (display >= 0.5) return '#efef00';
  if (display >= 0.4) return '#d77700';
  if (display >= 0.3) return '#f06000';
  if (display >= 0.2) return '#f04800';
  if (display >= 0.1) return '#d73000';
  return '#f00000';
}

/** «Оценка спокойствия»: 100 − прыжки/ч (ср. 24 ч) ÷ 2 − 5 × судов за 24 ч − 2 × капсул за 24 ч, 0..100. */
export function calmScore(s: SysStats): number | null {
  const j = s.jumps_avg_24h ?? s.jumps_1h;
  if (j == null) return null;
  return Math.round(Math.min(100, Math.max(0, 100 - j / 2 - 5 * (s.ships_24h ?? 0) - 2 * (s.pods_24h ?? 0))));
}

/** Час UTC → локальный час (для подписей «тихих часов»). */
export const localHour = (utcHour: number) => new Date(Date.UTC(2026, 0, 1, utcHour)).getHours();
