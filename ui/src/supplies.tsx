// Расход зарядов и расходников: предупреждение «может не хватить» (чек-лист «Сейчас» и оверлей).
import type { ConsumableKind, SupplyCheck } from './types';
import { fmtNum } from './format';

export const KIND_RU: Record<ConsumableKind, string> = { charge: 'заряды', paste: 'паста', booster: 'бустер' };

/** Среднее: до 10 — с одним знаком («0,5 бустера за забег»). */
export const fmtAvg = (n: number) => (n < 10 ? n.toFixed(1).replace('.', ',').replace(',0', '') : fmtNum(n));

/** Минимум забегов с парой копий трюма для предупреждения (как `supplies::MIN_RUNS`). */
export const MIN_SUPPLY_RUNS = 3;

/** «BlastShot Condenser Pack M: максимум тратил 500 за забег, в трюме 320 — может не хватить». */
export function supplyText(c: SupplyCheck): string {
  let s = `${c.name}: максимум тратил ${fmtNum(c.max)} за забег, в трюме ${fmtNum(c.have ?? 0)}`;
  if (c.loaded) s += ` (+${fmtNum(c.loaded)} в оружии)`;
  return s + ' — может не хватить';
}

/** Подсказка: как посчитано «нужно». */
export function supplyTitle(c: SupplyCheck): string {
  const rule = c.runs >= 5 ? `p90 ${fmtNum(c.p90)} × 1,1 (не больше максимума ${fmtNum(c.max)})` : `максимум ${fmtNum(c.max)}`;
  const ld = c.kind === 'booster' ? '' : c.loaded == null ? ' · заряженное в оружии неизвестно — не вычитали' : ` − ${fmtNum(c.loaded)} заряжено в оружии`;
  return `Нужно в трюме ${fmtNum(c.need)}: ${rule}${ld} · по ${c.runs} забегам, в среднем ${fmtAvg(c.avg)}`;
}

/** Одна строка ⚠ (оверлей / чек-лист). */
export function SupplyWarn({ c, className = '' }: { c: SupplyCheck; className?: string }) {
  return <div className={`supply-warn ${className}`} title={supplyTitle(c)} data-testid="supply-warn">⚠ {supplyText(c)}</div>;
}
