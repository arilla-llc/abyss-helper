// Главное окно → «Системы»: спокойные хайсек-системы для абисса вокруг выбранной базы.
// Карта (SDE) вшита в сборку; активность — публичный ESI (прыжки и уничтожения за час), собирает Rust,
// 2 запроса в час, почасовые снимки 30 дней. «Сколько пилотов в космосе / на станциях» ESI не отдаёт —
// это нигде не обещаем, ориентир — прыжки. База, системы и своя история — только локально.
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import type { HourBucket, SystemHit, SystemHours, SystemRow, SystemsSettings, SystemsView } from '../types';
import { getSettings, patchSettings, subscribeSystems, systemHours, systemsSearch, systemsView } from '../api';
import { IconAlert, IconGlobe, IconX } from '../icons';
import { PageHead } from './MainWindow';
import { intlLocale, rich, t, useLang } from '../i18n';
import { localHour, normalizeSystems, secColor } from '../systemsModel';
import '../styles/systems.css';

type SortKey = 'name' | 'sec' | 'region' | 'jumps_from_base' | 'station' | 'jumps_1h' | 'jumps_avg_24h' | 'ships_1h' | 'ships_24h' | 'ships_7d'
  | 'pods_1h' | 'pods_24h' | 'npc_1h' | 'npc_24h' | 'calm' | 'my_runs';
type Sort = { key: SortKey; dir: 1 | -1 };

const SEC_STEPS = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

/** UTC ISO (без зоны) → местное время «14:05». */
function utcTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(`${iso}Z`);
  return Number.isNaN(d.getTime()) ? '—' : d.toLocaleTimeString(intlLocale(), { hour: '2-digit', minute: '2-digit' });
}

const num = (v: number | null | undefined) => (v == null ? '—' : v >= 10 || Number.isInteger(v) ? Math.round(v).toLocaleString(intlLocale()) : v.toLocaleString(intlLocale(), { maximumFractionDigits: 1 }));

export function SecBadge({ sec }: { sec: number }) {
  return <b className="sys-sec num" style={{ color: secColor(sec) }}>{sec.toFixed(1)}</b>;
}

function compare(a: SystemRow, b: SystemRow, s: Sort): number {
  const va = a[s.key] as number | string | boolean | null;
  const vb = b[s.key] as number | string | boolean | null;
  // пустые — всегда в конце
  if (va == null && vb == null) return a.name.localeCompare(b.name);
  if (va == null) return 1;
  if (vb == null) return -1;
  const c = typeof va === 'string' ? va.localeCompare(vb as string) : Number(va) - Number(vb);
  return c * s.dir || a.jumps_from_base - b.jumps_from_base || a.name.localeCompare(b.name);
}

export default function SystemsTab() {
  useLang();
  const [cfg, setCfg] = useState<SystemsSettings | null>(null);
  const [view, setView] = useState<SystemsView | null>(null);
  const [sort, setSort] = useState<Sort>({ key: 'calm', dir: -1 });
  const [open, setOpen] = useState<number | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => { getSettings().then((s) => setCfg(normalizeSystems(s.systems))).catch(() => setCfg(normalizeSystems(null))); }, []);
  useEffect(() => subscribeSystems(() => setTick((x) => x + 1)), []);
  const q = cfg && { base: cfg.base, radius: cfg.radius, only_highsec: cfg.only_highsec, min_sec: cfg.min_sec, only_station: cfg.only_station, highsec_route: cfg.highsec_route };
  const qKey = JSON.stringify(q);
  useEffect(() => {
    if (!q) return;
    let alive = true;
    systemsView(q).then((v) => alive && setView(v)).catch(() => {});
    return () => { alive = false; };
  }, [qKey, tick]); // eslint-disable-line react-hooks/exhaustive-deps

  const save = (patch: Partial<SystemsSettings>) => {
    if (!cfg) return;
    const next = { ...cfg, ...patch };
    setCfg(next);
    patchSettings({ systems: next }).catch(() => {});
  };

  const rows = useMemo(() => [...(view?.rows ?? [])].sort((a, b) => compare(a, b, sort)), [view, sort]);
  const by = (key: SortKey) => setSort((s) => (s.key === key ? { key, dir: s.dir === 1 ? -1 : 1 } : { key, dir: key === 'name' || key === 'region' || key === 'jumps_from_base' ? 1 : -1 }));

  if (!cfg) return <div className="page"><div className="loading">{t('common.loading')}</div></div>;
  const cov = view?.coverage;
  const err = view?.poll.find((p) => p.error)?.error ?? null;
  const lastAt = view?.poll.map((p) => p.last_modified).filter(Boolean).sort().pop() ?? null;
  const nextAt = view?.poll.map((p) => p.next_at).filter(Boolean).sort()[0] ?? null;

  const Th = ({ k, label, title, cls }: { k: SortKey; label: string; title?: string; cls?: string }) => (
    <th className={cls} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} title={title}>
      <button className="sys-sort" data-sort={k} onClick={() => by(k)}>
        {label}{sort.key === k && <i>{sort.dir === 1 ? '▲' : '▼'}</i>}
      </button>
    </th>
  );

  return (
    <div className="page wide" data-testid="sys-page">
      <PageHead title={t('nav.systems')} sub={t('sys.sub')} />
      <p className="sys-privacy" data-testid="sys-privacy">{rich('sys.privacy')}</p>

      <section className="card sys-controls" data-testid="sys-controls">
        <div className="sys-row">
          <span className="sys-lbl">{t('sys.base')}</span>
          <BasePicker base={view?.base ?? null} baseId={cfg.base} onPick={(h) => { setOpen(null); save({ base: h?.id ?? null }); }} />
          <span className="sys-lbl">{t('sys.radius')}</span>
          <select className="input sys-sel" data-testid="sys-radius" value={cfg.radius} onChange={(e) => save({ radius: Number(e.target.value) })}>
            {Array.from({ length: 15 }, (_, i) => i + 1).map((n) => <option key={n} value={n}>{t('sys.jumps_n', { n })}</option>)}
          </select>
        </div>
        <div className="sys-row toggles-row">
          <Toggle id="sys-only-hs" on={cfg.only_highsec} label={t('sys.only_hs')}
            onChange={(v) => save({ only_highsec: v, min_sec: v && cfg.min_sec != null && cfg.min_sec < 0.5 ? null : cfg.min_sec })} />
          <label className="sys-minsec">
            <span>{t('sys.min_sec')}</span>
            <select className="input sys-sel" data-testid="sys-min-sec" value={cfg.min_sec == null ? '' : cfg.min_sec.toFixed(1)}
              onChange={(e) => save({ min_sec: e.target.value === '' ? null : Number(e.target.value) })}>
              <option value="">{t('sys.min_any')}</option>
              {SEC_STEPS.filter((x) => !cfg.only_highsec || x >= 0.5).map((x) => <option key={x} value={x.toFixed(1)}>{x.toFixed(1)}</option>)}
            </select>
          </label>
          <Toggle id="sys-only-station" on={cfg.only_station} label={t('sys.only_station')} onChange={(v) => save({ only_station: v })} />
          <Toggle id="sys-hs-route" on={cfg.highsec_route} label={t('sys.hs_route')} onChange={(v) => save({ highsec_route: v })} />
        </div>
        <div className="sys-row sys-status" data-testid="sys-status">
          <Toggle id="sys-collect" on={cfg.collect} label={t('sys.collect')} onChange={(v) => save({ collect: v })} />
          {cov && cfg.collect && (
            <span className="muted" data-testid="sys-coverage">
              {cov.jumps_24h + cov.jumps_7d === 0 ? t('sys.coverage_wait') : t('sys.coverage', { n: cov.jumps_24h, m: cov.jumps_7d })}
              {lastAt && <> · {t('sys.updated', { t: utcTime(lastAt) })}</>}
              {nextAt && <> · {t('sys.next', { t: utcTime(nextAt) })}</>}
            </span>
          )}
        </div>
        {!cfg.collect && <div className="sys-note" data-testid="sys-collect-off"><IconAlert size={15} />{t('sys.collect_off')}</div>}
        {cfg.collect && cov && cov.jumps_24h + cov.jumps_7d === 0 && <div className="sys-note" data-testid="sys-no-history"><IconAlert size={15} />{t('sys.coverage_none')}</div>}
        {err && <div className="sys-note bad"><IconAlert size={15} />ESI: <span data-raw>{err}</span></div>}
      </section>

      {cfg.base == null ? (
        <div className="card empty sys-empty" data-testid="sys-pick-base"><IconGlobe size={18} />{t('sys.base_none')}</div>
      ) : !view ? (
        <div className="loading">{t('common.loading')}</div>
      ) : rows.length === 0 ? (
        <div className="card empty sys-empty" data-testid="sys-empty">{t('sys.empty', { n: cfg.radius })}</div>
      ) : (
        <section className="card sys-card">
          <table className="sys-table" data-testid="sys-table">
            <thead>
              <tr className="grp">
                <th colSpan={5} />
                <th colSpan={2} title={t('sys.jumps_tip')}>{t('sys.grp_jumps')}</th>
                <th colSpan={3}>{t('sys.grp_ships')}</th>
                <th colSpan={2}>{t('sys.grp_pods')}</th>
                <th colSpan={2} title={t('sys.npc_tip')}>{t('sys.grp_npc')}</th>
                <th />
              </tr>
              <tr>
                <Th k="name" label={t('sys.col_system')} cls="l" />
                <Th k="sec" label={t('sys.col_sec')} />
                <Th k="region" label={t('sys.col_region')} cls="l" />
                <Th k="jumps_from_base" label={t('sys.col_dist')} title={t('sys.col_dist_title')} />
                <Th k="station" label={t('sys.col_station')} title={t('sys.station_title')} />
                <Th k="jumps_1h" label={t('sys.sub_1h')} title={t('sys.jumps_tip')} cls="g" />
                <Th k="jumps_avg_24h" label={t('sys.sub_avg24')} title={t('sys.jumps_tip')} />
                <Th k="ships_1h" label={t('sys.sub_1h')} cls="g" />
                <Th k="ships_24h" label={t('sys.sub_24h')} />
                <Th k="ships_7d" label={t('sys.sub_7d')} />
                <Th k="pods_1h" label={t('sys.sub_1h')} cls="g" />
                <Th k="pods_24h" label={t('sys.sub_24h')} />
                <Th k="npc_1h" label={t('sys.sub_1h')} cls="g" title={t('sys.npc_tip')} />
                <Th k="npc_24h" label={t('sys.sub_24h')} title={t('sys.npc_tip')} />
                <Th k="calm" label={t('sys.col_calm')} title={t('sys.calm_tip')} cls="g" />
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <SysRow key={r.id} r={r} open={open === r.id} onClick={() => setOpen(open === r.id ? null : r.id)} />
              ))}
            </tbody>
          </table>
        </section>
      )}

      <div className="sys-foot">
        <p data-testid="sys-calm-formula">{t('sys.calm_formula')}</p>
        <p data-testid="sys-no-pilots">{t('sys.no_pilots')}</p>
        {view && <p className="muted">{t('sys.map_src', { date: view.map_generated })}</p>}
      </div>
    </div>
  );
}

function Toggle({ id, on, label, onChange }: { id: string; on: boolean; label: string; onChange: (v: boolean) => void }) {
  return (
    <label className="toggle">
      <input type="checkbox" data-testid={id} checked={on} onChange={(e) => onChange(e.target.checked)} />
      <span className="sw" />
      <span>{label}</span>
    </label>
  );
}

function SysRow({ r, open, onClick }: { r: SystemRow; open: boolean; onClick: () => void }) {
  return (
    <>
      <tr className={`sys-tr${open ? ' open' : ''}`} data-testid="sys-row" data-name={r.name} onClick={onClick}>
        <td className="l name">
          {r.my_runs > 0 && <span className="sys-star" data-testid="sys-star" title={t('sys.star_title', { n: r.my_runs })}>★{r.my_runs}</span>}
          <b>{r.name}</b>
        </td>
        <td><SecBadge sec={r.sec} /></td>
        <td className="l region" title={r.constellation ? `${r.region} · ${r.constellation}` : r.region}>{r.region}</td>
        <td className="num">{r.jumps_from_base}</td>
        <td>{r.station ? <span className="sys-st" title={t('sys.station_title')}>✓</span> : <span className="muted">—</span>}</td>
        <td className="num g">{num(r.jumps_1h)}</td>
        <td className="num" title={r.jumps_avg_7d != null ? t('sys.avg7', { n: num(r.jumps_avg_7d) }) : undefined}>{num(r.jumps_avg_24h)}</td>
        <td className={`num g${r.ships_1h ? ' bad' : ''}`}>{num(r.ships_1h)}</td>
        <td className={`num${r.ships_24h ? ' bad' : ''}`}>{num(r.ships_24h)}</td>
        <td className="num">{num(r.ships_7d)}</td>
        <td className={`num g${r.pods_1h ? ' bad' : ''}`}>{num(r.pods_1h)}</td>
        <td className={`num${r.pods_24h ? ' bad' : ''}`}>{num(r.pods_24h)}</td>
        <td className="num g">{num(r.npc_1h)}</td>
        <td className="num">{num(r.npc_24h)}</td>
        <td className="g"><Calm v={r.calm} /></td>
      </tr>
      {open && (
        <tr className="sys-detail" data-testid="sys-detail">
          <td colSpan={15}><HoursChart id={r.id} name={r.name} /></td>
        </tr>
      )}
    </>
  );
}

function Calm({ v }: { v: number | null }) {
  if (v == null) return <span className="muted">—</span>;
  const tone = v >= 80 ? 'ok' : v >= 50 ? 'mid' : 'bad';
  return <span className={`sys-calm ${tone}`} data-testid="sys-calm">{v}</span>;
}

function BasePicker({ base, baseId, onPick }: { base: SystemHit | null; baseId: number | null; onPick: (h: SystemHit | null) => void }) {
  const [text, setText] = useState('');
  const [hits, setHits] = useState<SystemHit[]>([]);
  const [hl, setHl] = useState(0);
  const [focus, setFocus] = useState(false);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    let alive = true;
    if (!text.trim()) { setHits([]); return; }
    systemsSearch(text).then((h) => { if (alive) { setHits(h); setHl(0); } }).catch(() => {});
    return () => { alive = false; };
  }, [text]);
  const pick = (h: SystemHit) => { onPick(h); setText(''); setHits([]); ref.current?.blur(); };
  const key = (e: KeyboardEvent) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); setHl((x) => Math.min(x + 1, hits.length - 1)); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); setHl((x) => Math.max(x - 1, 0)); }
    else if (e.key === 'Enter' && hits[hl]) { e.preventDefault(); pick(hits[hl]); }
    else if (e.key === 'Escape') { setText(''); }
  };
  return (
    <div className="sys-base">
      {baseId != null && base && (
        <span className="sys-base-chip" data-testid="sys-base">
          <b>{base.name}</b><SecBadge sec={base.sec} /><span className="muted">{base.region}</span>
          <button className="btn ghost" aria-label={t('sys.base_clear')} title={t('sys.base_clear')} data-testid="sys-base-clear" onClick={() => onPick(null)}><IconX size={13} /></button>
        </span>
      )}
      <div className="sys-ac">
        <input ref={ref} className="input" data-testid="sys-base-input" value={text} placeholder={baseId != null ? t('sys.base_change') : t('sys.base_ph')}
          onChange={(e) => setText(e.target.value)} onKeyDown={key} onFocus={() => setFocus(true)} onBlur={() => setTimeout(() => setFocus(false), 150)} />
        {focus && text.trim() && (
          <ul className="sys-hits" data-testid="sys-hits">
            {hits.length === 0 && <li className="muted">{t('sys.no_hits')}</li>}
            {hits.map((h, i) => (
              <li key={h.id} className={i === hl ? 'on' : ''} data-testid="sys-hit" onMouseDown={(e) => { e.preventDefault(); pick(h); }} onMouseEnter={() => setHl(i)}>
                <b>{h.name}</b><SecBadge sec={h.sec} /><span className="muted">{h.region}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

/** Мини-график по часам суток (местное время): столбики — прыжки/ч, красные — уничтожено судов и капсул. */
function HoursChart({ id, name }: { id: number; name: string }) {
  const [h, setH] = useState<SystemHours | null | undefined>(undefined);
  useEffect(() => { systemHours(id).then(setH).catch(() => setH(null)); }, [id]);
  if (h === undefined) return <div className="muted">{t('common.loading')}</div>;
  if (!h || h.total === 0) return <div className="muted" data-testid="sys-hours-none">{t('sys.hours_none')}</div>;
  // по местному времени: 0..23
  const local: (HourBucket & { lh: number })[] = h.hours.map((b) => ({ ...b, lh: localHour(b.hour) })).sort((a, b) => a.lh - b.lh);
  const maxJ = Math.max(1, ...local.map((b) => b.jumps ?? 0));
  const maxK = Math.max(1, ...local.map((b) => b.kills ?? 0));
  const known = local.filter((b) => b.jumps != null);
  const quiet = [...known].sort((a, b) => (a.jumps! + 20 * (a.kills ?? 0)) - (b.jumps! + 20 * (b.kills ?? 0))).slice(0, 3).map((b) => b.lh);
  const W = 24 * 22;
  const H = 90;
  const hh = (x: number) => `${String(x).padStart(2, '0')}`;
  return (
    <div className="sys-hours" data-testid="sys-hours">
      <div className="sys-hours-head">
        <b>{t('sys.hours_title', { name })}</b>
        <span className="muted">{t('sys.hours_note', { n: h.total })}</span>
      </div>
      <svg viewBox={`0 0 ${W} ${H + 16}`} className="sys-hours-svg" role="img" aria-label={t('sys.hours_title', { name })}>
        {local.map((b, i) => {
          const x = i * 22 + 3;
          const jh = b.jumps == null ? 0 : Math.max(1, (b.jumps / maxJ) * (H - 6));
          const kh = b.kills ? Math.max(2, (b.kills / maxK) * 28) : 0;
          return (
            <g key={b.lh} data-testid="sys-hour" data-hour={b.lh}>
              <title>{`${hh(b.lh)}:00 — ${t('sys.legend_jumps')}: ${num(b.jumps)} · ${t('sys.legend_kills')}: ${num(b.kills)} · NPC: ${num(b.npc)}`}</title>
              <rect x={x} y={H - jh} width={16} height={jh} rx={2} className={`bar${quiet.includes(b.lh) ? ' quiet' : ''}${b.jumps == null ? ' none' : ''}`} />
              {kh > 0 && <rect x={x + 5} y={H - kh} width={6} height={kh} rx={1} className="kill" />}
              {i % 3 === 0 && <text x={x + 8} y={H + 13} textAnchor="middle">{hh(b.lh)}</text>}
            </g>
          );
        })}
      </svg>
      <div className="sys-hours-legend">
        <span><i className="lg-j" />{t('sys.legend_jumps')}</span>
        <span><i className="lg-k" />{t('sys.legend_kills')}</span>
        <span><i className="lg-q" />{t('sys.legend_quiet')}</span>
        {quiet.length > 0 && <b data-testid="sys-quiet">{t('sys.quiet', { h: [...quiet].sort((a, b) => a - b).map((x) => `${hh(x)}:00`).join(', ') })}</b>}
      </div>
    </div>
  );
}
