// Мок-режим для запуска в обычном браузере (без Tauri).
// Данные основаны на реальной истории пилота: Electrical 2–3, ср. забег 12:16,
// комнаты в среднем 3:38 / 3:24 / 5:00, Tessella — самые долгие комнаты.
// ?mock=danger — забег не успевает; ?mock=idle — никто не в абиссе; ?mock=nologs — логи не найдены;
// ?mock=start — только что вошёл (быстрый выбор филамента); ?mock=group — два своих окна в одном абиссе;
// ?mock=multi — два окна в разных абиссах (мультибокс: голос называет персонажа).
// ?mock=idle — между забегами: основной вышел 4 мин назад, трюм скопирован (итог забега, ⚠ ракет может не хватить);
// ?mock=after — только вышел, копии трюма после забега ещё нет («ждём копию трюма»).
// ?first=1 — самый первый запуск (блок «первый запуск» на «Сейчас»).
// ?ask=split|party — вопрос оверлея о делёжке лута. ?toast=run|baseline|no_before|in_run — уведомление о копии трюма. ?esi=none — ни один персонаж не подключён к ESI,
// ?esi=expired — у всех «вход устарел». Тиры: раньше T3/T4, последние дни — T5 Electrical.
// «Забеги»: группа из трёх своих окон (Main + Alt + Third, у Third нет данных о луте); ?grplost=1 — Third потерял корабль.
// ?lang=en|ru|… — язык интерфейса, ?theme=dark|light|system — тема главного окна (поверх сохранённых настроек).
// «Маршрут в игре» («Системы»): первый раз у персонажа — «вход» с правом ставить маршрут; ?route=fail — персонаж
// не в игре, ?route=net — нет связи, ?route=noscope — право не выдано. ?esi=two — оба персонажа с действующим входом.
// Обмен результатами (мок сервера): ?share=on — обмен уже включён (Pilot-7F3A, статусы у нескольких забегов);
// ?sharemode=off|always — режим при ?share=on (по умолчанию «спрашивать»);
// ?share=fail — подключение не проходит; ?server=none — в сборке нет адреса сервера. В ?mock=idle|after с
// ?share=on — вопрос «Поделиться забегом?» в оверлее (2 мин от «выхода»).

import type {
  ShareAnswer, ShareBlocks, ShareInfo, ShareMode, SharePreview, ShareStatus, SharingSettings, ShareAsk, RouteDone, RouteInfo,
  Ask, CharLive, Consumable, CurrentFilament, Readiness, SupplyCheck, UseStat, DayStats, Enemy, MobRow, RoomThreat, ThreatKind, EsiAppInfo, EsiCharacter, Fit, FitModule, FitQty, FitRow, HistoryInfo, FilamentRow, ProfitBreakdown, ProfitDay, ProfitMode, ProfitSource, Stock, FilamentChoice, RunLoot, DayDetail, CargoOutcome, LiveRun, ProfitItem, ProfitReport, RoomSummary, RunSummary, Settings, Snapshot, Stats, TierSource, Verdict,
  CharCombat, EveWindow, MbState, GroupLootGap, RunGroup,
  SystemHit, SystemHours, SystemRow, SystemsQuery, SystemsView, SysStats,
} from './types';
import { MOCK_MAP } from './mockMap';
import { calmScore, DEFAULT_SYSTEMS, displaySec, isHighsec } from './systemsModel';
import { filamentLabel } from './tiers';
import { DEFAULT_SOUNDS } from './sound/alerts';
import { cycleList, DEFAULT_MULTIBOX, normalizeMb } from './multibox/model';

export type MockMode = 'tight' | 'danger' | 'idle' | 'after' | 'nologs' | 'start' | 'group' | 'multi' | 'grpafter';

export function mockMode(): MockMode {
  const q = new URLSearchParams(location.search).get('mock') ?? (location.hash.split('?')[1] ? new URLSearchParams(location.hash.split('?')[1]).get('mock') : null);
  if (q === 'danger' || q === 'idle' || q === 'after' || q === 'nologs' || q === 'start' || q === 'group' || q === 'multi' || q === 'grpafter') return q;
  return 'tight';
}

const MAIN = { id: 90000001, name: 'Main Pilot' };
const ALT = { id: 90000002, name: 'Alt Pilot' };
/** Третье окно группы из трёх кораблей: к ESI не подключён, копий трюма нет — лута у него не видно. */
const THIRD = { id: 90000003, name: 'Third Pilot' };

const RUN_LIMIT = 1200;
const TRANSIT_S = 7; // переход через ворота между комнатами

// ── детерминированный ГСЧ ────────────────────────────────────────────────
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rand = rng(20261204);
const gauss = () => (rand() + rand() + rand() - 1.5) / 1.5; // ~[-1..1]
const pick = <T,>(items: [T, number][]): T => {
  const total = items.reduce((a, [, w]) => a + w, 0);
  let r = rand() * total;
  for (const [v, w] of items) if ((r -= w) <= 0) return v;
  return items[items.length - 1][0];
};

function uuid(): string {
  const h = () => Math.floor(rand() * 16).toString(16);
  const part = (n: number) => Array.from({ length: n }, h).join('');
  return `${part(8)}-${part(4)}-5${part(3)}-a${part(3)}-${part(12)}`;
}

// ── спавны ───────────────────────────────────────────────────────────────
const SPAWN_AVG: Record<string, number> = {
  Tessella: 450, Ephialtes: 180, Lucid: 190, Lucifer: 210, Kikimora: 200, Damavik: 200, Leshak: 400,
};

const SPAWN_ENEMIES: Record<string, { name: string; family: string; n: number }[]> = {
  Tessella: [
    { name: 'Benthic Abyssal Overmind', family: 'Rogue Drone', n: 1 },
    { name: 'Strikeneedle Tessella', family: 'Rogue Drone', n: 2 },
    { name: 'Blastneedle Tessella', family: 'Rogue Drone', n: 2 },
    { name: 'Spearneedle Tessella', family: 'Rogue Drone', n: 1 },
  ],
  Ephialtes: [
    { name: 'Ephialtes Lancer', family: 'Ephialtes', n: 2 },
    { name: 'Ephialtes Spearfisher', family: 'Ephialtes', n: 1 },
    { name: 'Ephialtes Dissipator', family: 'Ephialtes', n: 2 },
    { name: 'Ephialtes Entangler', family: 'Ephialtes', n: 1 },
    { name: 'Ephialtes Confuser', family: 'Ephialtes', n: 1 },
  ],
  Lucid: [
    { name: 'Lucid Deepwatcher', family: 'Sleeper', n: 1 },
    { name: 'Lucid Firewatcher', family: 'Sleeper', n: 2 },
    { name: 'Lucid Warden', family: 'Sleeper', n: 2 },
  ],
  Lucifer: [
    { name: 'Lucifer Cynabal', family: 'Rogue Drone', n: 1 },
    { name: 'Lucifer Dramiel', family: 'Rogue Drone', n: 3 },
  ],
  Kikimora: [
    { name: 'Starving Kikimora', family: 'Triglavian', n: 2 },
    { name: 'Striking Damavik', family: 'Triglavian', n: 3 },
  ],
  Damavik: [
    { name: 'Striking Damavik', family: 'Triglavian', n: 4 },
    { name: 'Anchoring Damavik', family: 'Triglavian', n: 2 },
  ],
  Leshak: [
    { name: 'Blinding Leshak', family: 'Triglavian', n: 1 },
    { name: 'Starving Vedmak', family: 'Triglavian', n: 2 },
  ],
};

// справочник способностей (как crates/abyss-core/src/npc_ref.rs — только мобы мока)
const NPC_REF: Record<string, ThreatKind[]> = {
  'Ephialtes Spearfisher': ['scram'], 'Ephialtes Dissipator': ['neut'], 'Ephialtes Entangler': ['web'], 'Ephialtes Confuser': ['td'],
  'Lucid Deepwatcher': ['paint'], 'Lucid Firewatcher': ['neut'], 'Lucid Warden': ['web'], 'Lucifer Cynabal': ['web', 'neut'],
  'Anchoring Damavik': ['scram'], 'Blinding Leshak': ['damp', 'rep'], 'Starving Vedmak': ['neut'], 'Benthic Abyssal Overmind': ['web'],
};
const THREAT_ORDER: ThreatKind[] = ['scram', 'web', 'neut', 'ecm', 'damp', 'td', 'paint', 'rep', 'dps'];
const rand2 = rng(7); // отдельный генератор — история забегов не меняется

/** Угрозы комнаты как в ядре: журнал (нейт, скрам, урон) + справочник (чего журнал не показал). */
function mockThreats(en: Enemy[], withRef: boolean): RoomThreat[] {
  const out: RoomThreat[] = [];
  const neut = en.filter((e) => e.neut_gj).sort((a, b) => b.neut_gj! - a.neut_gj!);
  if (neut.length) out.push({ kind: 'neut', source: 'log', mobs: neut.map((e) => ({ name: e.name, amount: e.neut_gj })) });
  const scr = en.filter((e) => e.scrams).sort((a, b) => b.scrams! - a.scrams!);
  if (scr.length) out.push({ kind: 'scram', source: 'log', mobs: scr.map((e) => ({ name: e.name, amount: e.scrams })) });
  if (withRef) {
    for (const k of THREAT_ORDER) {
      const logged = out.filter((t) => t.kind === k).flatMap((t) => t.mobs.map((m) => m.name));
      const mobs = en.filter((e) => (NPC_REF[e.name] ?? []).includes(k) && !logged.includes(e.name)).map((e) => ({ name: e.name }));
      if (mobs.length) out.push({ kind: k, source: 'ref', mobs });
    }
  }
  const dps = en.filter((e) => e.dmg_in).sort((a, b) => b.dmg_in! - a.dmg_in!).slice(0, 2);
  if (dps.length) out.push({ kind: 'dps', source: 'log', mobs: dps.map((e) => ({ name: e.name, amount: e.dmg_in })) });
  return out.sort((a, b) => THREAT_ORDER.indexOf(a.kind) - THREAT_ORDER.indexOf(b.kind) || (a.source === 'log' ? -1 : 1));
}

const enemyList = (spawn: string) =>
  spawn.split('+').flatMap((sp) => (SPAWN_ENEMIES[sp] ?? []).flatMap((e) => Array(e.n).fill(e.name) as string[]));

const ROOM_WEIGHTS: [string, number][][] = [
  [['Ephialtes', 3], ['Lucid', 3], ['Lucifer', 2], ['Kikimora', 2], ['Damavik', 2], ['Tessella', 1]],
  [['Ephialtes', 3], ['Lucid', 3], ['Lucifer', 2], ['Kikimora', 2], ['Damavik', 2], ['Tessella', 1.2]],
  [['Tessella', 4], ['Ephialtes', 1], ['Lucid', 1], ['Lucifer', 1], ['Kikimora', 1], ['Damavik', 1]],
];

// ── история: ~35 забегов за 26.11–04.12.2026 ─────────────────────────────
const pad = (n: number) => String(n).padStart(2, '0');
function isoLocal(d: Date) {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}
const addS = (iso: string, s: number) => isoLocal(new Date(new Date(iso).getTime() + s * 1000));

const BASE_NOW = '2026-12-04T21:47:30';

type Draft = { char: typeof MAIN; start: string; kind: 'completed' | 'single_room' | 'unclear'; weather: [string, number]; rooms: { spawn: string; d: number }[]; fixed?: boolean };

function buildHistory(): RunSummary[] {
  const perDay: [string, number, number][] = [
    ['2026-11-26', 4, 19], ['2026-11-27', 3, 20], ['2026-11-28', 6, 15], ['2026-11-29', 5, 14],
    ['2026-11-30', 2, 21], ['2026-12-01', 4, 19], ['2026-12-02', 3, 20], ['2026-12-03', 4, 19], ['2026-12-04', 7, 17],
  ];
  const drafts: Draft[] = [];
  let singleLeft = 4;
  let k = 0;
  for (const [day, n, hour] of perDay) {
    let t = new Date(`${day}T${pad(hour)}:${pad(Math.floor(rand() * 40))}:${pad(Math.floor(rand() * 60))}`);
    for (let i = 0; i < n; i++, k++) {
      const char = k % 9 === 4 ? ALT : MAIN;
      const weather: [string, number] = k % 11 === 7 ? ['Dark', 2] : ['Electrical', rand() < 0.55 ? 3 : 2];
      let kind: Draft['kind'] = 'completed';
      if (singleLeft > 0 && (k === 3 || k === 12 || k === 21 || k === 30)) { kind = 'single_room'; singleLeft--; }
      if (k === 17) kind = 'unclear';
      const rooms: Draft['rooms'] = [];
      if (kind === 'single_room') {
        rooms.push({ spawn: rand() < 0.5 ? 'Leshak' : 'Leshak+Tessella', d: Math.round(270 + rand() * 310) });
      } else {
        for (let r = 0; r < 3; r++) {
          const sp = pick(ROOM_WEIGHTS[r]);
          rooms.push({ spawn: sp, d: Math.max(95, Math.round(SPAWN_AVG[sp] * (1 + 0.28 * gauss()))) });
        }
        if (kind === 'unclear') rooms.pop();
      }
      const d: Draft = { char, start: isoLocal(t), kind, weather, rooms };
      if (k === 22) { // лучший забег 6:14
        d.rooms = [{ spawn: 'Ephialtes', d: 112 }, { spawn: 'Lucid', d: 108 }, { spawn: 'Damavik', d: 140 }];
        d.kind = 'completed'; d.fixed = true; d.char = MAIN;
      }
      drafts.push(d);
      const dur = d.rooms.reduce((a, r) => a + r.d, 0) + TRANSIT_S * (d.rooms.length - 1);
      t = new Date(t.getTime() + (dur + 240 + rand() * 600) * 1000);
    }
  }

  // калибровка комнат пройденных забегов под реальные средние 3:38 / 3:24 / 5:00
  const target = [218, 204, 300];
  const comp = drafts.filter((d) => d.kind === 'completed');
  for (let r = 0; r < 3; r++) {
    const fixedSum = comp.filter((d) => d.fixed).reduce((a, d) => a + d.rooms[r].d, 0);
    const free = comp.filter((d) => !d.fixed);
    const freeSum = free.reduce((a, d) => a + d.rooms[r].d, 0);
    const f = (target[r] * comp.length - fixedSum) / freeSum;
    free.forEach((d) => (d.rooms[r].d = Math.round(d.rooms[r].d * f)));
  }

  return drafts.map((d) => {
    let cursor = d.start;
    const rooms: RoomSummary[] = d.rooms.map((r, i) => {
      const dmgOut = Math.round(r.d * (420 + rand() * 160));
      const room: RoomSummary = {
        idx: i + 1, started_at: cursor, duration_s: r.d, spawn: r.spawn, enemies: enemyList(r.spawn),
        dmg_out: dmgOut, dmg_in: Math.round(dmgOut * (0.06 + rand() * 0.1)),
        enemy_stats: r.spawn.split('+').flatMap((sp) => (SPAWN_ENEMIES[sp] ?? []).map((e): Enemy => {
          const hits_out = Math.round(r.d / 6 * e.n * (0.6 + rand() * 0.8));
          const hits_in = Math.round(r.d / 14 * e.n * (0.4 + rand()));
          const ab = NPC_REF[e.name] ?? [];
          return {
            name: e.name, family: e.family, hits_out, hits_in, abilities: ab,
            dmg_out: Math.round(hits_out * (900 + rand2() * 500)), dmg_in: Math.round(hits_in * (60 + rand2() * 140)),
            neut_gj: ab.includes('neut') ? Math.round(e.n * r.d * (2 + rand2() * 4)) : 0,
            scrams: ab.includes('scram') && rand2() < 0.8 ? Math.round(2 + rand2() * 6) : 0,
          };
        })).sort((a, b) => b.hits_out + b.hits_in - a.hits_out - a.hits_in),
      };
      room.threats = mockThreats(room.enemy_stats!, false);
      cursor = addS(cursor, r.d + TRANSIT_S);
      return room;
    });
    const duration = rooms.reduce((a, r) => a + r.duration_s, 0) + TRANSIT_S * (rooms.length - 1);
    return {
      id: uuid(), char_id: d.char.id, char_name: d.char.name, started_at: d.start, ended_at: addS(d.start, duration),
      duration_s: duration, status: d.kind, weather: d.weather[0], weather_level: d.weather[1], rooms,
      dmg_out: rooms.reduce((a, r) => a + r.dmg_out, 0), dmg_in: rooms.reduce((a, r) => a + r.dmg_in, 0), loot_isk: null, ship_type_id: null, ship_name: null,
      tier: null, tier_source: null, filament: null, filament_candidates: [],
    } satisfies RunSummary;
  }).sort((a, b) => b.started_at.localeCompare(a.started_at));
}

export const HISTORY = buildHistory();
const ESI_FROM_TIERS = '2026-11-28';

/** type_id филамента — как `tiers::FILAMENT_TYPE_IDS` в ядре (строка — тир, столбец — погода). */
const FILAMENT_TYPE_IDS = [
  [56131, 56132, 56133, 56134, 56136], [47765, 47762, 47761, 47763, 47764], [47904, 47892, 47888, 47896, 47900], [47905, 47893, 47889, 47897, 47901],
  [47906, 47894, 47890, 47898, 47902], [47907, 47895, 47891, 47899, 47903], [56139, 56140, 56141, 56142, 56143],
];
function mockFilamentTypeId(tier: number, weather: string): number | null {
  const w = ['Electrical', 'Dark', 'Exotic', 'Firestorm', 'Gamma'].indexOf(weather);
  return w < 0 ? null : FILAMENT_TYPE_IDS[tier]?.[w] ?? null;
}

// ── тиры: 26–28.11 — T3, 29.11–01.12 — T4, со 2.12 — T5 Electrical ──────
function setTier(r: RunSummary, tier: number | null, src: TierSource | null) {
  r.tier = tier;
  r.tier_source = tier == null ? null : src;
  r.filament = tier != null && (src === 'manual' || src === 'esi' || src === 'cargo') ? filamentLabel(tier, r.weather) : null;
}
[...HISTORY].reverse().forEach((r, i) => {
  const d = r.started_at.slice(0, 10);
  const tier = d < '2026-11-29' ? 3 : d < '2026-12-02' ? 4 : 5;
  const hasOvermind = r.rooms.some((x) => x.spawn.includes('Tessella'));
  const src: TierSource | null = d >= '2026-12-03' ? 'manual' : d >= ESI_FROM_TIERS ? 'esi' : hasOvermind ? 'overmind' : null;
  setTier(r, src ? tier : null, src);
  if (i === 14) { setTier(r, null, null); r.filament_candidates = ['Raging Electrical', 'Raging Dark']; }
});


// ── ESI: корабли и учёт лута ───────────────────────────────────────────
// Сценарий как у пользователя: ESI подключён вечером 04.12 (между забегами). До этого — только история
// кошелька: 26–29.11 куплены филаменты (29.11 — 34 Chaotic Electrical на 843 млн), продажи лута по дням
// (03.12 — Triglavian Survey Database на 725 млн), на складе в момент подключения ~809 млн лута.
// «Деньги» показывают минусы 26–29.11 и плюс 03.12; «Заработано» — оценку по времени в абиссе.
const SHIP_FROM = '2026-11-28';
const lrand = rng(4242);
const SHIPS: Record<number, [number, string][]> = {
  [MAIN.id]: [[17715, 'Gila'], [17715, 'Gila'], [17715, 'Gila'], [17843, 'Vexor Navy Issue']],
  [ALT.id]: [[12005, 'Ishtar']],
};

type LootDef = { type_id: number; name: string; unit: number; qty: [number, number]; p: number };
const LOOT: LootDef[] = [
  { type_id: 48121, name: 'Triglavian Survey Database', unit: 100_000, qty: [40, 95], p: 1 },
  { type_id: 52306, name: 'Zero-Point Condensate', unit: 48_000, qty: [20, 70], p: 0.7 },
  { type_id: 47975, name: 'Crystalline Isogen-10', unit: 265_000, qty: [2, 9], p: 0.55 },
  { type_id: 47410, name: 'Gravid 10MN Afterburner Mutaplasmid', unit: 3_400_000, qty: [1, 1], p: 0.22 },
  { type_id: 47702, name: 'Unstable Stasis Webifier Mutaplasmid', unit: 9_800_000, qty: [1, 1], p: 0.1 },
  { type_id: 47839, name: 'Decayed Heavy Energy Neutralizer Mutaplasmid', unit: 1_350_000, qty: [1, 1], p: 0.3 },
];
type FilDef = { type_id: number; name: string; label: string; tier: number; unit: number };
const FIL: Record<string, FilDef> = {
  fierce: { type_id: 47766, name: 'Fierce Electrical Filament', label: 'Fierce Electrical', tier: 3, unit: 2_100_000 },
  raging: { type_id: 47900, name: 'Raging Electrical Filament', label: 'Raging Electrical', tier: 4, unit: 6_200_000 },
  chaotic: { type_id: 56133, name: 'Chaotic Electrical Filament', label: 'Chaotic Electrical', tier: 5, unit: 24_800_000 },
};

const RUN_LOOT = new Map<string, RunLoot>();
/** Забег «в группе с другим игроком» (доля 1/3) и группа своих окон — для ?ask=. */
let PARTY_RUN = '';
let GROUP_RUNS: string[] = [];

/** Событие учёта: history — сделка до подключения, exact — точный учёт по снимкам. */
type Ev = { char_id: number; day: string; source: 'history' | 'exact'; kind: 'loot' | 'burn' | 'mutated' | 'supply'; sold: boolean; type_id: number; name: string; qty: number; isk: number };

// точка отсчёта основного персонажа — перед третьим забегом 04.12; Alt — 30.11
const DAY4 = HISTORY.filter((r) => r.char_id === MAIN.id && r.started_at.startsWith('2026-12-04')).map((r) => r.started_at).sort();
const BASELINE_AT = addS(DAY4[Math.min(2, DAY4.length - 1)], -60);
const ALT_BASELINE = '2026-11-30T19:02:00';
const baselineOf = (charId: number) => (charId === MAIN.id ? BASELINE_AT : ALT_BASELINE);

const EVENTS: Ev[] = [];
const BUYS: { char_id: number; day: string; f: FilDef; qty: number }[] = [
  { char_id: MAIN.id, day: '2026-11-26', f: FIL.fierce, qty: 25 },
  { char_id: MAIN.id, day: '2026-11-28', f: FIL.raging, qty: 30 },
  { char_id: MAIN.id, day: '2026-11-29', f: FIL.chaotic, qty: 34 },
];
// на складе в момент подключения: Chaotic 6, Raging 2 → остальное сожжено
const BASE_FILS: Record<number, number> = { [FIL.chaotic.type_id]: 6, [FIL.raging.type_id]: 2 };
{
  const keep = { ...BASE_FILS };
  for (const b of [...BUYS].reverse()) { // склад «закрывает» самые свежие покупки (как в ядре)
    const k = Math.min(b.qty, keep[b.f.type_id] ?? 0);
    keep[b.f.type_id] = (keep[b.f.type_id] ?? 0) - k;
    if (b.qty > k) EVENTS.push({ char_id: b.char_id, day: b.day, source: 'history', kind: 'burn', sold: false, type_id: b.f.type_id, name: b.f.name, qty: b.qty - k, isk: (b.qty - k) * b.f.unit });
  }
}
const SALES: [string, number, number][] = [ // день, type_id, кол-во — по цене продажи (+4% к buy Jita)
  ['2026-11-27', 47975, 65], ['2026-11-30', 47410, 16], ['2026-12-01', 52306, 2300], ['2026-12-01', 47702, 3], ['2026-12-03', 48121, 6970],
];
for (const [day, t, qty] of SALES) {
  const d = LOOT.find((x) => x.type_id === t)!;
  EVENTS.push({ char_id: MAIN.id, day, source: 'history', kind: 'loot', sold: true, type_id: t, name: d.name, qty, isk: Math.round(qty * d.unit * 1.04) });
}
const BASE_STOCK: Stock['items'] = [
  { type_id: 48121, name: 'Triglavian Survey Database', qty: 4200, isk: 4200 * 100_000 },
  { type_id: 47975, name: 'Crystalline Isogen-10', qty: 600, isk: 600 * 265_000 },
  { type_id: 52306, name: 'Zero-Point Condensate', qty: 2500, isk: 2500 * 48_000 },
  { type_id: 47410, name: 'Gravid 10MN Afterburner Mutaplasmid', qty: 20, isk: 20 * 3_400_000 },
  { type_id: 47702, name: 'Unstable Stasis Webifier Mutaplasmid', qty: 4, isk: 4 * 9_800_000 },
  { type_id: 47839, name: 'Decayed Heavy Energy Neutralizer Mutaplasmid', qty: 2, isk: 2 * 1_350_000 },
];
const BASE_STOCK_ISK = BASE_STOCK.reduce((a, i) => a + (i.isk ?? 0), 0);

const LAST_MAIN = HISTORY.find((r) => r.char_id === MAIN.id);
// после подключения — точный учёт по забегам: выпало по Jita, сожжён один филамент тира забега
for (const r of [...HISTORY].reverse()) {
  if (r.started_at.slice(0, 10) >= SHIP_FROM) {
    const ships = SHIPS[r.char_id];
    let [sid, sname] = ships[Math.floor(lrand() * ships.length)];
    if (r === LAST_MAIN) [sid, sname] = [17715, 'Gila']; // последний забег основного — на Gila (чек-лист «Сейчас»)
    r.ship_type_id = sid;
    r.ship_name = sname;
  }
  if (r.started_at < baselineOf(r.char_id)) continue;
  const day = r.started_at.slice(0, 10);
  const f = r.tier === 5 ? FIL.chaotic : r.tier === 3 ? FIL.fierce : FIL.raging;
  const mult = r.tier === 5 ? 5 : 2;
  EVENTS.push({ char_id: r.char_id, day, source: 'exact', kind: 'burn', sold: false, type_id: f.type_id, name: f.name, qty: 1, isk: f.unit });
  const loot: RunLoot = { isk_loot: 0, isk_burned: f.unit, isk_net: 0, items: [], burned: [{ name: f.label, qty: 1, isk: f.unit }], attribution: 'exact', mutated: 0, runs_in_window: 1 };
  RUN_LOOT.set(r.id, loot);
  if (r.status === 'unclear') continue;
  for (const d of LOOT) {
    if (lrand() > d.p) continue;
    const qty = (d.qty[0] + Math.floor(lrand() * (d.qty[1] - d.qty[0] + 1))) * (d.unit > 1e6 ? 1 : mult);
    EVENTS.push({ char_id: r.char_id, day, source: 'exact', kind: 'loot', sold: false, type_id: d.type_id, name: d.name, qty, isk: qty * d.unit });
    loot.items.push({ type_id: d.type_id, name: d.name, qty, isk: qty * d.unit });
  }
  if (EVENTS.length % 9 === 4) { EVENTS.push({ char_id: r.char_id, day, source: 'exact', kind: 'mutated', sold: false, type_id: 49738, name: 'Abyssal Stasis Webifier', qty: 1, isk: 0 }); loot.mutated = 1; }
}

// лут по забегам: последний забег основного персонажа — точно по копиям трюма; два перед ним — окно ESI на двоих (split);
// последний забег Alt — после последнего снимка (ждём синхронизацию); остальные — единственный в окне (exact)
{
  const fin = (l: RunLoot) => {
    l.isk_loot = l.items.reduce((a, i) => a + (i.isk ?? 0), 0);
    l.isk_burned = l.burned.reduce((a, b) => a + b.isk, 0);
    l.isk_net = l.isk_loot - l.isk_burned;
    l.items.sort((a, b) => (b.isk ?? 0) - (a.isk ?? 0));
  };
  const rv = HISTORY.filter((r) => r.char_id === MAIN.id && RUN_LOOT.has(r.id));
  const clip = RUN_LOOT.get(rv[0]?.id);
  if (clip) { clip.attribution = 'clipboard'; clip.copy_before = addS(rv[0].started_at, -95); clip.copy_after = addS(rv[0].ended_at!, 70); }
  const [a, b] = [rv[1], rv[2]];
  if (a && b) {
    const la = RUN_LOOT.get(a.id)!, lb = RUN_LOOT.get(b.id)!;
    const pool = new Map<number, { name: string; qty: number; isk: number }>();
    [...la.items, ...lb.items].forEach((i) => { const x = pool.get(i.type_id) ?? { name: i.name, qty: 0, isk: 0 }; x.qty += i.qty; x.isk += i.isk ?? 0; pool.set(i.type_id, x); });
    const tot = a.duration_s + b.duration_s;
    for (const [r, l] of [[a, la], [b, lb]] as const) {
      const w = r.duration_s / tot;
      l.items = [...pool.entries()].map(([type_id, x]) => ({ type_id, name: x.name, qty: x.qty * w, isk: x.isk * w }));
      l.attribution = 'split'; l.runs_in_window = 2;
    }
    la.copy_after = addS(a.ended_at!, 50);
  }
  const alt = HISTORY.find((r) => r.char_id === ALT.id && RUN_LOOT.has(r.id));
  if (alt) RUN_LOOT.set(alt.id, { isk_loot: 0, isk_burned: 0, isk_net: 0, items: [], burned: [], attribution: 'pending', mutated: 0, runs_in_window: 1 });
  const late = rv[3] && RUN_LOOT.get(rv[3].id);
  if (late) late.late = true;
  RUN_LOOT.forEach(fin);
  HISTORY.forEach((r) => { r.loot = RUN_LOOT.get(r.id) ?? null; });
  // в забеге был ещё один игрок (ремонтировал нас) — делили на троих: доля 1/3
  const pr = rv.find((r, i) => i >= 3 && r.loot?.attribution === 'exact' && r.status === 'completed');
  if (pr) {
    pr.party = { others: ['Other Pilot'], sources: ['rep'], size: 3 };
    PARTY_RUN = pr.id;
    applyShare(pr);
  }
  // два своих окна в одном абиссе: копия забега основного персонажа для Alt (+25 с), лут общий — делить на двоих
  const gr = rv.find((r) => r !== pr && (r.loot?.attribution === 'exact' || r.loot?.attribution === 'split') && r.status === 'completed');
  if (gr) {
    const alt: RunSummary = {
      ...gr, id: uuid(), char_id: ALT.id, char_name: ALT.name, started_at: addS(gr.started_at, 25), ended_at: addS(gr.ended_at!, 12),
      duration_s: gr.duration_s - 13, ship_type_id: 12005, ship_name: 'Ishtar', fit_hash: null, fit_stale: true,
      loot: { ...gr.loot!, items: gr.loot!.items.map((i) => ({ ...i, qty: Math.round(i.qty * 0.7), isk: (i.isk ?? 0) * 0.7 })), burned: [], isk_burned: 0, attribution: 'clipboard', copy_before: addS(gr.started_at, -60), copy_after: addS(gr.ended_at!, 90) },
    };
    fin(alt.loot!);
    for (const r of [gr, alt]) { r.group_id = gr.id; r.group_split = 'split'; r.entry_system = 'Jita'; }
    HISTORY.push(alt);
    HISTORY.sort((a, b) => b.started_at.localeCompare(a.started_at));
    GROUP_RUNS = [gr.id, alt.id];
    applyGroup(gr.id);
  }
  // три своих окна в одном абиссе (как в жалобе): лут по копиям у двух, у третьего данных нет; делить на троих.
  // Идентификаторы — своим ГСЧ, чтобы не сдвигать остальные детерминированные данные демо.
  const g3 = rv.find((r) => r !== pr && r !== gr && (r.loot?.attribution === 'exact' || r.loot?.attribution === 'split') && r.status === 'completed' && !r.group_id);
  if (g3) {
    const r3 = rng(3003);
    const id3 = () => Array.from({ length: 32 }, () => Math.floor(r3() * 16).toString(16)).join('').replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-');
    const fleet = { others: [], sources: ['esi_fleet' as const], fleet_size: 3 };
    const clone = (c: { id: number; name: string }, dt: number, de: number, loot: RunLoot | null): RunSummary => ({
      ...g3, id: id3(), char_id: c.id, char_name: c.name, started_at: addS(g3.started_at, dt), ended_at: addS(g3.ended_at!, de),
      duration_s: g3.duration_s - dt + de, fit_stale: false, party: fleet,
      rooms: g3.rooms.map((room) => ({ ...room, dmg_out: Math.round(room.dmg_out * (0.8 + r3() * 0.4)), dmg_in: Math.round(room.dmg_in * (0.6 + r3() * 0.8)) })),
      loot,
    });
    const altLoot: RunLoot = { ...g3.loot!, items: g3.loot!.items.map((i) => ({ ...i, qty: Math.round(i.qty * 0.8), isk: (i.isk ?? 0) * 0.8 })), burned: [], isk_burned: 0, attribution: 'clipboard', copy_before: addS(g3.started_at, -70), copy_after: addS(g3.ended_at!, 80) };
    fin(altLoot);
    const b = clone(ALT, 9, 13, altLoot);
    const c = clone(THIRD, 18, 4, null);
    // ?grplost=1 — третье окно группы потеряло корабль
    if (new URLSearchParams(location.search).get('grplost')) { c.status = 'lost'; c.rooms = c.rooms.slice(0, 2); }
    for (const r of [g3, b, c]) { r.group_id = g3.id; r.group_split = 'split'; r.entry_system = 'Jita'; r.party = fleet; }
    for (const r of [b, c]) { r.dmg_out = r.rooms.reduce((a, x) => a + x.dmg_out, 0); r.dmg_in = r.rooms.reduce((a, x) => a + x.dmg_in, 0); }
    // ?grptier=1 — филамент сжёг Alt (тир по трюму), у двух других окон — ручной T3 (как у владельца до 0.6.5)
    if (new URLSearchParams(location.search).get('grptier')) {
      for (const r of [g3, b, c]) r.weather = 'Exotic';
      setTier(b, 2, 'cargo');
      for (const r of [g3, c]) setTier(r, 3, 'manual');
    }
    HISTORY.push(b, c);
    HISTORY.sort((x, y) => y.started_at.localeCompare(x.started_at));
    applyGroup(g3.id);
  }
}

/** Почему у окна группы нет данных о луте — как `loot_gap_reason` в ядре. */
function gapReason(m: RunSummary): GroupLootGap['reason'] {
  if (m.loot?.attribution === 'pending') return 'pending';
  if (m.char_id !== MAIN.id && m.char_id !== ALT.id) return 'no_esi';
  return m.started_at < baselineOf(m.char_id) ? 'before_esi' : 'no_copy';
}

/** Как `attach_share` в ядре: «ваша доля» с учётом ответа «сколько делили» и общего лута группы. */
function groupMembers(gid: string) { return HISTORY.filter((r) => r.group_id === gid).sort((a, b) => a.started_at.localeCompare(b.started_at)); }
function known(m: RunSummary) { return !!m.loot && m.loot.attribution !== 'pending'; }
function applyShare(r: RunSummary) {
  const l = r.loot;
  if (!l) return;
  const members = r.group_id ? groupMembers(r.group_id) : [];
  const k = Math.max(1, members.length);
  const n = r.party?.size && r.party.size > k ? r.party.size : null;
  const split = k > 1 && r.group_split === 'split';
  const gnet = members.filter(known).reduce((a, m) => a + m.loot!.isk_net, 0);
  if (!split && !n) { l.isk_mine = null; l.share = null; l.share_label = null; return; }
  const share = n ? k / n : 1;
  l.isk_mine = (split ? gnet / k : l.isk_net) * share;
  l.share = share < 1 ? share : null;
  l.share_label = n ? (k === 1 ? `1/${n}` : `${k}/${n}`) : `1/${k} общего лута группы`;
}
function applyGroup(gid: string) {
  const ms = groupMembers(gid);
  const start = ms[0].started_at;
  const end = ms.map((m) => m.ended_at!).sort().pop()!;
  const k = ms.length;
  const kn = ms.filter(known);
  const isk = kn.length ? kn.reduce((a, m) => a + m.loot!.isk_net, 0) : null;
  const split = ms[0].group_split ?? null;
  const size = ms[0].party?.size ?? null;
  const share = size && size > k ? k / size : 1;
  const chars = ms.map((m) => m.char_name);
  const others = ms.flatMap((m) => m.party?.others ?? []).filter((o) => !chars.includes(o));
  const g: RunGroup = { id: gid, run_ids: ms.map((m) => m.id), chars, started_at: start,
    duration_s: Math.round((new Date(end).getTime() - new Date(start).getTime()) / 1000), split,
    isk_net: isk, loot_known: kn.length,
    isk_loot: kn.reduce((a, m) => a + m.loot!.isk_loot, 0), isk_burned: kn.reduce((a, m) => a + m.loot!.isk_burned, 0),
    isk_supplies: kn.reduce((a, m) => a + (m.loot!.isk_supplies ?? 0), 0),
    missing: ms.filter((m) => !known(m)).map((m) => ({ run_id: m.id, char_name: m.char_name, reason: gapReason(m) })),
    per_pilot: split === 'split' && isk != null ? (isk / k) * share : null,
    outsiders: others.length > 0 || ms.some((m) => (m.party?.fleet_size ?? 0) > k) || (size ?? 0) > k };
  ms.forEach((m) => { m.group = g; applyShare(m); });
}

// склад сейчас = при подключении + выпавшее после; филаменты — остаток
const STOCK: Stock = (() => {
  const items = new Map(BASE_STOCK.map((i) => [i.type_id, { ...i }]));
  EVENTS.filter((e) => e.source === 'exact' && e.kind === 'loot').forEach((e) => {
    const x = items.get(e.type_id) ?? { type_id: e.type_id, name: e.name, qty: 0, isk: 0 };
    x.qty += e.qty; x.isk = (x.isk ?? 0) + e.isk;
    items.set(e.type_id, x);
  });
  const burnedAfter = (t: number) => EVENTS.filter((e) => e.source === 'exact' && e.kind === 'burn' && e.type_id === t).reduce((a, e) => a + e.qty, 0);
  const list = [...items.values()].sort((a, b) => (b.isk ?? 0) - (a.isk ?? 0));
  return {
    at: addS(BASE_NOW, -30 * 60), isk: list.reduce((a, i) => a + (i.isk ?? 0), 0), mutated: 2, unpriced: 0, items: list,
    filaments: [
      { type_id: FIL.chaotic.type_id, label: FIL.chaotic.label, tier: 5, weather: 'Electrical', qty: Math.max(0, BASE_FILS[FIL.chaotic.type_id] + 10 - burnedAfter(FIL.chaotic.type_id)) },
      { type_id: FIL.raging.type_id, label: FIL.raging.label, tier: 4, weather: 'Electrical', qty: BASE_FILS[FIL.raging.type_id] },
      { type_id: 47888, label: 'Calm Electrical', tier: 1, weather: 'Electrical', qty: 6 },
    ],
  };
})();
// после подключения докуплено 10 Chaotic
BUYS.push({ char_id: MAIN.id, day: '2026-12-04', f: FIL.chaotic, qty: 10 });

const HIST_FROM = '2026-11-26';
const HISTORY_INFO: HistoryInfo = { baseline_at: BASELINE_AT, deals: 214, events: EVENTS.filter((e) => e.source === 'history').length, days: 9, from: '2026-11-26T12:40:00', stock_isk: BASE_STOCK_ISK, stock_items: BASE_STOCK };
const ALT_INFO: HistoryInfo = { baseline_at: ALT_BASELINE, deals: 0, events: 0, days: 0, from: null, stock_isk: 0, stock_items: [] };

const zeroBd = (): ProfitBreakdown => ({ sold: 0, stock: 0, dropped: 0, burned: 0 });
type ItemAcc = { kind: ProfitItem['kind']; type_id: number; name: string; parts: Map<ProfitSource, [number, number]> };
function addItem(m: Map<string, ItemAcc>, kind: ProfitItem['kind'], type_id: number, name: string, src: ProfitSource, qty: number, isk: number) {
  const k = `${kind}|${type_id}`;
  const it = m.get(k) ?? { kind, type_id, name, parts: new Map() };
  const p = it.parts.get(src) ?? [0, 0];
  it.parts.set(src, [p[0] + qty, p[1] + isk]);
  m.set(k, it);
}
function itemsOut(m: Map<string, ItemAcc>): ProfitItem[] {
  return [...m.values()].map((it) => {
    const parts = [...it.parts.entries()].map(([source, [q, isk]]) => ({ source, qty: Math.round(q), isk })).filter((p) => p.qty || p.isk).sort((a, b) => (b.isk ?? 0) - (a.isk ?? 0));
    return {
      type_id: it.type_id, name: it.name, kind: it.kind, qty: parts.reduce((a, p) => a + p.qty, 0), isk: it.kind === 'mutated' ? null : parts.reduce((a, p) => a + (p.isk ?? 0), 0),
      source: parts.length === 1 ? parts[0].source : 'mixed' as const, parts,
    };
  }).filter((i) => i.parts.length).sort((a, b) => (b.isk ?? 0) - (a.isk ?? 0));
}

/** Как `report.rs`: «Заработано» (оценка до подключения по времени в абиссе + точный учёт) или «Деньги». */
/** Забег с известным лутом (после подключения ESI или по копиям трюма) — только его время идёт в ISK/ч. */
const accounted = (r: RunSummary) => r.started_at >= baselineOf(r.char_id) || r.loot?.attribution === 'clipboard';

/** Настройки отчётов (как `ReportOpts` в ядре): начало учёта, оценка по истории продаж. */
type Opts = { from: string | null; est: boolean };
const NO_OPTS: Opts = { from: null, est: false };
const optsOf = (s: Settings): Opts => ({ from: s.stats_from ?? null, est: !!s.include_estimate });

function mockProfit(days?: number, charId?: number, mode: ProfitMode = 'earned', tier?: number, o: Opts = NO_OPTS): ProfitReport {
  const dfrom = days ? new Date(new Date(BASE_NOW).getTime() - days * 86400_000).toISOString().slice(0, 10) : null;
  const inRange = (d: string) => (!dfrom || d > dfrom) && (!o.from || d >= o.from);
  if (!o.est) mode = 'earned';
  const earned = mode === 'earned';
  const chars = charId == null ? [MAIN.id, ALT.id] : [charId];
  const runs = HISTORY.filter((r) => chars.includes(r.char_id));
  type Acc = { exIn: number; exOut: number; esIn: number; esOut: number; hasExact: boolean; bd: ProfitBreakdown; runs: number; time: number; tRuns: number; tTime: number; accT: number; tAccT: number; mutated: number };
  const dm = new Map<string, Acc>();
  const day = (d: string) => { let a = dm.get(d); if (!a) { a = { exIn: 0, exOut: 0, esIn: 0, esOut: 0, hasExact: false, bd: zeroBd(), runs: 0, time: 0, tRuns: 0, tTime: 0, accT: 0, tAccT: 0, mutated: 0 }; dm.set(d, a); } return a; };
  const items = new Map<string, ItemAcc>();
  for (const e of EVENTS.filter((x) => chars.includes(x.char_id))) {
    const hist = e.source === 'history';
    if (hist && (earned || !o.est)) continue;
    const a = day(e.day);
    if (e.kind === 'burn') { if (hist) a.esOut += e.isk; else a.exOut += e.isk; a.bd.burned += e.isk; }
    else if (e.kind === 'supply') { a.exOut += e.isk; a.bd.supplies = (a.bd.supplies ?? 0) + e.isk; }
    else if (e.kind === 'mutated') a.mutated += e.qty;
    else { if (hist) a.esIn += e.isk; else a.exIn += e.isk; if (e.sold) a.bd.sold += e.isk; else a.bd.dropped += e.isk; }
    if (!hist && e.kind !== 'mutated') a.hasExact = true;
    if (inRange(e.day)) addItem(items, e.kind, e.type_id, e.name, e.source, e.qty, e.isk);
  }
  if (earned && o.est && chars.includes(MAIN.id)) {
    const hist = EVENTS.filter((e) => e.char_id === MAIN.id && e.source === 'history');
    const sold = hist.filter((e) => e.kind === 'loot').reduce((a, e) => a + e.isk, 0);
    const burn = hist.filter((e) => e.kind === 'burn').reduce((a, e) => a + e.isk, 0);
    const time = new Map<string, number>();
    HISTORY.filter((r) => r.char_id === MAIN.id && r.started_at < BASELINE_AT && r.started_at.slice(0, 10) >= HIST_FROM)
      .forEach((r) => time.set(r.started_at.slice(0, 10), (time.get(r.started_at.slice(0, 10)) ?? 0) + r.duration_s));
    const total = [...time.values()].reduce((a, b) => a + b, 0);
    let frac = 0;
    time.forEach((s, d) => {
      const w = s / total, a = day(d);
      a.esIn += (sold + BASE_STOCK_ISK) * w; a.esOut += burn * w;
      a.bd.sold += sold * w; a.bd.stock += BASE_STOCK_ISK * w; a.bd.burned += burn * w;
      if (inRange(d)) frac += w;
    });
    if (frac > 0) {
      hist.forEach((e) => addItem(items, e.kind, e.type_id, e.name, 'history', e.qty * frac, e.isk * frac));
      BASE_STOCK.forEach((i) => addItem(items, 'loot', i.type_id, i.name, 'stock', i.qty * frac, (i.isk ?? 0) * frac));
    }
  }
  runs.forEach((r) => {
    const a = day(r.started_at.slice(0, 10));
    const acc = accounted(r);
    a.runs++; a.time += r.duration_s; if (acc) a.accT += r.duration_s;
    if (tier != null && r.tier === tier) { a.tRuns++; a.tTime += r.duration_s; if (acc) a.tAccT += r.duration_s; }
  });
  const tot = { exIn: 0, exOut: 0, esIn: 0, esOut: 0, time: 0, exTime: 0, mutated: 0, bd: zeroBd() };
  const outDays: ProfitDay[] = [];
  [...dm.entries()].sort(([x], [y]) => x.localeCompare(y)).forEach(([date, a]) => {
    if (!inRange(date) || date < HIST_FROM) return;
    let k = 1, nRuns = a.runs, t = a.time;
    if (tier != null) {
      if (!a.tRuns) return;
      k = a.time ? a.tTime / a.time : 0; nRuns = a.tRuns; t = a.tTime;
    }
    const bd: ProfitBreakdown = { sold: a.bd.sold * k, stock: a.bd.stock * k, dropped: a.bd.dropped * k, burned: a.bd.burned * k, supplies: (a.bd.supplies ?? 0) * k };
    const exIn = a.exIn * k, exOut = a.exOut * k, esIn = a.esIn * k, esOut = a.esOut * k;
    tot.exIn += exIn; tot.exOut += exOut; tot.esIn += esIn; tot.esOut += esOut; tot.time += t; tot.mutated += a.mutated;
    (Object.keys(bd) as (keyof ProfitBreakdown)[]).forEach((x) => (tot.bd[x] = (tot.bd[x] ?? 0) + (bd[x] ?? 0)));
    const isk_in = exIn + esIn, isk_out = exOut + esOut, net = isk_in - isk_out, turn = isk_in + isk_out, est = esIn + esOut;
    const source = est <= 0 ? 'exact' : !a.hasExact && est >= turn - 0.5 ? (earned ? 'estimate' : 'history') : 'mixed';
    if (source === 'exact' || source === 'mixed') tot.exTime += tier != null ? a.tAccT : a.accT;
    outDays.push({
      date, isk_in, isk_out, isk_net: net, runs: nRuns, run_time_s: t, isk_per_hour: t ? (net * 3600) / t : null, mutated: a.mutated, items: [],
      history_share: turn ? Math.min(1, est / turn) : 0, source, breakdown: bd, exact_net: exIn - exOut,
    });
  });
  const its = itemsOut(items);
  const fil = new Map<number, FilamentRow>();
  const row = (f: FilDef): FilamentRow => fil.get(f.type_id) ?? { type_id: f.type_id, label: f.label, tier: f.tier, weather: 'Electrical', bought_qty: 0, bought_isk: 0, burned_qty: 0, burned_isk: 0, left_qty: 0, spare_qty: 0, spare_isk: 0 };
  BUYS.filter((b) => chars.includes(b.char_id) && inRange(b.day)).forEach((b) => { const r = row(b.f); r.bought_qty += b.qty; r.bought_isk += b.qty * b.f.unit; fil.set(b.f.type_id, r); });
  its.filter((i) => i.kind === 'burn').forEach((i) => { const f = Object.values(FIL).find((x) => x.type_id === i.type_id)!; const r = row(f); r.burned_qty += i.qty; r.burned_isk += i.isk ?? 0; fil.set(f.type_id, r); });
  const filaments = [...fil.values()].map((r) => {
    r.left_qty = STOCK.filaments.find((f) => f.type_id === r.type_id)?.qty ?? 0;
    if (r.bought_qty > r.burned_qty) { r.spare_qty = r.bought_qty - r.burned_qty; r.spare_isk = (r.bought_isk / r.bought_qty) * r.spare_qty; }
    return r;
  }).sort((a, b) => (b.tier ?? -1) - (a.tier ?? -1));
  const isk_in = tot.exIn + tot.esIn, isk_out = tot.exOut + tot.esOut, net = isk_in - isk_out;
  return {
    has_data: true, isk_in, isk_out, isk_net: net, run_time_s: tot.time, isk_per_hour: tot.exTime ? ((tot.exIn - tot.exOut) * 3600) / tot.exTime : null,
    mutated: tot.mutated, unpriced: 0, days: outDays, items: its,
    exact: { isk_in: tot.exIn, isk_out: tot.exOut, isk_net: tot.exIn - tot.exOut },
    history: { isk_in: tot.esIn, isk_out: tot.esOut, isk_net: tot.esIn - tot.esOut },
    stock: charId === ALT.id ? null : STOCK, stock_baseline: charId === ALT.id ? 0 : BASE_STOCK_ISK, baseline_at: charId === ALT.id ? ALT_BASELINE : BASELINE_AT,
    mode, breakdown: tot.bd, filaments, tier: tier ?? null,
  };
}

/** «Заработано» по дням (все персонажи) — для статистики: доля забега по времени в абиссе. */
const earnedCache = new Map<boolean, Map<string, ProfitDay>>();
const earnedDay = (est: boolean) => {
  let m = earnedCache.get(est);
  if (!m) { m = new Map(mockProfit(undefined, undefined, 'earned', undefined, { from: null, est }).days.map((d) => [d.date, d])); earnedCache.set(est, m); }
  return m;
};
let OPTS: Opts = NO_OPTS; // текущие настройки отчётов (MockBackend)
const DAY_TIME = () => HISTORY.reduce((m, r) => m.set(r.started_at.slice(0, 10), (m.get(r.started_at.slice(0, 10)) ?? 0) + r.duration_s), new Map<string, number>());
/** Доля дня забега: итог (с оценкой, если включена) и только точный учёт (для ISK/ч). */
const ACC_TIME = () => HISTORY.filter(accounted).reduce((m, r) => m.set(r.started_at.slice(0, 10), (m.get(r.started_at.slice(0, 10)) ?? 0) + r.duration_s), new Map<string, number>());
const runShare = (r: RunSummary, dt: Map<string, number>, at: Map<string, number>) => {
  const d = r.started_at.slice(0, 10), p = earnedDay(OPTS.est).get(d), t = dt.get(d), ta = at.get(d);
  if (!p || !t) return null;
  const only = p.source === 'estimate' || p.source === 'history';
  return { net: (p.isk_net * r.duration_s) / t, exact: only || !ta || !accounted(r) ? null : ((p.exact_net ?? p.isk_net) * r.duration_s) / ta };
};
function profitOf(rs: RunSummary[]) {
  const dt = DAY_TIME(), at = ACC_TIME();
  const shares = rs.map((r) => runShare(r, dt, at));
  const known = rs.filter((_, i) => shares[i] != null);
  const net = shares.reduce<number>((a, x) => a + (x?.net ?? 0), 0);
  const exRuns = rs.filter((_, i) => shares[i]?.exact != null);
  const exNet = shares.reduce<number>((a, x) => a + (x?.exact ?? 0), 0);
  const time = exRuns.reduce((a, r) => a + r.duration_s, 0);
  return { isk_net: known.length ? net : null, isk_per_hour: time ? (exNet * 3600) / time : null };
}

// ── текущие фиты (ассеты ESI): два фита Gila и один VNI; у Ishtar фит не снят ──
let tid = 30000;
const md = (name: string, charge?: [string, number], mutated?: FitModule['mutated']): FitModule => ({
  type_id: mutated ? 47000 + (tid++ % 100) : (tid++, name.length * 97 + name.charCodeAt(0)), name: mutated ? `Abyssal ${mutated.source_name.replace(/ II$/, '')}` : name,
  charge: charge ? { type_id: charge[0].length * 31, name: charge[0], qty: charge[1] } : null, mutated: mutated ?? null,
});
const q = (name: string, qty: number): FitQty => ({ type_id: name.length * 53 + name.charCodeAt(1), name, qty });
const rep = (n: number, m: () => FitModule) => Array.from({ length: n }, m);
const WEB_MUT: FitModule['mutated'] = {
  source_type_id: 527, source_name: 'Stasis Webifier II', mutator_type_id: 47702, mutator_name: 'Unstable Stasis Webifier Mutaplasmid',
  attrs: [['Скорость', -62.4], ['Оптимал', 15210], ['CPU', 23.1], ['Капа за цикл', 4.6]],
};
const DDA_MUT: FitModule['mutated'] = {
  source_type_id: 4405, source_name: 'Drone Damage Amplifier II', mutator_type_id: 60478, mutator_name: 'Radical Drone Damage Amplifier Mutaplasmid',
  attrs: [['Урон дронов', 24.8], ['CPU', 31.5]],
};
function eftOf(f: Fit): string {
  const line = (m: FitModule) => `${m.mutated ? m.mutated.source_name : m.name}${m.charge ? `, ${m.charge.name}` : ''}`;
  const mods = [f.low, f.med, f.high, f.rig, f.subsystem].filter((v) => v.length).map((v) => v.map(line).join('\n')).join('\n\n');
  const rest = [f.drones, f.cargo_summary].filter((v) => v.length).map((v) => '\n\n\n' + v.map((x) => `${x.name} x${x.qty}`).join('\n')).join('');
  return `[${f.ship_name}, Abyss ${f.fit_hash.slice(0, 4).toUpperCase()}]\n${mods}${rest}\n`;
}
function mkFit(f: Omit<Fit, 'eft' | 'subsystem' | 'taken_at'>): Fit {
  const fit: Fit = { ...f, subsystem: [], taken_at: '2026-12-04T18:00:00', eft: '' };
  fit.eft = eftOf(fit);
  return fit;
}
const SCOURGE: [string, number] = ['Caldari Navy Scourge Light Missile', 40];
const GILA_A = mkFit({
  ship_type_id: 17715, ship_name: 'Gila', ship_item_id: 1041234567890, fit_hash: 'a3f2c19e07b4d851',
  high: rep(2, () => md('Rapid Light Missile Launcher II', SCOURGE)),
  med: [md('Large Shield Extender II'), md('Large Shield Extender II'), md('Multispectrum Shield Hardener II'), md('', undefined, WEB_MUT), md('10MN Afterburner II')],
  low: [md('Drone Damage Amplifier II'), md('Drone Damage Amplifier II'), md('', undefined, DDA_MUT)],
  rig: rep(3, () => md('Medium Core Defense Field Extender I')),
  drones: [q('Vespa II', 2)],
  cargo_summary: [q('Caldari Navy Scourge Light Missile', 1840), q('Nanite Repair Paste', 50)],
});
const GILA_B = mkFit({
  ...GILA_A, fit_hash: '5be81d0c9a2f7e34',
  med: [md('Large Shield Extender II'), md('Large Shield Extender II'), md('Multispectrum Shield Hardener II'), md('', undefined, WEB_MUT), md('Missile Guidance Computer II', ['Missile Range Script', 1])],
  low: rep(3, () => md('Drone Damage Amplifier II')),
  cargo_summary: [q('Caldari Navy Scourge Light Missile', 2000), q('Missile Precision Script', 1)],
});
const VNI_A = mkFit({
  ship_type_id: 17843, ship_name: 'Vexor Navy Issue', ship_item_id: 1041234567999, fit_hash: 'c07d4e91b2a85f16',
  high: [md('Drone Link Augmentor II')],
  med: [md('10MN Afterburner II'), md('Stasis Webifier II'), md('Medium Capacitor Booster II', ['Navy Cap Booster 400', 1]), md('Large Cap Battery II')],
  low: [md('Medium Armor Repairer II'), md('Medium Armor Repairer II'), md('Drone Damage Amplifier II'), md('Drone Damage Amplifier II'), md('Energized Adaptive Nano Membrane II')],
  rig: [md('Medium Auxiliary Nano Pump I'), md('Medium Auxiliary Nano Pump I'), md('Medium Capacitor Control Circuit I')],
  drones: [q('Hammerhead II', 5), q('Hobgoblin II', 5)],
  cargo_summary: [q('Nanite Repair Paste', 100), q('Navy Cap Booster 400', 24)],
});
const CUR_FITS: Fit[] = [GILA_A, GILA_B, VNI_A];
for (const r of HISTORY) {
  if (r.ship_name === 'Gila') { r.fit_hash = (r.started_at.slice(0, 10) < '2026-12-02' ? GILA_B : GILA_A).fit_hash; r.ship_item_id = GILA_A.ship_item_id; r.fit_stale = false; }
  else if (r.ship_name === 'Vexor Navy Issue') { r.fit_hash = VNI_A.fit_hash; r.ship_item_id = VNI_A.ship_item_id; r.fit_stale = false; }
  else if (r.ship_name) { r.fit_hash = null; r.ship_item_id = 1041234500001; r.fit_stale = true; }
}

// ── расход зарядов и расходников (по паре копий трюма; ~2/3 забегов с кораблём) ──
const CONS_ID: Record<string, number> = {
  'Caldari Navy Scourge Light Missile': 27361, 'Nanite Repair Paste': 28668, "Agency 'Hardshell' TB5 Dose II": 46002, 'Navy Cap Booster 400': 32014,
};
const KIND: Record<string, Consumable['kind']> = { 'Nanite Repair Paste': 'paste', "Agency 'Hardshell' TB5 Dose II": 'booster' };
const cons = (name: string, qty: number): Consumable => ({ type_id: CONS_ID[name], name, kind: KIND[name] ?? 'charge', qty });
{
  const crand = rng(99);
  for (const r of [...HISTORY].reverse()) {
    if (!r.ship_name || crand() > 0.68) continue;
    const t5 = r.tier === 5 ? 1.3 : 1;
    if (r.ship_name === 'Gila') {
      r.consumables = [cons('Caldari Navy Scourge Light Missile', Math.round((1250 + crand() * 450) * t5)), cons('Nanite Repair Paste', Math.round(8 + crand() * 30))];
      if (crand() < 0.5) r.consumables.push(cons("Agency 'Hardshell' TB5 Dose II", 1));
    } else if (r.ship_name === 'Vexor Navy Issue') {
      r.consumables = [cons('Navy Cap Booster 400', Math.round(6 + crand() * 9)), cons('Nanite Repair Paste', Math.round(20 + crand() * 40))];
    }
  }
}

// последний забег основного — по копиям трюма: выпал такой же филамент (+1), чертёж без цены, расходники −X
const SUPPLY_UNIT: Record<string, number> = { 'Caldari Navy Scourge Light Missile': 180, 'Nanite Repair Paste': 24_000, "Agency 'Hardshell' TB5 Dose II": 4_100_000, 'Navy Cap Booster 400': 9_500 };
{
  const r = LAST_MAIN;
  const l = r?.loot;
  if (r && l && l.attribution === 'clipboard') {
    if (!r.consumables) r.consumables = [cons('Caldari Navy Scourge Light Missile', 1460), cons('Nanite Repair Paste', 22), cons("Agency 'Hardshell' TB5 Dose II", 1)];
    const day = r.started_at.slice(0, 10);
    l.items.push({ type_id: FIL.chaotic.type_id, name: FIL.chaotic.name, qty: 1, isk: FIL.chaotic.unit });
    l.items.push({ type_id: 60001, name: 'Veles Supratidal Entropic Disintegrator Blueprint', qty: 1, isk: null });
    EVENTS.push({ char_id: r.char_id, day, source: 'exact', kind: 'loot', sold: false, type_id: FIL.chaotic.type_id, name: FIL.chaotic.name, qty: 1, isk: FIL.chaotic.unit });
    l.supplies = r.consumables.map((c) => ({ ...c, isk: c.qty * (SUPPLY_UNIT[c.name] ?? 0) }));
    l.supplies.forEach((x) => EVENTS.push({ char_id: r.char_id, day, source: 'exact', kind: 'supply', sold: false, type_id: x.type_id, name: x.name, qty: x.qty, isk: x.isk ?? 0 }));
    l.isk_loot = l.items.reduce((a, i) => a + (i.isk ?? 0), 0);
    l.isk_supplies = l.supplies.reduce((a, x) => a + (x.isk ?? 0), 0);
    l.isk_net = l.isk_loot - l.isk_burned - l.isk_supplies;
    l.items.sort((a, b) => (b.isk ?? -1) - (a.isk ?? -1));
  }
}

/** Как `supplies::use_stats` в ядре: по (корабль, тир) — среднее, максимум, p90 за забег. */
function byConsumable(runs: RunSummary[]): UseStat[] {
  const g = new Map<string, RunSummary[]>();
  runs.filter((r) => r.consumables).forEach((r) => { const k = `${r.ship_type_id}|${r.tier}`; g.set(k, [...(g.get(k) ?? []), r]); });
  const out: UseStat[] = [];
  g.forEach((rs) => {
    const names = [...new Set(rs.flatMap((r) => r.consumables!.map((c) => c.name)))];
    names.forEach((name) => {
      const v = rs.map((r) => r.consumables!.filter((c) => c.name === name).reduce((a, c) => a + c.qty, 0)).sort((a, b) => a - b);
      out.push({
        ship_type_id: rs[0].ship_type_id, ship: rs[0].ship_name ?? 'Неизвестно', fit_hash: null, tier: rs[0].tier, type_id: CONS_ID[name], name, kind: KIND[name] ?? 'charge',
        runs: rs.length, avg: v.reduce((a, b) => a + b, 0) / v.length, max: v[v.length - 1], p90: v[Math.max(0, Math.ceil(v.length * 0.9) - 1)],
      });
    });
  });
  return out.sort((a, b) => a.ship.localeCompare(b.ship) || (b.tier ?? -1) - (a.tier ?? -1) || b.avg - a.avg);
}

/** Как `Store::readiness`: чек-лист между забегами. `copy` — копия трюма после забега есть (с содержимым). */
function mockReadiness(last: RunSummary | null, cf: CurrentFilament | null, copy: { at: string; items: Record<string, number> } | null): Readiness {
  const fit = last?.fit_hash ? CUR_FITS.find((f) => f.fit_hash === last.fit_hash) ?? null : null;
  const tier = cf?.tier ?? last?.tier ?? null;
  const fil = cf ? filamentLabel(cf.tier, cf.weather) : null;
  const esiFil = STOCK.filaments.find((f) => f.label === fil);
  const r: Readiness = {
    runs_7d: 0, copy_runs_7d: 0,
    cargo_copy_at: copy?.at ?? null, cargo_ok: !!copy, filament: fil,
    filament_qty: fil ? (copy ? copy.items[fil] ?? 0 : esiFil?.qty ?? 0) : null, filament_src: fil ? (copy ? 'copy' : 'esi') : null, filament_at: copy ? null : STOCK.at,
    ship_type_id: last?.ship_type_id ?? null, ship_name: last?.ship_name ?? null, fit_hash: last?.fit_hash ?? null, tier,
    supplies: [], supply_runs: 0, supply_src: null, supply_at: null, warning: null,
  };
  const have: Record<string, number> | null = copy ? copy.items : fit ? Object.fromEntries(fit.cargo_summary.map((x) => [x.name, x.qty])) : null;
  r.supply_src = copy ? 'copy' : fit ? 'esi' : null;
  r.supply_at = copy ? copy.at : fit ? fit.taken_at : null;
  const loaded = new Map<string, number>();
  if (fit) [...fit.high, ...fit.med, ...fit.low].forEach((m) => { if (m.charge) loaded.set(m.charge.name, (loaded.get(m.charge.name) ?? 0) + m.charge.qty); });
  // как в ядре: фит → корабль → любой корабль этого тира → все забеги с копиями
  const withUses = HISTORY.filter((x) => x.consumables);
  const levels: [Readiness['supply_group'], string, (x: RunSummary) => boolean][] = [];
  if (last?.fit_hash) levels.push(['fit', `фит ${last.fit_hash.slice(0, 4).toUpperCase()}`, (x) => x.fit_hash === last.fit_hash && (tier == null || x.tier === tier)]);
  if (last?.ship_type_id) levels.push(['ship', last.ship_name ?? 'корабль', (x) => x.ship_type_id === last.ship_type_id && (tier == null || x.tier === tier)]);
  if (tier != null) levels.push(['any_ship', `любой корабль · T${tier}`, (x) => x.tier === tier]);
  levels.push(['any', 'все забеги', () => true]);
  let pick: [number, RunSummary[]] | null = null;
  for (let i = 0; i < levels.length; i++) {
    const rs = withUses.filter(levels[i][2]);
    if (!pick || rs.length > pick[1].length || rs.length >= 3) pick = [i, rs];
    if (rs.length >= 3) break;
  }
  const week = addS(BASE_NOW, -7 * 86400);
  const mine = HISTORY.filter((x) => x.char_id === (last?.char_id ?? -1) && x.started_at >= week);
  r.runs_7d = mine.length;
  r.copy_runs_7d = mine.filter((x) => x.consumables).length;
  if (!pick || !pick[1].length) return r;
  r.supply_group = levels[pick[0]][0];
  r.supply_group_label = levels[pick[0]][1];
  const stats = byConsumable(pick[1].map((x) => ({ ...x, ship_type_id: last?.ship_type_id ?? null, ship_name: last?.ship_name ?? null, tier })));
  r.supply_runs = pick[1].length;
  r.supplies = stats.map((st): SupplyCheck => {
    const need0 = st.runs >= 5 ? Math.min(st.p90 * 1.1, st.max) : st.max;
    const ld = st.kind === 'booster' ? 0 : fit ? loaded.get(st.name) ?? 0 : null;
    const need = Math.ceil(Math.max(0, need0 - (ld ?? 0)));
    const h = have ? have[st.name] ?? 0 : null;
    const status: SupplyCheck['status'] = st.runs < 3 ? 'few' : h == null ? 'unknown' : h < need ? 'short' : 'ok';
    return { type_id: st.type_id, name: st.name, kind: st.kind, status, runs: st.runs, avg: st.avg, max: st.max, p90: st.p90, need, have: h, loaded: st.kind === 'booster' ? null : ld };
  }).sort((a, b) => Number(b.status === 'short') - Number(a.status === 'short') || b.avg - a.avg);
  r.warning = r.supplies.filter((x) => x.status === 'short').sort((a, b) => (b.need - (b.have ?? 0)) / b.need - (a.need - (a.have ?? 0)) / a.need)[0] ?? null;
  return r;
}

/** Отличия фита b от a: «+X −Y» (как fit::diff в ядре). */
function fitDiff(a: Fit, b: Fit, max = 4): string | null {
  const names = (f: Fit) => {
    const m = new Map<string, number>();
    [...f.high, ...f.med, ...f.low, ...f.rig, ...f.subsystem].forEach((x) => {
      const n = x.mutated ? `${x.mutated.source_name} (мут.)` : x.name;
      m.set(n, (m.get(n) ?? 0) + 1);
    });
    f.drones.forEach((d) => m.set(d.name, m.get(d.name) ?? 0));
    return m;
  };
  const na = names(a), nb = names(b);
  const out: string[] = [];
  [...new Set([...na.keys(), ...nb.keys()])].sort().forEach((n) => {
    const x = na.get(n), y = nb.get(n);
    let d = (y ?? 0) - (x ?? 0);
    let k = Math.abs(d);
    if (k === 0 && (x == null) !== (y == null)) { k = 1; d = y != null ? 1 : -1; }
    if (k) out.push(`${d > 0 ? '+' : '−'}${n}${k > 1 ? ` ×${k}` : ''}`);
  });
  return out.length === 0 ? null : out.length > max ? `${out.length} отличий` : out.join(' ');
}

function byFit(runs: RunSummary[]): FitRow[] {
  const g = new Map<string, RunSummary[]>();
  runs.forEach((r) => { if (r.fit_hash) g.set(r.fit_hash, [...(g.get(r.fit_hash) ?? []), r]); });
  const rows: FitRow[] = [...g.entries()].map(([h, rs]) => {
    const d = rs.filter((r) => r.status === 'completed').map((r) => r.duration_s);
    return {
      ship: rs[0].ship_name ?? 'Неизвестно', ship_type_id: rs[0].ship_type_id, fit_hash: h, runs: rs.length,
      avg_s: mean(d), best_s: d.length ? Math.min(...d) : null, isk_per_hour: profitOf(rs).isk_per_hour, diff: null,
    };
  });
  const shipRuns = new Map<string, number>();
  rows.forEach((r) => shipRuns.set(r.ship, (shipRuns.get(r.ship) ?? 0) + r.runs));
  rows.sort((a, b) => shipRuns.get(b.ship)! - shipRuns.get(a.ship)! || a.ship.localeCompare(b.ship) || b.runs - a.runs);
  let base: Fit | undefined;
  rows.forEach((r, i) => {
    const f = CUR_FITS.find((x) => x.fit_hash === r.fit_hash);
    if (i === 0 || rows[i - 1].ship !== r.ship) { base = f; return; }
    if (base && f) r.diff = fitDiff(base, f);
  });
  return rows;
}

// ── статистика ───────────────────────────────────────────────────────────
const mean = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);
function median(xs: number[]) {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

export function computeStats(runs: RunSummary[]): Stats {
  const comp = runs.filter((r) => r.status === 'completed');
  const durs = comp.map((r) => r.duration_s);
  const roomAvg = [0, 1, 2].map((i) => mean(comp.map((r) => r.rooms[i]?.duration_s).filter((x): x is number => x != null))) as Stats['room_avg_s'];
  const spawnMap = new Map<string, number[]>();
  runs.forEach((r) => r.rooms.forEach((room) => {
    const arr = spawnMap.get(room.spawn) ?? [];
    arr.push(room.duration_s);
    spawnMap.set(room.spawn, arr);
  }));
  const dayMap = new Map<string, RunSummary[]>();
  runs.forEach((r) => {
    const k = r.started_at.slice(0, 10);
    dayMap.set(k, [...(dayMap.get(k) ?? []), r]);
  });
  const wMap = new Map<string, RunSummary[]>();
  runs.forEach((r) => {
    const k = `${r.weather}|${r.weather_level}`;
    wMap.set(k, [...(wMap.get(k) ?? []), r]);
  });
  return {
    total_runs: runs.length,
    avg_s: mean(durs), median_s: median(durs), best_s: durs.length ? Math.min(...durs) : null,
    room_avg_s: roomAvg,
    by_spawn: [...spawnMap.entries()]
      .map(([spawn, d]) => ({ spawn, rooms: d.length, avg_s: mean(d)!, max_s: Math.max(...d) }))
      .sort((a, b) => b.avg_s - a.avg_s),
    by_day: [...dayMap.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([date, rs]) => ({
      date, runs: rs.length, avg_s: mean(rs.filter((r) => r.status === 'completed').map((r) => r.duration_s)),
      isk: date >= HIST_FROM ? profitOf(rs).isk_net : null,
    })),
    by_weather: [...wMap.entries()].map(([k, rs]) => {
      const [w, l] = k.split('|');
      return { weather: w, level: l === 'null' ? null : Number(l), runs: rs.length, avg_s: mean(rs.filter((r) => r.status === 'completed').map((r) => r.duration_s)) };
    }).sort((a, b) => b.runs - a.runs),
    by_ship: [...runs.reduce((m, r) => m.set(r.ship_name ?? 'Неизвестно', [...(m.get(r.ship_name ?? 'Неизвестно') ?? []), r]), new Map<string, RunSummary[]>())]
      .map(([ship, rs]) => {
        const d = rs.filter((r) => r.status === 'completed').map((r) => r.duration_s);
        return { ship, runs: rs.length, avg_s: mean(d), best_s: d.length ? Math.min(...d) : null };
      })
      .sort((a, b) => b.runs - a.runs),
    by_tier: [...runs.reduce((m, r) => { const k = `${r.tier}|${r.weather}`; return m.set(k, [...(m.get(k) ?? []), r]); }, new Map<string, RunSummary[]>())]
      .map(([k, rs]) => {
        const [t, w] = k.split('|');
        const d = rs.filter((r) => r.status === 'completed').map((r) => r.duration_s);
        const p = profitOf(rs);
        return { tier: t === 'null' ? null : Number(t), weather: w === 'null' ? null : w, runs: rs.length, avg_s: mean(d), isk_per_hour: rs.some((r) => r.started_at.slice(0, 10) >= HIST_FROM) ? p.isk_per_hour : null };
      })
      .sort((a, b) => (b.tier ?? -1) - (a.tier ?? -1) || b.runs - a.runs),
    by_fit: byFit(runs),
    by_mob: byMob(runs),
    by_consumable: byConsumable(runs),
  };
}

function byMob(runs: RunSummary[]): MobRow[] {
  const m = new Map<string, { family: string; rooms: number; logged: number; neut: number; scr: number; din: number; dout: number }>();
  runs.forEach((r) => r.rooms.forEach((room) => (room.enemy_stats ?? []).forEach((e) => {
    const a = m.get(e.name) ?? { family: e.family, rooms: 0, logged: 0, neut: 0, scr: 0, din: 0, dout: 0 };
    a.rooms++;
    if ((e.dmg_in ?? 0) + (e.dmg_out ?? 0) + (e.neut_gj ?? 0) + (e.scrams ?? 0) > 0) {
      a.logged++; a.neut += e.neut_gj ?? 0; a.din += e.dmg_in ?? 0; a.dout += e.dmg_out ?? 0; if (e.scrams) a.scr++;
    }
    m.set(e.name, a);
  })));
  return [...m.entries()].map(([name, a]) => {
    const k = Math.max(1, a.logged);
    return {
      name, family: a.family, rooms: a.rooms, rooms_logged: a.logged, neut_avg: a.neut / k, scram_share: a.logged ? a.scr / a.logged : 0,
      dmg_in_avg: a.din / k, dmg_out_avg: a.dout / k, abilities: NPC_REF[name] ?? [], danger: a.din / k + a.neut / k,
    };
  }).sort((a, b) => b.danger - a.danger || b.rooms - a.rooms);
}

function dayDetail(date: string, rs: RunSummary[], net: number): DayDetail {
  const p = mockProfit(undefined, undefined, 'earned', undefined, { from: null, est: OPTS.est }).days.find((x) => x.date === date);
  const items = new Map<string, ItemAcc>();
  EVENTS.filter((e) => e.source === 'exact' && e.day === date).forEach((e) => addItem(items, e.kind, e.type_id, e.name, 'exact', e.qty, e.isk));
  const its = itemsOut(items);
  const loot = its.filter((i) => i.kind === 'loot').reduce((a, i) => a + (i.isk ?? 0), 0);
  const burned = its.filter((i) => i.kind === 'burn').reduce((a, i) => a + (i.isk ?? 0), 0);
  const supplies = its.filter((i) => i.kind === 'supply').reduce((a, i) => a + (i.isk ?? 0), 0);
  const estimate = net - (loot - burned - supplies);
  const est_stock = p?.breakdown.stock ?? 0, est_burned = Math.max(0, (p?.breakdown.burned ?? 0) - burned);
  const att = rs.map((r) => r.loot).filter((l): l is RunLoot => !!l && l.attribution !== 'pending');
  const attributed = att.reduce((a, l) => a + l.isk_net, 0);
  return {
    loot, burned, estimate: Math.abs(estimate) < 1 ? 0 : estimate,
    estimate_sold: Math.abs(estimate) < 1 ? 0 : estimate + est_burned - est_stock, estimate_stock: Math.abs(estimate) < 1 ? 0 : est_stock, estimate_burned: Math.abs(estimate) < 1 ? 0 : est_burned,
    items: its, attributed, attributed_runs: att.length, unattributed: loot - burned - supplies - attributed, supplies, exact_net: net - (Math.abs(estimate) < 1 ? 0 : estimate),
    pending_runs: rs.filter((r) => r.loot?.attribution === 'pending').length,
    clipboard: rs.filter((r) => r.loot?.attribution === 'clipboard').reduce((a, r) => a + r.loot!.isk_net, 0),
    clipboard_runs: rs.filter((r) => r.loot?.attribution === 'clipboard').length,
    share_adjust: shareAdj(rs),
    baseline_at: BASELINE_AT.slice(0, 10) === date ? BASELINE_AT : null, snapshot_at: addS(BASE_NOW, -30 * 60),
  };
}

/** Поправка дня на доли (как `share_adjustments` в ядре). */
const shareAdj = (rs: RunSummary[]) => rs.reduce((a, r) => a + (r.loot?.isk_mine != null ? r.loot.isk_mine - r.loot.isk_net : 0), 0);

function dayStats(runs: RunSummary[], date: string): DayStats {
  const rs = runs.filter((r) => r.started_at.startsWith(date));
  const comp = rs.filter((r) => r.status === 'completed').map((r) => r.duration_s);
  return {
    date, runs: rs.length, completed: comp.length, avg_s: mean(comp), best_s: comp.length ? Math.min(...comp) : null,
    total_s: rs.reduce((a, r) => a + r.duration_s, 0),
    ...((d) => {
      if (!d) return { isk_in: null, isk_out: null, isk_net: null, isk_per_hour: null, detail: null };
      const detail = dayDetail(date, rs, d.isk_net);
      // ISK/ч — только точный учёт: итог дня без оценки / время в абиссе
      const exact = (detail.exact_net ?? d.isk_net) + shareAdj(rs);
      const accS = rs.filter(accounted).reduce((a, r) => a + r.duration_s, 0);
      return { isk_in: d.isk_in, isk_out: d.isk_out, isk_net: d.isk_net + shareAdj(rs), isk_per_hour: accS ? (exact * 3600) / accS : null, detail };
    })(mockProfit(undefined, undefined, 'earned', undefined, { from: null, est: OPTS.est }).days.find((x) => x.date === date && rs.length)),
  };
}

// ── живой забег ──────────────────────────────────────────────────────────
type LiveState = {
  char: typeof MAIN; id: string; started_at: string; elapsed: number; room: number; roomStart: number;
  spawn: string | null; doneRooms: number[]; weather: [string, number]; enemies: Enemy[]; dmgOut: number; dmgIn: number;
  pinned?: { tier: number; weather: string } | null;
};

const ROOM3_AVG = 300;
const ROOM_AVG = [218, 204, 300];

function makeEnemies(spawn: string): Enemy[] {
  return spawn.split('+').flatMap((sp) =>
    (SPAWN_ENEMIES[sp] ?? []).map((e) => ({ name: e.name, family: e.family, hits_out: 0, hits_in: 0, dmg_out: 0, dmg_in: 0, neut_gj: 0, scrams: 0, abilities: NPC_REF[e.name] ?? [] })),
  );
}

function liveFromState(st: LiveState, cf: CurrentFilament | null): LiveRun {
  const left = RUN_LIMIT - st.elapsed;
  const roomEl = st.elapsed - st.roomStart;
  const spawnAvg = st.spawn ? SPAWN_AVG[st.spawn.split('+').pop()!] ?? null : null;
  const curAvg = spawnAvg ?? ROOM_AVG[st.room - 1];
  const curLeft = Math.max(curAvg - roomEl, 30);
  let remaining = curLeft;
  const plan = [roomEl + curLeft];
  for (let r = st.room + 1; r <= 3; r++) {
    const d = (r === 3 ? ROOM3_AVG : ROOM_AVG[r - 1]) + TRANSIT_S;
    plan.push(d);
    remaining += d;
  }
  const predicted = left - remaining;
  const starts = [0, ...st.doneRooms.reduce<number[]>((acc, d) => [...acc, (acc[acc.length - 1] ?? 0) + d], [])].slice(0, st.room);
  starts[st.room - 1] = st.roomStart;
  const verdict: Verdict = predicted < 0 ? 'danger' : predicted < 180 ? 'tight' : 'ok';
  return {
    id: st.id, started_at: st.started_at, elapsed_s: st.elapsed, left_s: left, room: st.room, room_elapsed_s: roomEl,
    spawn: st.spawn, spawn_avg_s: spawnAvg, room_avg_s: curAvg, predicted_left_s: Math.round(predicted), verdict,
    exit_in_s: Math.round(remaining), room_starts_s: starts, room_plan_s: plan, rooms_total: 3,
    weather: st.weather[0], weather_level: st.weather[1], dmg_out: st.dmgOut, dmg_in: st.dmgIn,
    enemies: st.enemies,
    room_threats: [
      ...mockThreats(st.enemies, true),
      ...(new URLSearchParams(location.search).has('maybe') ? [
        { kind: 'scram', source: 'maybe', mobs: [{ name: 'Ephialtes Spearfisher' }] },
        { kind: 'web', source: 'maybe', mobs: [{ name: 'Lucid Upholder' }] },
      ] as RoomThreat[] : []),
    ],
    ...liveTier(st, cf),
    ship_type_id: GILA_A.ship_type_id, ship_name: GILA_A.ship_name, ship_item_id: GILA_A.ship_item_id, fit_hash: GILA_A.fit_hash, fit_stale: false,
  };
}

function liveTier(st: LiveState, cf: CurrentFilament | null): Pick<LiveRun, 'tier' | 'tier_source' | 'filament' | 'filament_choices'> {
  const manual = st.pinned ?? cf;
  const opts: { tier: number; weather: string }[] = [];
  const push = (x: { tier: number; weather: string }) => { if (!opts.some((o) => o.tier === x.tier && o.weather === x.weather)) opts.push(x); };
  if (manual) push(manual);
  [{ tier: 5, weather: 'Electrical' }, { tier: 4, weather: 'Electrical' }, { tier: 4, weather: 'Dark' }, { tier: 3, weather: 'Exotic' }].forEach(push);
  const filament_choices: FilamentChoice[] = opts.slice(0, 4).map((o) => ({
    ...o, label: filamentLabel(o.tier, o.weather), current: !!manual && manual.tier === o.tier && manual.weather === o.weather,
  }));
  if (manual) return { tier: manual.tier, tier_source: 'manual', filament: filamentLabel(manual.tier, manual.weather), filament_choices };
  if (st.enemies.some((e) => e.name.startsWith('Benthic'))) return { tier: 5, tier_source: 'overmind', filament: null, filament_choices };
  return { tier: 5, tier_source: 'recent', filament: 'Chaotic Electrical', filament_choices };
}

// ── ?mock=grpafter — три своих окна только что вышли из одного абисса (как в жалобе владельца 0.6.5) ──
// Лутал в основном один (Third Pilot, 96,9 млн), двое подобрали по ~0,4 млн; делить на 3. Итог дня:
// лут 112,8 млн = 97,7 млн по копиям трюма этого забега (ESI ещё не подтвердил) + 15,1 млн по данным ESI.
// &grppart=1 — у Alt Pilot нет копии трюма после выхода (лут учтён по 2 из 3 окон); &grpown=1 — «у каждого свой»;
// &grplong=1 — длинные имена и миллиарды (проверка ширины).
function grpAfterSnapshot(now: string): Snapshot {
  const qs = new URLSearchParams(location.search);
  const part = !!qs.get('grppart'), own = !!qs.get('grpown'), long = !!qs.get('grplong');
  const end = addS(now, -240);
  const start = addS(end, -847);
  const k = long ? 12.5 : 1; // ?grplong — суммы ×12,5 (до млрд)
  const mk = (c: { id: number; name: string }, dt: number, loot: number, burned: number, sup: number, copy: boolean): RunSummary => {
    const items = loot ? [{ type_id: 48121, name: 'Triglavian Survey Database', qty: Math.round(loot / 100_000), isk: loot }] : [];
    const l: RunLoot | null = copy ? {
      isk_loot: loot, isk_burned: burned, isk_supplies: sup, isk_net: loot - burned - sup, items,
      burned: burned ? [{ name: 'Agitated Exotic', qty: 1, isk: burned }] : [], supplies: [], attribution: 'clipboard', mutated: 0, runs_in_window: 1,
      copy_before: addS(start, -120 + dt), copy_after: addS(end, 30 + dt), fresh: true, unconfirmed: items, unconfirmed_burned: [],
    } : null;
    return {
      id: `grp-after-${c.id}`, char_id: c.id, char_name: long ? `${c.name} of the Very Long Name Corp` : c.name,
      started_at: addS(start, dt), ended_at: addS(end, dt / 2), duration_s: 847 - dt / 2, status: 'completed',
      weather: 'Exotic', weather_level: 1, rooms: [], dmg_out: 0, dmg_in: 0, loot_isk: null, ship_type_id: null, ship_name: null,
      tier: 2, tier_source: 'cargo', filament: 'Agitated Exotic', filament_candidates: [], loot: l, group_id: 'grp-after', group_split: own ? 'own' : 'split',
    };
  };
  const runs = [
    mk(MAIN, 0, 403_000 * k, 0, 302_000, true),
    mk(ALT, 6, 398_000 * k, 0, 309_000, !part),
    mk(THIRD, 11, 96_900_000 * k, 950, 330_000, true),
  ];
  const kn = runs.filter((r) => r.loot);
  const sum = (f: (l: RunLoot) => number) => kn.reduce((a, r) => a + f(r.loot!), 0);
  const net = sum((l) => l.isk_net);
  const g: RunGroup = {
    id: 'grp-after', run_ids: runs.map((r) => r.id), chars: runs.map((r) => r.char_name), started_at: start, duration_s: 847, split: own ? 'own' : 'split',
    isk_net: net, loot_known: kn.length, isk_loot: sum((l) => l.isk_loot), isk_burned: sum((l) => l.isk_burned), isk_supplies: sum((l) => l.isk_supplies ?? 0),
    missing: runs.filter((r) => !r.loot).map((r) => ({ run_id: r.id, char_name: r.char_name, reason: 'no_copy' as const })),
    per_pilot: own ? null : net / runs.length, outsiders: false,
  };
  runs.forEach((r) => {
    r.group = g;
    if (r.loot && !own) { r.loot.isk_mine = net / runs.length; r.loot.share_label = `1/${runs.length} общего лута группы`; }
  });
  // день: лут по копиям (этот забег) + по данным ESI (вне копий трюма)
  const esiLoot = 15_130_000, esiBurn = 30_050;
  const clipLoot = sum((l) => l.isk_loot), clipBurn = sum((l) => l.isk_burned), sup = sum((l) => l.isk_supplies ?? 0);
  const loot = clipLoot + esiLoot, burned = clipBurn + esiBurn, dayNet = loot - burned - sup;
  const items: ProfitItem[] = [
    { type_id: 48121, name: 'Triglavian Survey Database', kind: 'loot', qty: Math.round(clipLoot / 100_000), isk: clipLoot, source: 'clipboard', parts: [{ source: 'clipboard', qty: Math.round(clipLoot / 100_000), isk: clipLoot }] },
    { type_id: 47_740, name: 'Gravid Gyrostabilizer Mutaplasmid', kind: 'loot', qty: 3, isk: esiLoot, source: 'exact', parts: [{ source: 'exact', qty: 3, isk: esiLoot }] },
    { type_id: 47_762, name: 'Agitated Exotic Filament', kind: 'burn', qty: 1, isk: burned, source: 'mixed', parts: [{ source: 'clipboard', qty: 1, isk: clipBurn }, { source: 'exact', qty: 0, isk: esiBurn }] },
  ];
  const detail: DayDetail = {
    loot, burned, estimate: 0, estimate_sold: 0, estimate_stock: 0, estimate_burned: 0, items,
    attributed: net, attributed_runs: kn.length, unattributed: dayNet - net, pending_runs: 0,
    baseline_at: null, snapshot_at: addS(now, -30 * 60), clipboard: clipLoot - clipBurn, clipboard_runs: kn.length, clipboard_loot: clipLoot,
    share_adjust: 0, supplies: sup, exact_net: dayNet,
  };
  const today: DayStats = {
    date: now.slice(0, 10), runs: 1, completed: 1, avg_s: 847, best_s: 847, total_s: 847,
    isk_in: loot, isk_out: burned + sup, isk_net: dayNet, isk_per_hour: (dayNet * 3600) / 847, detail,
  };
  const chars: CharLive[] = runs.map((r, i) => ({
    char_id: r.char_id, name: r.char_name, system: 'Jita', run: null, last_run: r, ready: null,
    cargo: r.loot ? { last_copy_at: i === 0 ? r.loot.copy_after! : null, need: null } : { last_copy_at: null, need: 'after' },
  }));
  return { now, chars, today, logs_dir: 'D:\\Games\\EVE\\logs', logs_ok: true, esi_sync: null, asks: [], share_ask: null };
}

// ── состояние мока ───────────────────────────────────────────────────────
export class MockBackend {
  mode: MockMode;
  tick = 0;
  live: LiveState | null = null;
  live2: LiveState | null = null; // ?mock=group — второе окно в том же абиссе
  answered = new Set<string>();
  settings: Settings = {
    logs_dir: 'D:\\Games\\EVE\\logs', overlay_opacity: 0.92, sharing: structuredClone(MOCK_SHARING),
    esi_client_id: null, esi_contact: null,
    hidden_chars: [],
    current_filament: { tier: 5, weather: 'Electrical', since: '2026-12-04T18:00:00' },
    stats_from: null, include_estimate: false,
    theme: 'dark', language: 'auto', sounds: structuredClone(DEFAULT_SOUNDS), start_minimized: false, first_run: false,
    multibox: structuredClone(DEFAULT_MULTIBOX),
    systems: structuredClone(DEFAULT_SYSTEMS),
  };
  clickThrough = false;
  // мультибокс (демо): три Нергала + окно входа; ?mb=on — миниатюры включены, ?mb=calm — без боя,
  // ?mb=unsupported — не Windows
  mbTick = 0;
  mbResets = 0;
  mbDrags = 0;
  mbActive = MB_WINDOWS[0].id;
  overlayVisible = true;
  share!: MockShare;

  constructor(mode: MockMode) {
    this.mode = mode;
    const saved = localStorage.getItem('mock-settings');
    if (saved) try { this.settings = { ...this.settings, ...JSON.parse(saved) }; } catch { /* ignore */ }
    if (mode === 'nologs') this.settings.logs_dir = null;
    const qs = new URLSearchParams(location.search);
    if (qs.get('first') === '1') this.settings.first_run = true; // ?first=1 — самый первый запуск (блок «первый запуск»)
    if (qs.get('est') === '1') this.settings.include_estimate = true; // ?est=1 — с оценкой по истории
    if (qs.get('lang')) this.settings.language = qs.get('lang')!; // ?lang=en|ru|… — язык интерфейса
    const th = qs.get('theme'); // ?theme=dark|light|system
    if (th === 'dark' || th === 'light' || th === 'system') this.settings.theme = th;
    OPTS = optsOf(this.settings);
    this.share = new MockShare(this);
    if (mode === 'tight') {
      // комната 2, Ephialtes: скрам и нейт в журнале, сетка/дизраптор по справочнику; прогноз впритык
      this.live = {
        char: MAIN, id: uuid(), started_at: addS(BASE_NOW, -655), elapsed: 655, room: 2, roomStart: 285, spawn: 'Ephialtes',
        doneRooms: [278], weather: ['Electrical', 3], enemies: makeEnemies('Ephialtes'), dmgOut: 168_420, dmgIn: 14_215,
      };
      this.seedHits(370);
    } else if (mode === 'start') {
      // только что вошёл: первые секунды, быстрый выбор филамента
      this.live = {
        char: MAIN, id: uuid(), started_at: addS(BASE_NOW, -14), elapsed: 14, room: 1, roomStart: 0, spawn: null,
        doneRooms: [], weather: ['Electrical', 3], enemies: [], dmgOut: 0, dmgIn: 0,
      };
    } else if (mode === 'group' || mode === 'multi') {
      // два своих окна вошли почти одновременно из одной системы: у Alt в журнале виден скрам Spearfisher-а
      this.live = {
        char: MAIN, id: uuid(), started_at: addS(BASE_NOW, -655), elapsed: 655, room: 2, roomStart: 285, spawn: 'Ephialtes',
        doneRooms: [278], weather: ['Electrical', 3], enemies: makeEnemies('Ephialtes'), dmgOut: 168_420, dmgIn: 14_215,
      };
      this.seedHits(370);
      const alt: LiveState = {
        char: ALT, id: uuid(), started_at: addS(BASE_NOW, -630), elapsed: 630, room: 2, roomStart: 262, spawn: 'Ephialtes',
        doneRooms: [255], weather: ['Electrical', 3], enemies: makeEnemies('Ephialtes'), dmgOut: 121_300, dmgIn: 22_870,
      };
      alt.enemies.forEach((e, i) => {
        e.hits_out = 30 + i * 7; e.hits_in = 12 + i * 3; e.dmg_out = e.hits_out * 900;
        e.dmg_in = e.name.includes('Entangler') ? 4_200 : e.name.includes('Confuser') ? 0 : e.hits_in * 120;
        if (e.name.includes('Spearfisher')) e.scrams = 9;
      });
      this.live2 = alt;
    } else if (mode === 'danger') {
      this.live = {
        char: MAIN, id: uuid(), started_at: addS(BASE_NOW, -948), elapsed: 948, room: 3, roomStart: 798, spawn: 'Leshak+Tessella',
        doneRooms: [392, 399], weather: ['Electrical', 3], enemies: makeEnemies('Leshak+Tessella'), dmgOut: 291_870, dmgIn: 38_904,
      };
      this.seedHits(150);
    }
  }

  private seedHits(sec: number) {
    if (!this.live) return;
    this.live.enemies.forEach((e, i) => {
      e.hits_out = Math.round(sec / (4 + i * 1.3));
      e.hits_in = Math.round(sec / (7 + i * 2.1));
      e.dmg_out = e.hits_out * 1100;
      // Entangler (сетка) и Confuser (дизраптор) в журнале не видны — только по справочнику
      const quiet = e.name.includes('Entangler') || e.name.includes('Confuser');
      e.dmg_in = quiet ? 0 : e.hits_in * 140;
      if (e.abilities?.includes('neut')) e.neut_gj = Math.round(sec * 7.5);
      if (e.abilities?.includes('scram')) e.scrams = Math.round(sec / 60);
    });
  }

  /** Между забегами (?mock=idle|after) «сейчас» — через 4 мин после выхода основного персонажа. */
  now() {
    const lr = HISTORY.find((r) => r.char_id === MAIN.id);
    // ?gap=1 — новая сессия: с последнего забега прошло 6 ч («сейчас жгу» со вчера — не подтверждён)
    const gap = new URLSearchParams(location.search).get('gap') ? 6 * 3600 : 0;
    if ((this.mode === 'idle' || this.mode === 'after') && lr?.ended_at) return addS(lr.ended_at, 240 + gap + this.tick);
    return addS(BASE_NOW, this.tick);
  }

  step() {
    this.tick++;
    if (this.live2) { this.live2.elapsed++; this.live2.dmgOut += 300; }
    const st = this.live;
    if (!st) return;
    st.elapsed++;
    const roomEl = st.elapsed - st.roomStart;
    st.dmgOut += Math.round(380 + Math.random() * 260);
    if (Math.random() < 0.5) st.dmgIn += Math.round(40 + Math.random() * 120);
    const e = st.enemies[Math.floor(Math.random() * st.enemies.length)];
    if (e) {
      e.hits_out++;
      e.dmg_out = (e.dmg_out ?? 0) + 1100;
      if (Math.random() < 0.4 && !e.name.includes('Entangler') && !e.name.includes('Confuser')) { e.hits_in++; e.dmg_in = (e.dmg_in ?? 0) + 140; }
    }
    st.enemies.forEach((x) => {
      if (x.abilities?.includes('neut') && st.elapsed % 5 === 0) x.neut_gj = (x.neut_gj ?? 0) + 40;
      if (x.abilities?.includes('scram') && st.elapsed % 60 === 0) x.scrams = (x.scrams ?? 0) + 1;
    });
    // смена комнаты, чтобы мок «жил»
    const roomLen = st.room === 2 ? 470 : st.room === 3 ? 520 : 230;
    if (roomEl > roomLen && st.room < 3) {
      st.doneRooms.push(roomEl);
      st.room++;
      st.roomStart = st.elapsed + TRANSIT_S;
      st.spawn = st.room === 3 ? 'Lucid' : 'Ephialtes';
      st.enemies = makeEnemies(st.spawn);
    }
  }

  nextRoom(charId: number) {
    const st = this.live;
    if (!st || st.char.id !== charId || st.room >= 3) return;
    st.doneRooms.push(st.elapsed - st.roomStart);
    st.room++;
    st.roomStart = st.elapsed;
    st.spawn = null;
    st.enemies = [];
  }

  snapshot(): Snapshot {
    if (this.mode === 'grpafter') return grpAfterSnapshot(this.now());
    const now = this.now();
    const lastOf = (id: number) => HISTORY.find((r) => r.char_id === id) ?? null;
    const chars: CharLive[] = [];
    const rl = lastOf(MAIN.id);
    const after = this.mode === 'after';
    const cf = this.settings.current_filament;
    // ?mock=after — лут ещё не посчитан (ждём копию трюма)
    const rlShown = after && rl ? { ...rl, loot: { isk_loot: 0, isk_burned: 0, isk_net: 0, items: [], burned: [], attribution: 'pending' as const, mutated: 0, runs_in_window: 1 } } : rl;
    const copy = after || this.live ? null : { at: rl?.loot?.copy_after ?? addS(now, -4 * 60), items: { 'Caldari Navy Scourge Light Missile': 1840, 'Nanite Repair Paste': 50, "Agency 'Hardshell' TB5 Dose II": 1, 'Chaotic Electrical': 4 } };
    const mainChar: CharLive = { char_id: MAIN.id, name: MAIN.name, system: this.live ? null : 'Jita', run: this.live ? liveFromState(this.live, cf) : null, last_run: rlShown,
      cargo: this.live ? { last_copy_at: rl?.loot?.copy_after ?? null, need: null } : after ? { last_copy_at: null, need: 'after' } : { last_copy_at: copy!.at, need: null },
      ready: this.live ? null : mockReadiness(rl, cf, copy) };
    const altLast = lastOf(ALT.id);
    const alt: CharLive = { char_id: ALT.id, name: ALT.name, system: this.live2 ? null : 'Sobaseki', run: this.live2 ? liveFromState(this.live2, cf) : null, last_run: altLast, cargo: { last_copy_at: null, need: 'before' },
      ready: this.live2 ? null : { ...mockReadiness(altLast, cf, null), cargo_copy_at: altLast ? addS(altLast.started_at, -600) : null } }; // копия была только до забега
    if (this.live2 && mainChar.run && alt.run && this.mode === 'group') {
      mainChar.run.group_id = alt.run.group_id = mainChar.run.id;
      mainChar.run.entry_system = alt.run.entry_system = 'Jita';
      alt.run.ship_name = 'Ishtar'; alt.run.ship_type_id = 12005; alt.run.fit_hash = null;
    }
    chars.push(mainChar, alt);
    const ok = this.mode !== 'nologs' || !!this.settings.logs_dir; // ?mock=nologs: папку выбрали — логи «нашлись»
    return {
      now, chars: ok ? chars : [], today: dayStats(HISTORY, now.slice(0, 10)),
      logs_dir: this.settings.logs_dir, logs_ok: ok,
      esi_sync: this.esi[0]?.next_sync ? { last_sync: this.esi[0].last_sync, next_sync: addS(this.esi[0].next_sync, -this.tick) } : null,
      asks: this.asks(now),
      share_ask: this.shareAsk(now, rlShown),
    };
  }

  /** «Поделиться забегом?» — как в Rust: обмен включён, режим «спрашивать», забег ≤ 2 мин назад, решения нет. */
  shareAsk(now: string, rl: RunSummary | null): ShareAsk | null {
    const sh = this.settings.sharing;
    if (this.live || !rl || !sh?.enabled || !this.share.ready()) return null;
    if (this.mode !== 'idle' && this.mode !== 'after') return null;
    const ago = 5 + this.tick; // «вышел» за 5 с до открытия окна
    if (ago >= 120 || this.share.st.statuses[rl.id]) return null;
    // «Автоматически»: только что завершённый забег уходит сам, с блоками из настроек (как поток share-sync)
    if (sh.mode === 'always') { this.share.auto([rl.id], sh.blocks); return null; }
    if (sh.mode !== 'ask') return null;
    return { run_ids: [rl.id], chars: [rl.char_name], ended_at: addS(now, -ago), duration_s: rl.duration_s, ship_name: rl.ship_name ?? null, tier: rl.tier ?? null, weather: rl.weather };
  }

  /** ?ask=split|party — вопрос после забега (как `Store::asks`). */
  asks(now: string): Ask[] {
    const k = new URLSearchParams(location.search).get('ask');
    if (k === 'split' && GROUP_RUNS.length && !this.answered.has('split')) {
      const ms = GROUP_RUNS.map((id) => HISTORY.find((r) => r.id === id)!);
      return [{ kind: 'group_split', key: GROUP_RUNS[0], run_ids: GROUP_RUNS, chars: ms.map((m) => m.char_name), others: [], n: ms.length, ended_at: addS(now, -40) }];
    }
    if (k === 'party' && PARTY_RUN && !this.answered.has('party')) {
      return [{ kind: 'party_size', key: PARTY_RUN, run_ids: [PARTY_RUN], chars: [MAIN.name], others: ['Other Pilot'], n: 1, ended_at: addS(now, -40) }];
    }
    return [];
  }

  setGroupSplit(gid: string, mode: 'split' | 'own' | null) {
    this.answered.add('split');
    groupMembers(gid).forEach((r) => { r.group_split = mode; });
    applyGroup(gid);
  }

  setRunShare(runId: string, size: number | null) {
    this.answered.add('party');
    const r = HISTORY.find((x) => x.id === runId);
    if (!r) return;
    const list = r.group_id ? groupMembers(r.group_id) : [r];
    const capped = size == null ? null : Math.min(3, Math.max(1, size)); // как clamp_party в ядре
    list.forEach((m) => { m.party = { ...(m.party ?? { others: [], sources: [] }), size: capped }; applyShare(m); });
    if (r.group_id) applyGroup(r.group_id);
  }

  runs(limit: number, offset: number, charId?: number, tier?: number): RunSummary[] {
    return HISTORY.filter((r) => (charId == null || r.char_id === charId) && (tier == null || r.tier === tier)).slice(offset, offset + limit);
  }

  setCurrentFilament(f: { tier: number; weather: string } | null, charId?: number) {
    this.saveSettings({ ...this.settings, current_filament: f ? { ...f, since: this.now() } : null });
    if (this.live && (charId == null || this.live.char.id === charId)) this.live.pinned = f;
  }

  setRunTier(runId: string, tier: number | null, weather: string | null) {
    const r = HISTORY.find((x) => x.id === runId);
    if (!r) return;
    // как в ядре: тир по сожжённому филаменту (трюм / ESI) вручную не правится — у группы своих окон тоже,
    // если он есть у любого её окна (0.6.5)
    const byFil = (x: RunSummary) => x.tier_source === 'cargo' || x.tier_source === 'esi';
    if (byFil(r) || (r.group_id && groupMembers(r.group_id).some(byFil))) return;
    r.filament_candidates = [];
    if (tier == null) { setTier(r, r.rooms.some((x) => x.spawn.includes('Tessella')) ? 5 : null, 'overmind'); return; }
    if (weather) r.weather = weather;
    setTier(r, tier, 'manual');
  }

  stats(charId?: number, days?: number, tier?: number): Stats {
    let rs = HISTORY.filter((r) => (charId == null || r.char_id === charId) && (tier == null || r.tier === tier));
    const from = this.settings.stats_from;
    if (from) rs = rs.filter((r) => r.started_at.slice(0, 10) >= from);
    if (days) {
      const from = new Date(new Date(BASE_NOW).getTime() - days * 86400_000).toISOString().slice(0, 10);
      rs = rs.filter((r) => r.started_at.slice(0, 10) > from);
    }
    return computeStats(rs);
  }

  // ── ESI ──
  esi: EsiCharacter[] = [
    { char_id: MAIN.id, name: MAIN.name, scopes: ['esi-assets.read_assets.v1', 'esi-wallet.read_character_wallet.v1', 'esi-killmails.read_killmails.v1', 'esi-location.read_ship_type.v1', 'esi-fleets.read_fleet.v1'],
      last_sync: addS(BASE_NOW, -23 * 60), next_sync: addS(BASE_NOW, 37 * 60), error: null, history: HISTORY_INFO, last_requests: 6 },
    { char_id: ALT.id, name: ALT.name, scopes: ['esi-assets.read_assets.v1', 'esi-wallet.read_character_wallet.v1'],
      last_sync: addS(BASE_NOW, -26 * 3600), next_sync: null, error: 'Доступ отозван — войдите заново',
      history: ALT_INFO, last_requests: null },
  ];

  profit(days?: number, charId?: number, mode: ProfitMode = 'earned', tier?: number): ProfitReport {
    return mockProfit(days, charId, mode, tier, optsOf(this.settings));
  }

  /** ?builtin=0 — сборка без встроенного Client ID. */
  esiAppInfo(): EsiAppInfo {
    return { builtin_client_id: new URLSearchParams(location.search).get('builtin') !== '0', default_contact: 'Main Pilot' };
  }

  /** ?esi=none — никого не подключено; ?esi=expired — у всех «вход устарел». */
  private esiFull = this.esi.map((c) => ({ ...c }));
  private esiInit = (() => {
    const q = new URLSearchParams(location.search).get('esi');
    if (q === 'none') this.esi = [];
    if (q === 'expired') this.esi = this.esi.map((c) => ({ ...c, next_sync: null, error: 'вход устарел — нажмите «Войти через EVE» заново' }));
    if (q === 'two') this.esi = this.esi.map((c) => ({ ...c, scopes: [...this.esi[0].scopes], error: null, next_sync: addS(BASE_NOW, 37 * 60) }));
    return q;
  })();

  esiChars(): EsiCharacter[] { return this.esi.map((c) => ({ ...c })); }

  /** ?login=fail — вход завершается ошибкой. */
  async esiLogin(): Promise<EsiCharacter> {
    await new Promise((r) => setTimeout(r, 900));
    if (new URLSearchParams(location.search).get('login') === 'fail') throw 'вход не подтверждён за 5 минут — попробуйте ещё раз'; // Tauri отдаёт ошибку команды строкой
    // без подключённых — подключается основной персонаж, иначе — «перевход» Alt
    const fresh = this.esiInit === 'none' || this.esiInit === 'expired';
    const src = fresh ? this.esiFull[0] : this.esi[1];
    const c = fresh ? { ...src } : { ...src, error: null, last_sync: null, next_sync: null, history: null, last_requests: null };
    this.esi = this.esi.some((x) => x.char_id === c.char_id) ? this.esi.map((x) => (x.char_id === c.char_id ? c : x)) : [c, ...this.esi];
    return c;
  }

  esiLogout(charId: number) { this.esi = this.esi.filter((c) => c.char_id !== charId); }

  async esiSyncNow(): Promise<EsiCharacter[]> {
    await new Promise((r) => setTimeout(r, 600));
    return this.esiChars();
  }

  /** ?toast=run|baseline — показать уведомление о копии трюма в оверлее. */
  cargoToast(): CargoOutcome | null {
    const k = new URLSearchParams(location.search).get('toast');
    if (!k) return null;
    const run = k === 'run';
    return {
      kind: run ? 'run' : k === 'no_before' || k === 'in_run' ? k : 'baseline', char_id: MAIN.id, char_name: MAIN.name, at: this.now(), run_id: run ? HISTORY[0].id : null,
      isk_loot: run ? 31_240_000 : 0, isk_burned: run ? 24_800_000 : 0, isk_net: run ? 6_440_000 : 0, items: run ? 4 : 0, paired: run,
    };
  }

  fit(hash: string): Fit | null { return CUR_FITS.find((f) => f.fit_hash === hash) ?? null; }
  currentFit(charId: number): Fit | null { return charId === MAIN.id ? GILA_A : null; }

  // ── свои звуки (в демо — сгенерированный WAV в localStorage, общий для окон-страниц) ──
  /** Как `pick_sound_file`: «выбран» файл beep.wav. window.__abyssMockPick = 'cancel' | 'too_big' | 'bad_type' — другие исходы. */
  pickSound(): { id: string; name: string } | null {
    const how = (window as unknown as { __abyssMockPick?: string }).__abyssMockPick;
    if (how === 'cancel') return null;
    if (how === 'too_big' || how === 'bad_type') throw how;
    const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('') + '.wav';
    localStorage.setItem(`mock-sound:${id}`, mockWavBase64());
    return { id, name: 'beep.wav' };
  }
  readSound(id: string): ArrayBuffer {
    const b64 = localStorage.getItem(`mock-sound:${id}`);
    if (!b64) throw 'not_found';
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out.buffer;
  }
  deleteSound(id: string) { localStorage.removeItem(`mock-sound:${id}`); }

  // ── «Поддержать ISK» (?donate=none — имени нет, кнопка скрыта; ?donate=fail — игра не запущена) ──
  donateLinks: string[] = [];
  donateInfo() {
    const q = new URLSearchParams(location.search).get('donate');
    if (q === 'none') return { character_name: null, boosty_url: null, github_sponsors_url: null };
    return { character_name: 'Abyss Helper Fund', boosty_url: 'https://boosty.to/example', github_sponsors_url: null };
  }
  /** Первый раз — «вход» с правом открывать окна (как инкрементальный вход EVE SSO), дальше — сразу. */
  async donateOpen(charId: number): Promise<boolean> {
    await new Promise((r) => setTimeout(r, 300));
    const key = `mock-ui-scope:${charId}`;
    const first = !localStorage.getItem(key);
    localStorage.setItem(key, '1');
    if (new URLSearchParams(location.search).get('donate') === 'fail') throw 'not_in_game: HTTP 520';
    (window as unknown as { __abyssDonateOpened?: number }).__abyssDonateOpened = charId;
    return first;
  }

  // ── «Маршрут в игре» ──
  /** Кому ставить маршрут: запомненный выбор, иначе «активное окно EVE» — в демо первый персонаж. */
  routeInfo(): RouteInfo {
    const chars = this.esi.filter((c) => !c.error).map((c) => ({ char_id: c.char_id, name: c.name, granted: !!localStorage.getItem(`mock-route-scope:${c.char_id}`) }));
    const saved = this.settings.systems?.route_char ?? null;
    return { chars, default_id: chars.find((c) => c.char_id === saved)?.char_id ?? chars[0]?.char_id ?? null };
  }
  /** Один «запрос ESI» на вызов (счётчик `__abyssRouteCalls`); первый раз у персонажа — «вход» с правом. */
  async route(systemId: number, charId: number): Promise<RouteDone> {
    await new Promise((r) => setTimeout(r, 250));
    const q = new URLSearchParams(location.search).get('route');
    const ch = this.esi.find((c) => c.char_id === charId && !c.error);
    const sys = SYS.get(systemId);
    if (!sys) throw 'bad_system';
    if (!ch) throw 'esi: not connected';
    if (q === 'noscope') throw 'need_scope';
    const key = `mock-route-scope:${charId}`;
    const logged = !localStorage.getItem(key);
    localStorage.setItem(key, '1');
    const w = window as unknown as { __abyssRouteCalls?: { systemId: number; charId: number }[] };
    (w.__abyssRouteCalls ??= []).push({ systemId, charId });
    if (q === 'fail') throw 'not_in_game: HTTP 504';
    if (q === 'net') throw 'network: connection refused';
    this.saveSettings({ ...this.settings, systems: { ...(this.settings.systems ?? structuredClone(DEFAULT_SYSTEMS)), route_char: charId } });
    return { logged, char_id: charId, char_name: ch.name, system: sys.name };
  }

  mbState(): MbState {
    const q = new URLSearchParams(location.search).get('mb');
    const m = normalizeMb(this.settings.multibox);
    if (q === 'unsupported') return { supported: false, enabled: m.enabled, windows: [], foreground: 'other', opacity: m.opacity, labels: m.labels, locked: m.locked, hotkey_errors: [] };
    const on = m.enabled || q === 'on';
    const fight = q !== 'calm';
    // экран входа — только с опцией «Показывать окна экрана входа» (0.5.1; `?mblogin=1` — для миниатюры в e2e)
    const login = m.show_login || new URLSearchParams(location.search).get('mblogin') === '1';
    const shows = (n: string | null) => (n ? (m.chars.find((c) => c.name.toLowerCase() === n.toLowerCase())?.show ?? true) : login);
    const cycle = cycleList(m.order, MB_WINDOWS.flatMap((w) => (w.name ? [w.name] : [])));
    const windows: EveWindow[] = MB_WINDOWS.map((w) => {
      const combat = fight ? mbCombat(w.name, this.mbTick) : null;
      const order = w.name ? cycle.indexOf(w.name) + 1 : null;
      return { ...w, active: w.id === this.mbActive, thumb: on && shows(w.name) ? `mbthumb-${w.id.toString(16)}` : null, combat, order };
    }).sort((a, b) => (a.order ?? 99) - (b.order ?? 99));
    // занятое сочетание (демо): F12
    const taken = [...m.chars.map((c) => c.hotkey), m.hotkey_next, m.hotkey_prev, m.hotkey_hit].filter((h): h is string => h === 'F12');
    return {
      supported: true, enabled: m.enabled, windows, foreground: 'eve', opacity: m.opacity, labels: m.labels, locked: m.locked,
      hotkey_errors: taken.map((h) => ({ hotkey: h, action: 'next', error: 'taken: HotKey already registered' })),
    };
  }

  mbActivate(id: number) {
    if (!MB_WINDOWS.some((w) => w.id === id)) throw 'not_eve';
    this.mbActive = id;
    const w = window as unknown as { __mbSwitches?: number[] };
    (w.__mbSwitches ??= []).push(id);
  }

  mbThumbClick(label: string) {
    const win = MB_WINDOWS.find((w) => `mbthumb-${w.id.toString(16)}` === label);
    if (win && win.id !== this.mbActive) this.mbActivate(win.id);
  }

  systemsSearch(query: string): SystemHit[] {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    return [...SYS.values()]
      .map((x) => ({ x, r: x.name.toLowerCase() === q ? 0 : x.name.toLowerCase().startsWith(q) ? 1 : x.name.toLowerCase().includes(q) ? 2 : 9 }))
      .filter((o) => o.r < 9)
      .sort((a, b) => a.r - b.r || a.x.name.length - b.x.name.length || a.x.name.localeCompare(b.x.name))
      .slice(0, 12)
      .map(({ x }) => ({ id: x.id, name: x.name, sec: displaySec(x.sec), region: x.region }));
  }

  systemsView(q: SystemsQuery): SystemsView {
    const mode = sysMode();
    const hrs = mode === 'none' ? 0 : mode === 'fresh' ? 3 : 24;
    const coverage = { jumps_24h: hrs, jumps_7d: mode === 'full' ? 61 : hrs, kills_24h: hrs, kills_7d: mode === 'full' ? 61 : hrs,
      jumps_30d: mode === 'full' ? 61 : hrs, first_at: mode === 'none' ? null : '2026-12-02T09:05:00', fresh_jumps: hrs > 0, fresh_kills: hrs > 0 };
    const poll = (['jumps', 'kills'] as const).map((kind) => ({ kind, last_modified: hrs ? '2026-12-04T19:05:00' : null, expires: '2026-12-04T20:05:00',
      next_at: '2026-12-04T20:05:30', last_at: hrs ? '2026-12-04T19:06:00' : '2026-12-04T19:40:00', error: null }));
    const base = q.base != null ? SYS.get(q.base) : undefined;
    const rows: SystemRow[] = [];
    if (base) {
      const dist = new Map<number, number>([[base.id, 0]]);
      const queue = [base.id];
      const radius = Math.min(15, Math.max(1, q.radius));
      while (queue.length) {
        const c = queue.shift()!;
        const d = dist.get(c)!;
        if (d >= radius) continue;
        for (const n of SYS.get(c)?.nb ?? []) {
          const ns = SYS.get(n);
          if (!ns || dist.has(n) || (q.highsec_route && !isHighsec(ns.sec))) continue;
          dist.set(n, d + 1);
          queue.push(n);
        }
      }
      for (const [id, d] of dist) {
        const x = SYS.get(id)!;
        const ds = displaySec(x.sec);
        if (q.only_highsec && !isHighsec(x.sec)) continue;
        if (q.min_sec != null && ds < q.min_sec - 1e-9) continue;
        if (q.only_station && !x.station) continue;
        const st = mockSysStats(x.id, x.name);
        rows.push({ id: x.id, name: x.name, sec: ds, sec_raw: x.sec, region: x.region, constellation: '', jumps_from_base: d, station: x.station,
          ...st, calm: calmScore(st), my_runs: MOCK_MY_RUNS[x.name] ?? 0 });
      }
      rows.sort((a, b) => a.jumps_from_base - b.jumps_from_base || a.name.localeCompare(b.name));
    }
    return { base: base ? { id: base.id, name: base.name, sec: displaySec(base.sec), region: base.region } : null, rows, coverage, poll,
      map_source: 'CCP EVE Static Data Export (Uprising V21.03) via npm eve-online-sde@126.6.18', map_generated: '2026-12-13' };
  }

  systemHours(id: number): SystemHours | null {
    const x = SYS.get(id);
    if (!x) return null;
    const mode = sysMode();
    const st = mockSysStats(x.id, x.name);
    const avg = st.jumps_avg_24h ?? 0;
    // тише всего ночью по Европе (UTC 2–6), пик вечером (UTC 18–21)
    const hours = Array.from({ length: 24 }, (_, h) => {
      const have = mode === 'full' || (mode === 'fresh' && h >= 16 && h <= 18);
      const wave = 0.35 + 0.65 * (0.5 - 0.5 * Math.cos(((h - 4) / 24) * 2 * Math.PI));
      return { hour: h, jumps: have ? Math.round(avg * wave * 1.4 * 10) / 10 : null,
        kills: have ? ((st.ships_24h ?? 0) > 0 && h >= 17 && h <= 21 ? Math.round((st.ships_24h ?? 0) / 5 * 10) / 10 : 0) : null,
        npc: have ? Math.round(((st.npc_24h ?? 0) / 24) * 10) / 10 : null, samples: have ? (mode === 'full' ? 3 : 1) : 0, kill_samples: have ? (mode === 'full' ? 3 : 1) : 0 };
    });
    return { id, name: x.name, hours, total: mode === 'none' ? 0 : mode === 'fresh' ? 3 : 61 };
  }

  saveSettings(s: Settings) {
    this.settings = s;
    OPTS = optsOf(s);
    localStorage.setItem('mock-settings', JSON.stringify(s));
  }
}

// ── «Системы» (демо): кусок настоящей карты вокруг Dodixie (src/mockMap.ts), активность — выдуманная ──
// ?sys=fresh — накоплено только 3 ч истории; ?sys=none — истории ещё нет (сбор только начался).
const SYS = new Map(MOCK_MAP.map(([id, name, sec, region, st, nb]) => [id, { id, name, sec, region, station: st === 1, nb }]));
/** Свои забеги из систем (система входа по логам). */
const MOCK_MY_RUNS: Record<string, number> = { Botane: 12, Ourapheh: 3 };
/** Особые системы демо: торговый хаб, «ганкерская» и совсем тихая. */
const MOCK_SYS_FIXED: Record<string, Partial<SysStats>> = {
  Dodixie: { jumps_1h: 1180, jumps_avg_24h: 1040, jumps_avg_7d: 990, ships_1h: 1, ships_24h: 9, ships_7d: 51, pods_1h: 0, pods_24h: 4, npc_1h: 0, npc_24h: 12 },
  Botane: { jumps_1h: 6, jumps_avg_24h: 9.5, jumps_avg_7d: 11.2, ships_1h: 0, ships_24h: 0, ships_7d: 0, pods_1h: 0, pods_24h: 0, npc_1h: 14, npc_24h: 160 },
  Ourapheh: { jumps_1h: 41, jumps_avg_24h: 36, jumps_avg_7d: 33.4, ships_1h: 1, ships_24h: 4, ships_7d: 17, pods_1h: 1, pods_24h: 3, npc_1h: 2, npc_24h: 40 },
};

function sysMode(): 'full' | 'fresh' | 'none' {
  const q = new URLSearchParams(location.search).get('sys');
  return q === 'fresh' || q === 'none' ? q : 'full';
}

function mockSysStats(id: number, name: string): SysStats {
  if (sysMode() === 'none') {
    return { jumps_1h: null, jumps_avg_24h: null, jumps_avg_7d: null, ships_1h: null, ships_24h: null, ships_7d: null, pods_1h: null, pods_24h: null, npc_1h: null, npc_24h: null };
  }
  const h = Math.imul(id, 2654435761) >>> 0;
  const avg = 4 + (h % 70);
  const ships = h % 5 === 0 ? 1 + (h >>> 5) % 3 : 0;
  const s: SysStats = {
    jumps_1h: Math.round(avg * (0.6 + ((h >>> 8) % 9) / 10)), jumps_avg_24h: avg, jumps_avg_7d: Math.round(avg * 10.4) / 10,
    ships_1h: 0, ships_24h: ships, ships_7d: ships * 4 + (h >>> 3) % 3, pods_1h: 0, pods_24h: ships > 1 ? 1 : 0,
    npc_1h: (h >>> 4) % 12, npc_24h: (h >>> 4) % 12 * 9,
  };
  Object.assign(s, MOCK_SYS_FIXED[name] ?? {});
  if (sysMode() === 'fresh') { s.jumps_avg_7d = s.jumps_avg_24h; s.ships_7d = s.ships_24h; }
  return s;
}

// ── мультибокс (демо) ─────────────────────────────────────────────────────
const MB_WINDOWS: Omit<EveWindow, 'active' | 'thumb' | 'combat'>[] = [
  { id: 0x1a2b01, title: 'EVE - Main Pilot', name: 'Main Pilot', char_id: MAIN.id, minimized: false },
  { id: 0x1a2b02, title: 'EVE - Alt Pilot', name: 'Alt Pilot', char_id: ALT.id, minimized: false },
  { id: 0x1a2b03, title: 'EVE - Third Pilot', name: 'Third Pilot', char_id: null, minimized: true },
  { id: 0x1a2b04, title: 'EVE', name: null, char_id: null, minimized: false },
];

/** Бой для подписей: Main бьёт Lancer (разгон идёт), Alt — Entangler («другая цель»), его бьют и скрамят. */
function mbCombat(name: string | null, tick: number): CharCombat | null {
  if (name === 'Main Pilot') return { in_dps: 0, hit: false, scram: false, neut: false, target: 'Ephialtes Lancer', target_s: 23 + tick, out_dps: 812.4, other_target: false };
  if (name === 'Alt Pilot') return { in_dps: 140, hit: true, scram: true, neut: false, target: 'Ephialtes Entangler', target_s: 6 + tick, out_dps: 640, other_target: true };
  return null;
}

// ── обмен результатами: мок сервера общей базы ───────────────────────────
const MOCK_SHARING: SharingSettings = { enabled: false, server_url: '', mode: 'ask', blocks: { combat: true, fit: true, loot: true }, display_name: null };
const MOCK_SERVER = 'https://abyss-helper.example';
const TAKEN = ['taken name', 'riven exiles'];

type MockShareState = {
  connected: boolean; pseudonym: string; display_name: string | null; char_id: number | null; char_name: string | null;
  connected_at: string | null; reconnect: boolean; statuses: Record<string, ShareStatus>; server_runs: string[];
  sent_blocks?: Record<string, ShareBlocks>; // блоки ручной отправки по забегам
};

/** Сервер и очередь в демо: состояние в localStorage (общее для окна-оверлея и главного окна). */
export class MockShare {
  st: MockShareState;
  siteOpened = false;
  private group_uuids = new Map<string, string>();
  private subs = new Set<() => void>();
  constructor(private b: MockBackend) {
    const saved = localStorage.getItem('mock-share');
    this.st = saved ? JSON.parse(saved) : { connected: false, pseudonym: 'Pilot-7F3A', display_name: null, char_id: null, char_name: null, connected_at: null, reconnect: false, statuses: {}, server_runs: [] };
    if (!b.settings.sharing) b.settings.sharing = structuredClone(MOCK_SHARING);
    const q = new URLSearchParams(location.search).get('share');
    if (q === 'on' && !saved) {
      // обмен уже включён: несколько забегов отправлено, один в очереди, один с ошибкой, один — «нет»
      const ids = HISTORY.map((r) => r.id);
      this.st = { ...this.st, connected: true, char_id: MAIN.id, char_name: MAIN.name, connected_at: addS(BASE_NOW, -3 * 86400) };
      ids.slice(1, 6).forEach((id) => { this.st.statuses[id] = { status: 'sent', error: null, sent: true }; });
      if (ids[6]) this.st.statuses[ids[6]] = { status: 'queued', error: 'network: connection refused', sent: false };
      if (ids[7]) this.st.statuses[ids[7]] = { status: 'error', error: 'server: HTTP 422 invalid payload (rooms[0].duration_s: must be 0..1500)', sent: false };
      if (ids[8]) this.st.statuses[ids[8]] = { status: 'declined', error: null, sent: false };
      // ?sharequota=1 — сервер отказал по квоте забегов (429 quota_hour): ошибка без повторов
      if (ids[7] && new URLSearchParams(location.search).get('sharequota')) this.st.statuses[ids[7]] = { status: 'error', error: 'quota_hour', sent: false };
      this.st.server_runs = ids.slice(1, 6);
      const m = new URLSearchParams(location.search).get('sharemode');
      this.setSharing({ enabled: true, ...(m === 'off' || m === 'always' || m === 'ask' ? { mode: m } : {}) });
      this.save();
    }
    window.addEventListener('storage', (e) => {
      if (e.key !== 'mock-share' || !e.newValue) return;
      this.st = JSON.parse(e.newValue);
      this.subs.forEach((f) => f());
    });
  }
  private save() { localStorage.setItem('mock-share', JSON.stringify(this.st)); this.subs.forEach((f) => f()); }
  private sharing() { return this.b.settings.sharing ?? structuredClone(MOCK_SHARING); }
  private setSharing(p: Partial<SharingSettings>) { this.b.saveSettings({ ...this.b.settings, sharing: { ...this.sharing(), ...p } }); }
  private url(): string | null {
    const o = this.sharing().server_url.trim();
    if (o) return /^https:\/\/[^\s/?#]+/.test(o) || /^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?/.test(o) ? o.replace(/\/+$/, '') : null;
    return new URLSearchParams(location.search).get('server') === 'none' ? null : MOCK_SERVER;
  }
  ready() { return this.st.connected && !this.st.reconnect && !!this.url(); }
  subscribe(cb: () => void) { this.subs.add(cb); return () => { this.subs.delete(cb); }; }
  info(): ShareInfo {
    const v = Object.values(this.st.statuses);
    const o = this.sharing().server_url.trim();
    const url = this.url();
    const c = this.st.connected && !!url;
    return {
      builtin_server: new URLSearchParams(location.search).get('server') === 'none' ? '' : MOCK_SERVER,
      server_url: url, server_error: o && !url ? 'bad_server_url' : null,
      connected: c, pseudonym: c ? this.st.pseudonym : null, display_name: c ? this.st.display_name : null,
      public_name: c ? this.st.display_name ?? this.st.pseudonym : null, char_id: c ? this.st.char_id : null, char_name: c ? this.st.char_name : null,
      connected_at: c ? this.st.connected_at : null, reconnect: this.st.reconnect, forbidden: false,
      counts: { queued: v.filter((x) => x.status === 'queued').length, sent: v.filter((x) => x.status === 'sent').length, error: v.filter((x) => x.status === 'error').length },
      last_error: null, last_sent_at: null,
    };
  }
  async connect(charId: number, mode?: ShareMode): Promise<ShareInfo> {
    await new Promise((r) => setTimeout(r, 400));
    if (!this.url()) throw 'no_server';
    if (new URLSearchParams(location.search).get('share') === 'fail') throw 'unauthorized: token expired';
    const ch = this.b.esiChars().find((c) => c.char_id === charId);
    if (!ch) throw 'esi: not connected';
    this.st = { ...this.st, connected: true, reconnect: false, char_id: charId, char_name: ch.name, connected_at: this.b.now() };
    this.setSharing({ enabled: true, display_name: this.st.display_name, ...(mode ? { mode } : {}) });
    this.save();
    return this.info();
  }
  async disconnect() {
    this.st = { ...this.st, connected: false };
    this.setSharing({ enabled: false });
    this.save();
  }
  async setName(name: string | null): Promise<ShareInfo> {
    if (!this.ready()) throw 'not_connected';
    const n = name?.trim() || null;
    if (n && (n.length < 3 || n.length > 24)) throw 'name_invalid: display_name: 3..24 characters';
    if (n && TAKEN.includes(n.toLowerCase())) throw 'name_taken';
    this.st.display_name = n;
    this.setSharing({ display_name: n });
    this.save();
    return this.info();
  }
  async me(): Promise<Record<string, unknown>> {
    if (!this.ready()) throw 'not_connected';
    const runs = HISTORY.filter((r) => this.st.server_runs.includes(r.id));
    return {
      pseudonym: this.st.pseudonym, display_name: this.st.display_name, public_name: this.st.display_name ?? this.st.pseudonym,
      character: { id: this.st.char_id, name: this.st.char_name, corporation_id: null, alliance_id: null, note: 'stored only for de-duplication and bans, never shown publicly' },
      created_at: '2026-12-08T19:12:44+00:00', last_login_at: '2026-12-11T09:03:10+00:00',
      api_keys: [{ id: 3, created_at: '2026-12-11T09:03:10+00:00', last_used_at: '2026-12-11T09:20:00+00:00', current: true }],
      fits: 2, runs_count: runs.length,
      runs: runs.map((r) => ({ run_uuid: r.id, started_hour: r.started_at.slice(0, 13) + ':00:00Z', duration_s: r.duration_s, status: r.status, tier: r.tier, weather: r.weather, ship_name: r.ship_name, fit_hash: r.fit_hash, combat: true, loot: !!r.loot, suspicious: false, suspicious_reason: null })),
      not_stored: ['EVE SSO tokens', 'solar systems, stations, regions', 'exact run time (rounded to the hour)', "other players' names", 'IP addresses'],
    };
  }
  async deleteMe() {
    if (!this.ready()) throw 'not_connected';
    this.st = { ...this.st, connected: false, display_name: null, statuses: {}, server_runs: [] };
    this.setSharing({ enabled: false, display_name: null });
    this.save();
  }
  async answer(ids: string[], a: ShareAnswer) {
    if (a === 'no') {
      ids.forEach((id) => { this.st.statuses[id] ??= { status: 'declined', error: null, sent: false }; });
      this.save();
      return;
    }
    if (!this.ready()) throw 'not_connected';
    if (a === 'always') this.setSharing({ mode: 'always' });
    this.queue(ids);
  }
  /** Пакет забега как `share::build_packet` в ядре (упрощённо): без систем, имён и точного времени. */
  preview(runId: string, blocks: ShareBlocks): SharePreview {
    const r = HISTORY.find((x) => x.id === runId);
    if (!r || r.status === 'active' || !r.ended_at) throw 'not_shareable';
    const fit = blocks.fit && r.fit_hash ? this.b.fit(r.fit_hash) : null;
    const l = blocks.loot && r.loot && r.loot.attribution !== 'pending' ? r.loot : null;
    const own = r.group?.run_ids.length ?? 1;
    const packet: Record<string, unknown> = {
      run_uuid: r.id, started_hour: r.started_at.slice(0, 13) + ':00:00Z', duration_s: Math.min(1500, r.duration_s), status: r.status,
      tier: r.tier ?? null, weather: r.weather, weather_level: r.weather_level ?? null,
      tier_source: r.tier == null ? null : r.tier_source === 'overmind' ? 'log' : r.tier_source,
      filament_type_id: r.tier != null && r.filament && r.weather ? mockFilamentTypeId(r.tier, r.weather) : null,
      ship_type_id: r.ship_type_id ?? null, ship_name: r.ship_name ?? null,
      rooms: r.rooms.map((room) => ({
        idx: room.idx, spawn: room.spawn, duration_s: room.duration_s,
        ...(blocks.combat ? {
          dmg_out: room.dmg_out, dmg_in: room.dmg_in,
          threats: (room.threats ?? []).filter((t) => t.source === 'log').map((t) => ({ kind: t.kind, source: t.source, mobs: t.mobs.map((m) => ({ name: m.name, count: m.count, amount: m.amount })) })),
          enemies: (room.enemy_stats ?? []).map((e) => ({ name: e.name, family: e.family, dmg_in: e.dmg_in, dmg_out: e.dmg_out, neut_gj: e.neut_gj, scrams: e.scrams })),
        } : {}),
      })),
      fit: fit ? {
        fit_hash: fit.fit_hash.toLowerCase(), ship_type_id: fit.ship_type_id, ship_name: fit.ship_name,
        high: fit.high, med: fit.med, low: fit.low, rig: fit.rig, subsystem: fit.subsystem, drones: fit.drones, cargo_summary: fit.cargo_summary, eft: fit.eft,
      } : null,
      loot: l ? {
        items: l.items.map((i) => ({ type_id: i.type_id, name: i.name, qty: i.qty, isk: i.isk == null ? null : Math.round(i.isk), mutated: !!i.mutated })),
        isk_loot: Math.round(l.isk_loot), isk_burned: Math.round(l.isk_burned), isk_supplies: Math.round(l.isk_supplies ?? 0), source: l.attribution,
      } : null,
      group_size: Math.max(own, Math.min(3, r.party?.size ?? own)),
      share: l?.share ?? null,
      client_version: '0.6.1',
    };
    // групповой забег (2–3 корабля): общий случайный идентификатор и число своих окон — как в Rust (`build_packet`)
    const size = packet.group_size as number;
    if (size >= 2 && size <= 3) {
      const gkey = r.group_id ?? r.id;
      if (!this.group_uuids.has(gkey)) this.group_uuids.set(gkey, crypto.randomUUID());
      packet.group_uuid = this.group_uuids.get(gkey);
      packet.group_known = own;
    }
    return { packet };
  }
  /** Ручная отправка с блоками для этих забегов: выбор запоминается (`sent_blocks`) — как `share_queue.blocks`. */
  async send(ids: string[], blocks: ShareBlocks) {
    if (!this.url()) throw 'no_server';
    if (!this.ready()) throw 'not_connected';
    ids.forEach((id) => this.preview(id, blocks));
    this.st.sent_blocks = { ...(this.st.sent_blocks ?? {}), ...Object.fromEntries(ids.map((id) => [id, { ...blocks }])) };
    this.queue(ids);
  }
  /** Режим «Автоматически»: забег ставится в очередь сам, с блоками из настроек. */
  auto(ids: string[], blocks: ShareBlocks) {
    this.st.sent_blocks = { ...(this.st.sent_blocks ?? {}), ...Object.fromEntries(ids.map((id) => [id, { ...blocks }])) };
    this.queue(ids);
  }
  private queue(ids: string[]) {
    ids.forEach((id) => { this.st.statuses[id] = { status: 'queued', error: null, sent: false }; });
    this.save();
    // «фоновый поток»: через секунду — отправлено
    setTimeout(() => {
      ids.forEach((id) => {
        this.st.statuses[id] = { status: 'sent', error: null, sent: true };
        if (!this.st.server_runs.includes(id)) this.st.server_runs.push(id);
      });
      this.save();
    }, 1000);
  }
  async statuses(): Promise<Record<string, ShareStatus>> { return structuredClone(this.st.statuses); }
}

/** Маленький WAV для демо «своего звука»: 0,3 с, 660 Гц, 8 кГц, 16 бит, моно. */
export function mockWavBase64(): string {
  const rate = 8000, n = 2400;
  const buf = new ArrayBuffer(44 + n * 2);
  const v = new DataView(buf);
  const str = (o: number, s: string) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
  str(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); str(8, 'WAVE'); str(12, 'fmt ');
  v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
  v.setUint32(24, rate, true); v.setUint32(28, rate * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
  str(36, 'data'); v.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.round(Math.sin((2 * Math.PI * 660 * i) / rate) * 12000 * Math.min(1, (n - i) / 400)), true);
  let bin = '';
  const u8 = new Uint8Array(buf);
  for (let i = 0; i < u8.length; i++) bin += String.fromCharCode(u8[i]);
  return btoa(bin);
}
