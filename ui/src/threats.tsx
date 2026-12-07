// «Кто что делает» в комнате: угрозы из журнала (факт) и по справочнику (ⓘ, курсив).
import type { Enemy, RoomThreat, ThreatKind, ThreatMob } from './types';
import { fmtNum } from './format';

export const THREAT_LABEL: Record<ThreatKind, string> = {
  scram: 'скрам', web: 'сетка', neut: 'нейт', ecm: 'ECM', damp: 'дамп', td: 'дизраптор', paint: 'пейнтер', rep: 'чинят своих', dps: 'урон',
};

/** Строки блока: ECM, дампы и дизрапторы — одной строкой. */
const LINES: { kinds: ThreatKind[]; icon: string; title: (k: ThreatKind[]) => string }[] = [
  { kinds: ['scram'], icon: '🔒', title: () => 'скрам' },
  { kinds: ['web'], icon: '🕸', title: () => 'сетка' },
  { kinds: ['neut'], icon: '⚡', title: () => 'нейтрят' },
  { kinds: ['ecm', 'damp', 'td'], icon: '📡', title: (k) => k.map((x) => (x === 'ecm' ? 'ECM' : x === 'damp' ? 'дампы' : 'дизрапторы')).join(', ') },
  { kinds: ['paint'], icon: '🎯', title: () => 'пейнтер' },
  { kinds: ['rep'], icon: '✚', title: () => 'чинят своих' },
  { kinds: ['dps'], icon: '💥', title: () => 'бьют сильнее всех' },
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

const fmtK = (n: number) => (n >= 10_000 ? `${Math.round(n / 1000)}к` : n >= 1000 ? `${(n / 1000).toFixed(1).replace('.', ',')}к` : fmtNum(Math.round(n)));

function MobName({ m, kind, fromRef }: { m: ThreatMob; kind: ThreatKind[]; fromRef?: boolean }) {
  const amount = !fromRef && m.amount != null
    ? kind.includes('neut') ? ` ${fmtK(m.amount)} ГДж` : kind.includes('dps') ? ` ${fmtK(m.amount)}` : kind.includes('scram') && m.amount > 1 ? ` ×${m.amount}` : ''
    : '';
  return (
    <span className={`th-mob${fromRef ? ' ref' : ''}`} title={fromRef ? `${m.name} — по справочнику (в журнал не пишется или ещё не было)` : m.name}>
      {fromRef && <i className="th-i">ⓘ</i>}{m.name}{m.count && m.count > 1 ? ` ×${m.count}` : ''}{amount && <span className="th-amt num">{amount}</span>}
    </span>
  );
}

/** Компактный блок угроз: до `max` строк; без опасного (только урон) — не показывается. */
export function ThreatBlock({ threats, max = 4 }: { threats: RoomThreat[] | undefined; max?: number }) {
  const lines = threatLines(threats);
  if (!lines.some((l) => !l.kinds.includes('dps'))) return null;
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
              {total != null && <span className="th-amt num"> · всего {fmtK(total)} ГДж</span>}
            </span>
          </div>
        );
      })}
    </div>
  );
}

/** Метки способностей моба: факты журнала (нейт ГДж, скрам) и по справочнику (ⓘ). */
export function MobAbilities({ e }: { e: Enemy }) {
  const facts: string[] = [];
  if (e.scrams) facts.push(`скрам ×${e.scrams}`);
  if (e.neut_gj) facts.push(`нейт ${fmtK(e.neut_gj)} ГДж`);
  const ref = (e.abilities ?? []).filter((k) => !(k === 'scram' && e.scrams) && !(k === 'neut' && e.neut_gj));
  if (!facts.length && !ref.length) return <span className="muted">—</span>;
  return (
    <span className="th-abil">
      {facts.map((f) => <span key={f} className="th-tag log">{f}</span>)}
      {ref.map((k) => <span key={k} className="th-tag ref" title="по справочнику">ⓘ {THREAT_LABEL[k]}</span>)}
    </span>
  );
}

/** Полный список мобов комнаты с их способностями (развёрнутая карточка оверлея). */
export function RoomMobs({ enemies }: { enemies: Enemy[] }) {
  if (!enemies.length) return <div className="th-full muted">Боя ещё не было</div>;
  const sorted = [...enemies].sort((a, b) => (b.dmg_in ?? 0) - (a.dmg_in ?? 0) || (b.neut_gj ?? 0) - (a.neut_gj ?? 0));
  const total = sorted.reduce((a, e) => a + (e.dmg_in ?? 0), 0);
  return (
    <div className="th-full" data-testid="room-mobs">
      <div className="th-row th-head"><span>Моб</span><span>что делает</span><span className="th-dmg">урон по нам</span></div>
      {sorted.map((e) => (
        <div key={e.name} className={`th-row${e.scrams ? ' scram' : ''}${e.neut_gj ? ' neut' : ''}`}>
          <span className="th-name" title={e.name}>{e.name}</span>
          <MobAbilities e={e} />
          <span className="num th-dmg" title="Урон по нам в этой комнате (журнал)">{e.dmg_in ? fmtK(e.dmg_in) : '—'}</span>
        </div>
      ))}
      {total > 0 && <div className="th-row th-total"><span>всего за комнату</span><span /><span className="num th-dmg">{fmtK(total)}</span></div>}
    </div>
  );
}
