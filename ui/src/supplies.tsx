// Расход зарядов и расходников: предупреждение «может не хватить» (чек-лист «Сейчас» и оверлей).
import type { SupplyCheck } from './types';
import { fmtNum, fmtQtyNum } from './format';
import { t } from './i18n';

/** Вид расходника: заряды / паста / бустер. */
export const kindLabel = (k: string) => (['charge', 'paste', 'booster'].includes(k) ? t(`kind.${k}`) : t('kind.other'));

/** Среднее: до 10 — с одним знаком («0,5 бустера за забег»). */
export const fmtAvg = (n: number) => (n < 10 ? fmtQtyNum(n, 1) : fmtNum(n));

/** Минимум забегов с парой копий трюма для предупреждения (как `supplies::MIN_RUNS`). */
export const MIN_SUPPLY_RUNS = 3;

/** «BlastShot Condenser Pack M: максимум тратил 500 за забег, в трюме 320 — может не хватить». */
export function supplyText(c: SupplyCheck): string {
  const p = { name: c.name, max: fmtNum(c.max), have: fmtNum(c.have ?? 0), loaded: fmtNum(c.loaded ?? 0) };
  return c.loaded ? t('sup.text_loaded', p) : t('sup.text', p);
}

/** Подсказка: как посчитано «нужно». */
export function supplyTitle(c: SupplyCheck): string {
  const rule = c.runs >= 5 ? t('sup.rule_p90', { p90: fmtNum(c.p90), max: fmtNum(c.max) }) : t('sup.rule_max', { max: fmtNum(c.max) });
  const ld = c.kind === 'booster' ? '' : c.loaded == null ? t('sup.loaded_unknown') : t('sup.loaded_minus', { n: fmtNum(c.loaded) });
  return t('sup.title', { need: fmtNum(c.need), rule, ld, n: c.runs, avg: fmtAvg(c.avg) });
}

/** Одна строка ⚠ (оверлей / чек-лист). */
export function SupplyWarn({ c, className = '' }: { c: SupplyCheck; className?: string }) {
  return <div className={`supply-warn ${className}`} title={supplyTitle(c)} data-testid="supply-warn">⚠ {supplyText(c)}</div>;
}
