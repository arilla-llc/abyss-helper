// Свои графики на SVG/HTML: тонкие метки, скруглённые концы, приглушённая сетка, тултипы.
import { useMemo } from 'react';
import type { ProfitDay, Stats } from '../types';
import { fmtAxisIsk, fmtDayShort, fmtDur, fmtIsk, fmtIskSigned, fmtShort, fmtWeekday } from '../format';
import { t } from '../i18n';
import { shipName } from '../rust';
import { useTip } from './tip';
import { WeatherChip } from '../common';

const niceMax = (v: number, step: number) => Math.max(step, Math.ceil(v / step) * step);

/** Среднее по комнатам 1/2/3 — вертикальные столбики. */
export function RoomBars({ values }: { values: Stats['room_avg_s'] }) {
  const { ref, bind, node } = useTip();
  const max = niceMax(Math.max(...values.map((v) => v ?? 0)), 60);
  const W = 320, H = 190, padL = 34, padB = 26, padT = 22;
  const iw = W - padL - 8, ih = H - padB - padT;
  const bw = 46;
  const ticks = Array.from({ length: max / 60 + 1 }, (_, i) => i * 60);
  return (
    <div className="chart" ref={ref}>
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label={t('stats.h_rooms')}>
        {ticks.map((tk) => {
          const y = padT + ih - (tk / max) * ih;
          return (
            <g key={tk}>
              <line x1={padL} x2={W - 8} y1={y} y2={y} className="grid" />
              <text x={padL - 8} y={y + 4} className="axis" textAnchor="end">{t('chart.min', { v: tk / 60 })}</text>
            </g>
          );
        })}
        {values.map((v, i) => {
          const cx = padL + (iw / 3) * (i + 0.5);
          const h = v ? (v / max) * ih : 0;
          const y = padT + ih - h;
          return (
            <g key={i} {...bind(<><b>{t('ov.room')} {i + 1}</b><span>{t('chart.avg_v', { v: fmtShort(v) })}</span></>)}>
              <rect x={cx - iw / 6} y={padT} width={iw / 3} height={ih} fill="transparent" />
              <path d={roundTop(cx - bw / 2, y, bw, h, 5)} className={`bar r${i + 1}`} />
              <text x={cx} y={y - 7} textAnchor="middle" className="val">{fmtShort(v)}</text>
              <text x={cx} y={H - 8} textAnchor="middle" className="axis">{t('ov.room')} {i + 1}</text>
            </g>
          );
        })}
      </svg>
      {node}
    </div>
  );
}

function roundTop(x: number, y: number, w: number, h: number, r: number) {
  if (h <= 0) return '';
  r = Math.min(r, h, w / 2);
  return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
}

/** Спавны: среднее (столбик) + максимум (риска). HTML, чтобы подписи не обрезались. */
export function SpawnBars({ rows }: { rows: Stats['by_spawn'] }) {
  const { ref, bind, node } = useTip();
  const max = niceMax(Math.max(...rows.map((r) => r.max_s), 1), 120);
  return (
    <div className="hbars" ref={ref}>
      <div className="legend">
        <span><i className="sw bar" />{t('chart.avg')}</span>
        <span><i className="sw tick" />{t('chart.max')}</span>
      </div>
      {rows.map((r) => (
        <div className="hbar-row" key={r.spawn} {...bind(<><b>{r.spawn}</b><span>{t('chart.avg_max', { a: fmtShort(r.avg_s), m: fmtShort(r.max_s) })}</span><span>{t('chart.rooms', { n: r.rooms })}</span></>)}>
          <span className="lbl" title={r.spawn}>{r.spawn}</span>
          <div className="track">
            <div className={`fill${r.avg_s >= 360 ? ' hot' : ''}`} style={{ width: `${(r.avg_s / max) * 100}%` }} />
            <i className="max" style={{ left: `${(r.max_s / max) * 100}%` }} />
          </div>
          <span className="val num">{fmtShort(r.avg_s)}</span>
          <span className="sub num">{r.rooms}</span>
        </div>
      ))}
      <div className="hbar-axis">
        <span />
        <div className="ticks">
          {Array.from({ length: max / 120 + 1 }, (_, i) => (
            <span key={i} style={{ left: `${((i * 120) / max) * 100}%` }}>{t('chart.min', { v: i * 2 })}</span>
          ))}
        </div>
      </div>
      {node}
    </div>
  );
}

/** Столбики по дням (кол-во забегов). */
export function DayColumns({ rows }: { rows: Stats['by_day'] }) {
  const { ref, bind, node } = useTip();
  const max = niceMax(Math.max(...rows.map((r) => r.runs), 1), 2);
  const W = 420, H = 170, padL = 26, padB = 34, padT = 14;
  const iw = W - padL - 6, ih = H - padB - padT;
  const step = iw / Math.max(rows.length, 1);
  const bw = Math.min(26, step * 0.56);
  const ticks = Array.from({ length: max / 2 + 1 }, (_, i) => i * 2);
  return (
    <div className="chart" ref={ref}>
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label={t('stats.h_per_day')}>
        {ticks.map((tk) => {
          const y = padT + ih - (tk / max) * ih;
          return <g key={tk}><line x1={padL} x2={W - 6} y1={y} y2={y} className="grid" /><text x={padL - 7} y={y + 4} textAnchor="end" className="axis">{tk}</text></g>;
        })}
        {rows.map((r, i) => {
          const cx = padL + step * (i + 0.5);
          const h = (r.runs / max) * ih;
          return (
            <g key={r.date} {...bind(<><b>{fmtDayShort(r.date)}, {fmtWeekday(r.date)}</b><span>{t('runs.n', { n: r.runs })}</span><span>{t('chart.avg_is', { v: fmtShort(r.avg_s) })}</span></>)}>
              <rect x={cx - step / 2} y={padT} width={step} height={ih} fill="transparent" />
              <path d={roundTop(cx - bw / 2, padT + ih - h, bw, h, 4)} className="bar r1" />
              <text x={cx} y={H - 18} textAnchor="middle" className="axis">{fmtDayShort(r.date)}</text>
              <text x={cx} y={H - 5} textAnchor="middle" className="axis faint">{fmtWeekday(r.date)}</text>
            </g>
          );
        })}
      </svg>
      {node}
    </div>
  );
}

/** Профит по дням: столбик вверх — плюс, вниз — минус. */
/** Профит по дням. Дни «по истории продаж» (до подключения ESI) — штриховкой; смешанные — штрихованная доля снизу. */
export function IskColumns({ rows, height = 170, estimate = false }: { rows: ProfitDay[]; height?: number; estimate?: boolean }) {
  const { ref, bind, node } = useTip();
  const hi = Math.max(0, ...rows.map((r) => r.isk_net));
  const lo = Math.min(0, ...rows.map((r) => r.isk_net));
  const step0 = niceStep((hi - lo) / 4 || 1e6);
  const top = Math.max(step0, Math.ceil(hi / step0) * step0);
  const bottom = Math.floor(lo / step0) * step0;
  const W = 420, H = height, padL = 44, padB = 34, padT = 14;
  const iw = W - padL - 6, ih = H - padB - padT;
  const step = iw / Math.max(rows.length, 1);
  const bw = Math.min(26, step * 0.56);
  const y = (v: number) => padT + ((top - v) / (top - bottom)) * ih;
  const ticks: number[] = [];
  for (let t = bottom; t <= top + 1; t += step0) ticks.push(t);
  // estimate — режим «Заработано»: до подключения оценка (продажи + склад − филаменты) по времени в абиссе
  const srcLabel = (r: ProfitDay) => r.source === 'history'
    ? t('chart.src_hist')
    : r.source === 'estimate' ? t('chart.src_est')
    : r.source === 'mixed' ? `${Math.round(r.history_share * 100)}% — ${estimate ? t('chart.src_mix_est') : t('chart.src_mix_hist')}` : null;
  const parts = (r: ProfitDay) => {
    const b = r.breakdown;
    if (!estimate || !b) return t('chart.parts', { loot: fmtIsk(r.isk_in), fil: fmtIsk(r.isk_out) });
    const p = [b.sold ? t('bd.sold', { v: fmtIsk(b.sold) }) : '', b.stock ? t('chart.stock', { v: fmtIsk(b.stock) }) : '', b.dropped ? t('bd.dropped', { v: fmtIsk(b.dropped) }) : '', t('bd.burned', { v: fmtIsk(b.burned) })];
    return p.filter(Boolean).join(' · ');
  };
  return (
    <div className="chart" ref={ref}>
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label={t('stats.h_profit')}>
        <defs>
          <pattern id="hatch-pos" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="5" height="5" className="hatch-bg pos" /><line x1="0" y1="0" x2="0" y2="5" className="hatch-ln pos" />
          </pattern>
          <pattern id="hatch-neg" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <rect width="5" height="5" className="hatch-bg neg" /><line x1="0" y1="0" x2="0" y2="5" className="hatch-ln neg" />
          </pattern>
        </defs>
        {ticks.map((tk) => (
          <g key={tk}>
            <line x1={padL} x2={W - 6} y1={y(tk)} y2={y(tk)} className={tk === 0 ? 'ref' : 'grid'} />
            <text x={padL - 7} y={y(tk) + 4} textAnchor="end" className="axis">{fmtAxisIsk(tk)}</text>
          </g>
        ))}
        {rows.map((r, i) => {
          const cx = padL + step * (i + 0.5);
          const h = Math.abs(y(r.isk_net) - y(0));
          const pos = r.isk_net >= 0;
          const hist = r.source === 'history' || r.source === 'estimate';
          const part = r.source === 'mixed' ? h * r.history_share : 0;
          const note = srcLabel(r);
          return (
            <g key={r.date} {...bind(<><b>{fmtDayShort(r.date)}, {fmtWeekday(r.date)}</b><span>{t('chart.net', { v: fmtIskSigned(r.isk_net) })}</span><span>{parts(r)}</span>{note && <span className="tip-hist">{note}</span>}<span>{r.isk_per_hour != null ? t('chart.iskh', { v: fmtIsk(r.isk_per_hour) }) + ' · ' : ''}{t('runs.n', { n: r.runs })}</span></>)}>
              <rect x={cx - step / 2} y={padT} width={step} height={ih} fill="transparent" />
              {pos
                ? <path d={roundTop(cx - bw / 2, y(r.isk_net), bw, h, 4)} className={`bar isk-pos${hist ? ' hist' : ''}`} />
                : <path d={roundBottom(cx - bw / 2, y(0), bw, h, 4)} className={`bar isk-neg${hist ? ' hist' : ''}`} />}
              {part > 1 && (pos
                ? <rect x={cx - bw / 2} y={y(0) - part} width={bw} height={part} className="bar isk-pos hist" />
                : <rect x={cx - bw / 2} y={y(0)} width={bw} height={part} className="bar isk-neg hist" />)}
              <text x={cx} y={H - 18} textAnchor="middle" className="axis">{fmtDayShort(r.date)}</text>
              <text x={cx} y={H - 5} textAnchor="middle" className="axis faint">{fmtWeekday(r.date)}</text>
            </g>
          );
        })}
      </svg>
      {node}
    </div>
  );
}

function niceStep(raw: number) {
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  const m = raw / p;
  return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * p;
}


function roundBottom(x: number, y: number, w: number, h: number, r: number) {
  if (h <= 0) return '';
  r = Math.min(r, h, w / 2);
  return `M${x},${y}V${y + h - r}Q${x},${y + h} ${x + r},${y + h}H${x + w - r}Q${x + w},${y + h} ${x + w},${y + h - r}V${y}Z`;
}

/** По кораблям: кол-во забегов полоской + среднее. */
export function ShipRows({ rows }: { rows: Stats['by_ship'] }) {
  const { ref, bind, node } = useTip();
  const max = Math.max(...rows.map((r) => r.runs), 1);
  return (
    <div className="wrows" ref={ref}>
      {rows.map((r) => (
        <div className="wrow" key={r.ship} {...bind(<><b>{shipName(r.ship)}</b><span>{t('runs.n', { n: r.runs })}</span><span>{t('chart.avg_best', { a: fmtShort(r.avg_s), b: fmtShort(r.best_s) })}</span></>)}>
          <span className="w ship">{shipName(r.ship)}</span>
          <div className="track"><div className="fill" style={{ width: `${(r.runs / max) * 100}%` }} /></div>
          <span className="val num">{r.runs}</span>
          <span className="sub num">{t('ov.avg')} {fmtShort(r.avg_s)}</span>
        </div>
      ))}
      {node}
    </div>
  );
}

/** Линия среднего времени по дням + пунктир общего среднего. */
export function DayLine({ rows, overall }: { rows: Stats['by_day']; overall: number | null }) {
  const { ref, bind, node } = useTip();
  const vals = rows.map((r) => r.avg_s).filter((v): v is number => v != null);
  const lo = Math.max(0, Math.floor((Math.min(...vals, overall ?? Infinity) - 60) / 120) * 120);
  const hi = niceMax(Math.max(...vals, overall ?? 0) + 30, 120);
  const W = 420, H = 170, padL = 34, padB = 34, padT = 14;
  const iw = W - padL - 10, ih = H - padB - padT;
  const step = iw / Math.max(rows.length, 1);
  const y = (v: number) => padT + ih - ((v - lo) / (hi - lo)) * ih;
  const pts = rows.map((r, i) => ({ r, x: padL + step * (i + 0.5), y: r.avg_s != null ? y(r.avg_s) : null }));
  const path = useMemo(() => pts.filter((p) => p.y != null).map((p, i) => `${i ? 'L' : 'M'}${p.x},${p.y}`).join(''), [pts]);
  const ticks: number[] = [];
  for (let t = lo; t <= hi; t += 120) ticks.push(t);
  return (
    <div className="chart" ref={ref}>
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label={t('stats.h_avg_day')}>
        {ticks.map((tk) => <g key={tk}><line x1={padL} x2={W - 10} y1={y(tk)} y2={y(tk)} className="grid" /><text x={padL - 7} y={y(tk) + 4} textAnchor="end" className="axis">{t('chart.min', { v: tk / 60 })}</text></g>)}
        {overall != null && <><line x1={padL} x2={W - 10} y1={y(overall)} y2={y(overall)} className="ref" /><text x={padL + 6} y={y(overall) - 6} textAnchor="start" className="axis">{t('ov.avg')} {fmtShort(overall)}</text></>}
        <path d={path} className="line" />
        {pts.map((p) => (
          <g key={p.r.date} {...bind(<><b>{fmtDayShort(p.r.date)}, {fmtWeekday(p.r.date)}</b><span>{t('chart.avg_is', { v: fmtShort(p.r.avg_s) })}</span><span>{t('runs.n', { n: p.r.runs })}</span></>)}>
            <rect x={p.x - step / 2} y={padT} width={step} height={ih} fill="transparent" />
            {p.y != null && <circle cx={p.x} cy={p.y} r={4.5} className="dot" />}
            <text x={p.x} y={H - 18} textAnchor="middle" className="axis">{fmtDayShort(p.r.date)}</text>
            <text x={p.x} y={H - 5} textAnchor="middle" className="axis faint">{fmtWeekday(p.r.date)}</text>
          </g>
        ))}
      </svg>
      {node}
    </div>
  );
}

/** По погоде: кол-во забегов полоской + среднее. */
export function WeatherRows({ rows }: { rows: Stats['by_weather'] }) {
  const { ref, bind, node } = useTip();
  const max = Math.max(...rows.map((r) => r.runs), 1);
  return (
    <div className="wrows" ref={ref}>
      {rows.map((r) => (
        <div className="wrow" key={`${r.weather}${r.level}`} {...bind(<><b>{r.weather} {r.level ?? ''}</b><span>{t('runs.n', { n: r.runs })}</span><span>{t('chart.avg_is', { v: fmtShort(r.avg_s) })}</span></>)}>
          <span className="w"><WeatherChip weather={r.weather} level={r.level} /></span>
          <div className="track"><div className="fill" style={{ width: `${(r.runs / max) * 100}%` }} /></div>
          <span className="val num">{r.runs}</span>
          <span className="sub num">{t('ov.avg')} {fmtShort(r.avg_s)}</span>
        </div>
      ))}
      {node}
    </div>
  );
}

/** Кольцо 20 минут для крупной карточки. */
export function TimerRing({ elapsed, left, predictedEnd, verdict, size = 168 }: { elapsed: number; left: number; predictedEnd: number | null; verdict: string; size?: number }) {
  const r = size / 2 - 9;
  const c = 2 * Math.PI * r;
  const pct = Math.min(1, Math.max(0, elapsed / 1200));
  const pe = predictedEnd != null ? Math.min(1, predictedEnd / 1200) : null;
  const ang = pe != null ? pe * 2 * Math.PI - Math.PI / 2 : 0;
  return (
    <div className={`ring v-${verdict}`} style={{ width: size, height: size }}>
      <svg viewBox={`0 0 ${size} ${size}`} width={size} height={size}>
        <circle cx={size / 2} cy={size / 2} r={r} className="ring-bg" />
        <circle cx={size / 2} cy={size / 2} r={r} className="ring-fg" strokeDasharray={`${c * pct} ${c}`} transform={`rotate(-90 ${size / 2} ${size / 2})`} />
        {pe != null && (
          <line className="ring-pred"
            x1={size / 2 + (r - 9) * Math.cos(ang)} y1={size / 2 + (r - 9) * Math.sin(ang)}
            x2={size / 2 + (r + 6) * Math.cos(ang)} y2={size / 2 + (r + 6) * Math.sin(ang)} />
        )}
      </svg>
      <div className="ring-center">
        <span className={`ring-time num${left < 0 ? ' over' : ''}`}>{fmtDur(left)}</span>
        <span className="ring-lbl">{t('chart.left')}</span>
      </div>
    </div>
  );
}
