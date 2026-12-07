import { Fragment, useEffect, useState } from 'react';
import type { CharLive, RunStatus, Snapshot, Verdict } from './types';
import { subscribeSnapshot } from './api';
import { fmtShort, STATUS_LABEL, VERDICT_LABEL } from './format';
import { WeatherIcon } from './icons';
import { filamentLabel, TIER_SOURCE_RU, TIER_WORDS, tierSure, WEATHER_TYPES } from './tiers';

export function useSnapshot(): Snapshot | null {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  useEffect(() => subscribeSnapshot(setSnap), []);
  return snap;
}

export const WEATHER_RU: Record<string, string> = {
  Electrical: 'Электро', Dark: 'Тьма', Firestorm: 'Огонь', Exotic: 'Экзотика', Gamma: 'Гамма',
};

export function WeatherChip({ weather, level, short }: { weather: string | null; level: number | null; short?: boolean }) {
  if (!weather) return null;
  return (
    <span className={`chip weather w-${weather.toLowerCase()}`} title={`${weather}${level ? `, сила погоды ${level}` : ''}`}>
      <WeatherIcon weather={weather} />
      {!short && <span>{WEATHER_RU[weather] ?? weather}</span>}
      {level != null && <b>{level}</b>}
    </span>
  );
}

export function VerdictBadge({ verdict, predicted }: { verdict: Verdict; predicted: number | null }) {
  return (
    <span className={`verdict v-${verdict}`}>
      <i className="dot" />
      {VERDICT_LABEL[verdict]}
      {predicted != null && verdict !== 'unknown' && <span className="num">{predicted >= 0 ? '+' : ''}{fmtShort(predicted)}</span>}
    </span>
  );
}

export function StatusChip({ status }: { status: RunStatus }) {
  return <span className={`chip status s-${status}`}>{STATUS_LABEL[status]}</span>;
}

/** Цвет таймера по оставшемуся времени + вердикту. */
export function timerTone(c: CharLive): Verdict {
  return c.run?.verdict ?? 'unknown';
}

const WEATHER_SHORT: Record<string, string> = { Electrical: 'Эл', Dark: 'Тьма', Firestorm: 'Огонь', Exotic: 'Экз', Gamma: 'Гам' };

/** «T5 · Электро»; «?» — тир не подтверждён (по Овермайнду или «как в прошлый раз»). */
export function TierChip({ tier, source, weather, filament, onClick, short, title }: {
  tier: number | null; source: string | null; weather?: string | null; filament?: string | null;
  onClick?: () => void; short?: boolean; title?: string;
}) {
  const sure = tierSure(source);
  const tip = title ?? (tier == null
    ? 'Тир неизвестен'
    : `${filament ?? filamentLabel(tier, weather)} — ${TIER_SOURCE_RU[source ?? ''] ?? ''}`);
  const body = tier == null
    ? <><b>T?</b>{!short && <span>тир</span>}</>
    : <>
        <b>T{tier}</b>
        {weather && <span>· {short ? (WEATHER_SHORT[weather] ?? weather) : (WEATHER_RU[weather] ?? weather)}</span>}
        {!sure && <i className="q">?</i>}
      </>;
  const cls = `chip tier t${tier ?? 'x'}${sure ? ' sure' : ''}${onClick ? ' click' : ''}`;
  return onClick
    ? <button type="button" className={cls} title={tip} onClick={(e) => { e.stopPropagation(); onClick(); }}>{body}</button>
    : <span className={cls} title={tip}>{body}</span>;
}

/** Выбор филамента: тир 0–6 × тип погоды. */
export function FilamentGrid({ value, onPick, onReset, resetLabel = 'Сбросить' }: {
  value: { tier: number; weather: string | null } | null;
  onPick: (tier: number, weather: string) => void;
  onReset?: () => void;
  resetLabel?: string;
}) {
  return (
    <div className="fil-grid" role="menu">
      <span />
      {TIER_WORDS.map((w, t) => <span key={t} className="fil-th" title={w}>T{t}</span>)}
      {WEATHER_TYPES.map((wt) => (
        <Fragment key={wt}>
          <span className={`fil-w w-${wt.toLowerCase()}`}><WeatherIcon weather={wt} size={12} />{WEATHER_RU[wt] ?? wt}</span>
          {TIER_WORDS.map((tw, t) => {
            const on = value?.tier === t && value.weather === wt;
            return (
              <button key={t} type="button" role="menuitemradio" aria-checked={on} className={`fil-cell${on ? ' on' : ''}`}
                title={`${tw} ${wt} Filament`} onClick={() => onPick(t, wt)}>{t}</button>
            );
          })}
        </Fragment>
      ))}
      {onReset && <button type="button" className="fil-reset" onClick={onReset}>{resetLabel}</button>}
    </div>
  );
}
