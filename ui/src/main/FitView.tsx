// Фит корабля на входе в абисс (ассеты ESI): слоты списком, дроны, трюм, мутированные модули,
// кнопка «Копировать EFT» (формат для «Импорт из буфера» в игре).

import { useEffect, useState } from 'react';
import type { Fit, FitModule, FitQty } from '../types';
import { copyText, getCurrentFit, getFit } from '../api';
import { fmtTime } from '../format';
import { IconCheck } from '../icons';

/** Короткий идентификатор фита: «A3F2». */
export const fitShort = (hash: string) => hash.slice(0, 4).toUpperCase();

/** Подпись у забега: «Ishtar · фит A3F2». */
export function shipFitLabel(r: { ship_name: string | null; fit_hash?: string | null; fit_stale?: boolean }): string | null {
  if (!r.ship_name) return null;
  if (r.fit_hash) return `${r.ship_name} · фит ${fitShort(r.fit_hash)}`;
  return r.fit_stale ? `${r.ship_name} · фит ?` : r.ship_name;
}

const fmtAttr = (v: number) => v.toLocaleString('ru-RU', { maximumFractionDigits: Math.abs(v) >= 100 ? 0 : 2 });

/** Модули одной группы слотов: одинаковые подряд (без мутации) — «×N». */
function group(list: FitModule[]): { m: FitModule; n: number }[] {
  const out: { m: FitModule; n: number }[] = [];
  for (const m of list) {
    const last = out[out.length - 1];
    if (last && !m.mutated && !last.m.mutated && last.m.type_id === m.type_id && last.m.charge?.type_id === m.charge?.type_id) last.n++;
    else out.push({ m, n: 1 });
  }
  return out;
}

function ModuleLine({ m, n }: { m: FitModule; n: number }) {
  return (
    <div className={`fit-mod${m.mutated ? ' mut' : ''}`}>
      <span className="fm-name">
        {n > 1 && <span className="num fm-n">{n}×</span>}
        <span className="t" title={m.name}>{m.mutated ? m.mutated.source_name : m.name}</span>
        {m.mutated && <span className="mut-badge" title={`${m.name} · ${m.mutated.mutator_name}`}>мутирован</span>}
        {m.charge && <span className="fm-charge muted" title={m.charge.name}>{m.charge.name}</span>}
      </span>
      {m.mutated && m.mutated.attrs.length > 0 && (
        <span className="fm-attrs">
          {m.mutated.attrs.map(([k, v]) => <span key={k} className="attr">{k} <b className="num">{fmtAttr(v)}</b></span>)}
          <span className="muted mutator">{m.mutated.mutator_name}</span>
        </span>
      )}
    </div>
  );
}

function Slots({ title, list }: { title: string; list: FitModule[] }) {
  if (!list.length) return null;
  return (
    <div className="fit-group">
      <span className="lbl">{title} · {list.length}</span>
      {group(list).map(({ m, n }, i) => <ModuleLine key={i} m={m} n={n} />)}
    </div>
  );
}

function Qty({ title, list }: { title: string; list: FitQty[] }) {
  if (!list.length) return null;
  return (
    <div className="fit-group">
      <span className="lbl">{title}</span>
      {list.map((d) => (
        <div className="fit-mod" key={d.type_id}><span className="fm-name"><span className="t">{d.name}</span><span className="num muted fm-q">×{d.qty.toLocaleString('ru-RU')}</span></span></div>
      ))}
    </div>
  );
}

export function FitView({ fit }: { fit: Fit }) {
  return (
    <div className="fit-view">
      <div className="fit-col">
        <Slots title="Верхние" list={fit.high} />
        <Slots title="Средние" list={fit.med} />
        <Slots title="Нижние" list={fit.low} />
        <Slots title="Риги" list={fit.rig} />
        <Slots title="Подсистемы" list={fit.subsystem} />
      </div>
      <div className="fit-col">
        <Qty title="Дроны" list={fit.drones} />
        <Qty title="В трюме · заряды и расходники" list={fit.cargo_summary} />
      </div>
    </div>
  );
}

export function CopyEft({ fit }: { fit: Fit }) {
  const [done, setDone] = useState(false);
  useEffect(() => { if (!done) return; const t = setTimeout(() => setDone(false), 1600); return () => clearTimeout(t); }, [done]);
  return (
    <button className="btn sm" onClick={() => copyText(fit.eft).then(() => setDone(true)).catch(console.error)} title="Формат EFT — в игре: Фиттинг → Импорт из буфера">
      {done ? <><IconCheck size={14} /> Скопировано</> : 'Копировать EFT'}
    </button>
  );
}

/** Блок «Фит»: по хэшу (забег) или текущий фит персонажа. */
export function FitPanel({ hash, charId, stale, title = 'Фит' }: { hash?: string | null; charId?: number; stale?: boolean; title?: string }) {
  const [fit, setFit] = useState<Fit | null | undefined>(undefined);
  useEffect(() => {
    let off = false;
    setFit(undefined);
    const p = hash ? getFit(hash) : charId != null ? getCurrentFit(charId) : Promise.resolve(null);
    p.then((f) => !off && setFit(f)).catch(() => !off && setFit(null));
    return () => { off = true; };
  }, [hash, charId]);
  if (fit === undefined) return <div className="fit-panel"><span className="muted">Фит загружается…</span></div>;
  if (!fit) {
    return (
      <div className="fit-panel">
        <span className="muted">{stale ? 'Фит ещё не снят — появится после следующей синхронизации ассетов ESI (до часа).' : 'Фит неизвестен — нужен ESI с доступом к ассетам и кораблю.'}</span>
      </div>
    );
  }
  return (
    <div className="fit-panel">
      <div className="fit-head">
        <b>{title}</b>
        <span className="fit-id num">{fit.ship_name} · {fitShort(fit.fit_hash)}</span>
        <span className="muted">по ассетам на {fmtTime(fit.taken_at)}{stale ? ' · уточнится после синхронизации' : ''}{!hash ? ' · текущий' : ''}</span>
        <span className="spacer" />
        <CopyEft fit={fit} />
      </div>
      <FitView fit={fit} />
    </div>
  );
}
