// «Начало учёта» и оценка по истории продаж — общие для «Статистики» и «Настроек».
import type { Settings } from '../types';
import { patchSettings, todayDate } from '../api';
import { fmtDayShort } from '../format';
import { t } from '../i18n';

/** Кнопки «Считать с сегодня» / «Сбросить — всё время» и переключатель оценки. */
export function AccountingControls({ s, onChange, compact }: { s: Settings | null; onChange: (s: Settings) => void; compact?: boolean }) {
  const from = s?.stats_from ?? null;
  const set = (patch: Partial<Settings>) => patchSettings(patch).then(onChange).catch(console.error);
  return (
    <div className={compact ? 'acct-bar' : 'acct-set'} data-testid="acct">
      <span>{t('acct.from')} <b data-testid="acct-from">{from ? t('acct.since', { d: fmtDayShort(from) }) : t('acct.all_time')}</b></span>
      <button className="btn sm" onClick={() => set({ stats_from: todayDate() })} disabled={from === todayDate()}>{t('acct.today')}</button>
      {from && <button className="btn ghost sm" onClick={() => set({ stats_from: null })}>{t('acct.reset')}</button>}
      <label className="toggle" title={t('acct.est_title')}>
        <input type="checkbox" checked={!!s?.include_estimate} onChange={(e) => set({ include_estimate: e.target.checked })} />
        <span className="sw" />{t('acct.est')}
      </label>
    </div>
  );
}
