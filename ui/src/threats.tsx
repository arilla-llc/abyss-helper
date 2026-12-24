// «Кто что делает» в комнате: угрозы из журнала (факт) и по справочнику (ⓘ, курсив).
import type { Enemy, RoomThreat, ThreatKind, ThreatMob } from './types';
import { fmtDec, fmtNum } from './format';
import { t } from './i18n';

/** Короткая метка способности: скрам, сетка, нейт… */
export const threatLabel = (k: ThreatKind) => t(`th.k.${k}`);

/** Строки блока: ECM, дампы и дизрапторы — одной строкой. */
const LINES: { kinds: ThreatKind[]; icon: string; title: (k: ThreatKind[]) => string }[] = [
  { kinds: ['scram'], icon: '🔒', title: () => t('th.line.scram') },
  { kinds: ['web'], icon: '🕸', title: () => t('th.line.web') },
  { kinds: ['neut'], icon: '⚡', title: () => t('th.line.neut') },
  { kinds: ['ecm', 'damp', 'td'], icon: '📡', title: (k) => k.map((x) => t(`th.line.${x}`)).join(', ') },
  { kinds: ['paint'], icon: '🎯', title: () => t('th.line.paint') },
  { kinds: ['rep'], icon: '✚', title: () => t('th.line.rep') },
  { kinds: ['dps'], icon: '💥', title: () => t('th.line.dps') },
];

type Line = { icon: string; title: string; kinds: ThreatKind[]; log: ThreatMob[]; ref: ThreatMob[] };

/** Сгруппировать угрозы в строки по приоритету. */
export function threatLines(threats: RoomThreat[] | undefined): Line[] {
  const out: Line[] = [];
  for (const L of LINES) {
    const ts = (threats ?? []).filter((t) => L.kinds.includes(t.kind));
    if (!ts.length) continue;
    const seen = new Set<string>();
    const pick = (src: 'log' | 'ref') => ts.filter((t) => t.source === src).flatMap((t) => t.mobs).filter((m) => !seen.has(m.name) && (seen.add(m.name), true));
    const log = pick('log');
    const ref = pick('ref');
    const kinds = [...new Set(ts.map((t) => t.kind))];
    out.push({ icon: L.icon, title: L.title(kinds), kinds, log, ref });
  }
  return out;
}

/** 12к / 1,5к — тысячи коротко (суффикс по языку). */
export const fmtK = (n: number) => (n >= 10_000 ? t('num.k', { v: Math.round(n / 1000) }) : n >= 1000 ? t('num.k', { v: fmtDec(n / 1000, 1) }) : fmtNum(Math.round(n)));

function MobName({ m, kind, fromRef }: { m: ThreatMob; kind: ThreatKind[]; fromRef?: boolean }) {
  const amount = !fromRef && m.amount != null
    ? kind.includes('neut') ? ` ${fmtK(m.amount)} ${t('th.gj')}` : kind.includes('dps') ? ` ${fmtK(m.amount)}` : kind.includes('scram') && m.amount > 1 ? ` ×${m.amount}` : ''
    : '';
  return (
    <span className={`th-mob${fromRef ? ' ref' : ''}`} title={fromRef ? t('th.ref_title', { name: m.name }) : m.name}>
      {fromRef && <i className="th-i">ⓘ</i>}{m.name}{m.count && m.count > 1 ? ` ×${m.count}` : ''}{amount && <span className="th-amt num">{amount}</span>}
    </span>
  );
}

/** «Возможны: скрам (…), сетка (…)» — врага ещё не видно, но в похожих комнатах он бывает. */
function MaybeLine({ threats }: { threats: RoomThreat[] }) {
  if (!threats.length) return null;
  const one = (x: RoomThreat, n: number) => `${threatLabel(x.kind)} (${x.mobs.slice(0, n).map((m) => m.name).join(', ')})`;
  return (
    <div className="th-line maybe" data-testid="th-maybe" title={`${t('th.maybe_title')}\n${threats.map((x) => one(x, 9)).join('\n')}`}>
      <span className="th-ic">?</span>
      <span className="th-maybe"><span className="th-t">{t('th.maybe')}:</span> {threats.slice(0, 3).map((x) => one(x, 1)).join(', ')}</span>
    </div>
  );
}

/** Компактный блок угроз: до `max` строк; без опасного (только урон) — не показывается. */
export function ThreatBlock({ threats, max = 4 }: { threats: RoomThreat[] | undefined; max?: number }) {
  const maybe = (threats ?? []).filter((x) => x.source === 'maybe');
  const lines = threatLines((threats ?? []).filter((x) => x.source !== 'maybe'));
  if (!maybe.length && !lines.some((l) => !l.kinds.includes('dps'))) return null;
  return (
    <div className="th-block">
      {lines.slice(0, max).map((l) => {
        const mobs = [...l.log.map((m) => ({ m, ref: false })), ...l.ref.map((m) => ({ m, ref: true }))];
        const shown = mobs.slice(0, 2);
        const more = mobs.length - shown.length;
        const total = l.kinds.includes('neut') && l.log.length > 1 ? l.log.reduce((a, m) => a + (m.amount ?? 0), 0) : null;
        return (
          <div key={l.title} className={`th-line k-${l.kinds[0]}${l.log.length ? '' : ' only-ref'}`}>
            <span className="th-ic">{l.icon}</span>
            <span className="th-t">{l.title}:</span>
            <span className="th-mobs">
              {shown.map((x, i) => <span key={x.m.name}>{i > 0 && ', '}<MobName m={x.m} kind={l.kinds} fromRef={x.ref} /></span>)}
              {more > 0 && <span className="muted"> +{more}</span>}
              {total != null && <span className="th-amt num"> · {t('th.total_gj', { v: fmtK(total) })}</span>}
            </span>
          </div>
        );
      })}
      <MaybeLine threats={maybe} />
    </div>
  );
}

/** Метки способностей моба: факты журнала (нейт ГДж, скрам) и по справочнику (ⓘ). */
export function MobAbilities({ e }: { e: Enemy }) {
  const facts: string[] = [];
  if (e.scrams) facts.push(t('th.fact.scram', { n: e.scrams }));
  if (e.neut_gj) facts.push(t('th.fact.neut', { v: fmtK(e.neut_gj) }));
  const ref = (e.abilities ?? []).filter((k) => !(k === 'scram' && e.scrams) && !(k === 'neut' && e.neut_gj));
  if (!facts.length && !ref.length) return <span className="muted">—</span>;
  return (
    <span className="th-abil">
      {facts.map((f) => <span key={f} className="th-tag log">{f}</span>)}
      {ref.map((k) => <span key={k} className="th-tag ref" title={t('th.by_ref')}>ⓘ {threatLabel(k)}</span>)}
    </span>
  );
}

/** Полный список мобов комнаты с их способностями (развёрнутая карточка оверлея). */
export function RoomMobs({ enemies }: { enemies: Enemy[] }) {
  if (!enemies.length) return <div className="th-full muted">{t('th.no_fight_yet')}</div>;
  const sorted = [...enemies].sort((a, b) => (b.dmg_in ?? 0) - (a.dmg_in ?? 0) || (b.neut_gj ?? 0) - (a.neut_gj ?? 0));
  const total = sorted.reduce((a, e) => a + (e.dmg_in ?? 0), 0);
  return (
    <div className="th-full" data-testid="room-mobs">
      <div className="th-row th-head"><span>{t('th.mob')}</span><span>{t('th.does')}</span><span className="th-dmg">{t('th.dmg_in')}</span></div>
      {sorted.map((e) => (
        <div key={e.name} className={`th-row${e.scrams ? ' scram' : ''}${e.neut_gj ? ' neut' : ''}`}>
          <span className="th-name" title={e.name}>{e.name}</span>
          <MobAbilities e={e} />
          <span className="num th-dmg" title={t('th.dmg_in_title')}>{e.dmg_in ? fmtK(e.dmg_in) : '—'}</span>
        </div>
      ))}
      {total > 0 && <div className="th-row th-total"><span>{t('th.room_total')}</span><span /><span className="num th-dmg">{fmtK(total)}</span></div>}
    </div>
  );
}
