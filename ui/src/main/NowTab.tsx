// «Сейчас» — экран между забегами: «Готов к заходу?» по каждому персонажу, разбор последнего забега,
// итог за сегодня. Идущий забег — одной строкой (подробности — в оверлее).
import { useEffect, useState, type ReactNode } from 'react';
import type { CharLive, EsiCharacter, LiveRun, Readiness, RunSummary, Snapshot } from '../types';
import { esiCharacters, esiNeedsLogin, getSettings, patchSettings, pickLogsDir, setCharHidden, setLogsDir, subscribeEsi } from '../api';
import { StatusChip, TierChip, WeatherChip } from '../common';
import { fmtAgo, fmtDur, fmtIsk, fmtIskSigned, fmtNum, fmtShort, fmtTime } from '../format';
import { rich, t } from '../i18n';
import { supplyGroupLabel } from '../rust';
import { IconAlert, IconAnchor, IconCheck, IconFolder, IconOverlay, IconWallet } from '../icons';
import { PageHead } from './MainWindow';
import { FitPanel, fitShort, shipFitLabel } from './FitView';
import { dayCaption, dayCaptionTip, Popover, RunLootLine, TodayBreakdown } from '../loot';
import { EsiConnectCard } from './EsiConnectCard';
import { threatLines } from '../threats';
import { fmtAvg, kindLabel, MIN_SUPPLY_RUNS, supplyText, supplyTitle } from '../supplies';

export default function NowTab({ snap, onSettings }: { snap: Snapshot | null; onSettings: () => void }) {
  const [esi, setEsi] = useState<EsiCharacter[] | null>(null);
  const [first, setFirst] = useState(false);
  const [hidden, setHidden] = useState<number[]>([]);
  useEffect(() => {
    esiCharacters().then(setEsi).catch(() => setEsi([]));
    getSettings().then((s) => { setFirst(!!s.first_run); setHidden(s.hidden_chars ?? []); }).catch(() => {});
    return subscribeEsi(setEsi);
  }, []);
  if (!snap) return <div className="loading">{t('common.loading')}</div>;
  const live = snap.chars.filter((c) => c.run);
  const allIdle = snap.chars.filter((c) => !c.run);
  // скрытые вручную лишние окна — внизу одной строкой; вошедший в абисс сам снова показывается
  const idle = allIdle.filter((c) => !hidden.includes(c.char_id));
  const hiddenIdle = allIdle.filter((c) => hidden.includes(c.char_id));
  const hide = (id: number, on: boolean) => setCharHidden(id, on).then(setHidden).catch(() => {});
  const td = snap.today;
  // разбор — самый свежий завершённый забег
  const last = snap.chars.map((c) => c.last_run).filter((r): r is RunSummary => !!r)
    .sort((a, b) => (b.ended_at ?? b.started_at).localeCompare(a.ended_at ?? a.started_at))[0];
  return (
    <div className="page">
      <PageHead
        title={t('nav.now')}
        sub={live.length ? t('now.in_abyss_n', { n: live.length }) : t('now.between')}
        right={<span className="clock num">{fmtTime(snap.now)}</span>}
      />
      {first
        ? <FirstRunCard snap={snap} esi={esi} onSettings={onSettings} onDone={() => { setFirst(false); patchSettings({ first_run: false }).catch(() => {}); }} />
        : <EsiConnectCard onSettings={onSettings} />}
      {!first && !snap.logs_ok && (
        <div className="banner warn">
          <IconAlert size={18} />
          <div>{rich('now.nologs', { path: <code>Documents\EVE\logs</code> })}</div>
          <button className="btn" onClick={onSettings}>{t('common.settings')}</button>
        </div>
      )}
      {live.map((c) => <InAbyssRow key={c.char_id} c={c} />)}
      {(idle.length > 0 || hiddenIdle.length > 0) && (
        <section className="section">
          <h2>{t('now.ready')}</h2>
          <div className="ready-grid">
            {idle.map((c) => <ReadyCard key={c.char_id} c={c} esi={esi} onHide={idle.length > 1 ? () => hide(c.char_id, true) : undefined} />)}
          </div>
          {hiddenIdle.length > 0 && (
            <div className="muted small hidden-chars" data-testid="hidden-chars">
              {t('now.hidden')}{' '}
              {hiddenIdle.map((c, i) => (
                <span key={c.char_id}>{i > 0 && ', '}{c.name} <button className="link" onClick={() => hide(c.char_id, false)}>{t('now.show')}</button></span>
              ))}
            </div>
          )}
        </section>
      )}
      {last && <LastRunReview run={last} snap={snap} />}
      <section className="section">
        <h2>{t('now.today')}</h2>
        <div className="kpis today5">
          <Kpi label={t('now.k_runs')} value={String(td.runs)} sub={t('now.k_completed', { n: td.completed })} />
          <Kpi label={t('now.k_avg')} value={fmtShort(td.avg_s)} />
          <Kpi label={t('now.k_total')} value={fmtDur(td.total_s)} sub={td.best_s != null ? t('now.k_best', { v: fmtShort(td.best_s) }) : undefined} />
          <div className={`kpi isk-today${td.isk_net != null ? (td.isk_net >= 0 ? ' pos' : ' neg') : ''}`}>
            <span className="kpi-label">{t('now.k_isk')}</span>
            {td.isk_net != null ? (
              <span className="kpi-value num">
                <Popover label={fmtIskSigned(td.isk_net)} align="right"><TodayBreakdown t={td} sync={snap.esi_sync} now={snap.now} /></Popover>
              </span>
            ) : <span className="kpi-value num">—</span>}
            <span className="kpi-sub" data-testid="now-day-cap" title={td.isk_net != null ? dayCaptionTip(td) : undefined}>{td.isk_net != null ? dayCaption(td) ?? t('now.k_isk_sub') : t('now.k_isk_none')}</span>
          </div>
          <div className={`kpi iskh${td.isk_per_hour != null ? (td.isk_per_hour >= 0 ? ' pos' : ' neg') : ''}`} data-testid="today-iskh">
            <span className="kpi-label">{t('stats.iskh')}</span>
            <span className="kpi-value num">{td.isk_per_hour != null ? fmtIsk(td.isk_per_hour) : '—'}</span>
            <span className="kpi-sub">{td.isk_per_hour != null ? t('now.k_iskh_sub') : t('now.k_iskh_none')}</span>
          </div>
        </div>
      </section>
    </div>
  );
}

export function Kpi({ label, value, sub, sub2, accent, tone, title }: { label: string; value: string; sub?: string; sub2?: string; accent?: boolean; tone?: 'pos' | 'neg'; title?: string }) {
  return (
    <div className={`kpi${accent ? ' accent' : ''}${tone ? ` ${tone}` : ''}`} title={title}>
      <span className="kpi-label">{label}</span>
      <span className="kpi-value num">{value}</span>
      {sub && <span className="kpi-sub">{sub}</span>}
      {sub2 && <span className="kpi-sub faint">{sub2}</span>}
    </div>
  );
}

/** Персонаж в абиссе — коротко; всё нужное в забеге — в оверлее. */
function InAbyssRow({ c }: { c: CharLive }) {
  const run = c.run!;
  return (
    <div className={`card inabyss v-${run.verdict}`} data-testid="in-abyss">
      <i className="pulse-dot" />
      <b>{c.name}</b>
      <span>{rich('now.in_abyss_room', { room: `${run.room}/${run.rooms_total}` }, { n: (c) => <b className="num">{c}</b> })}{run.spawn ? <> · {run.spawn}</> : null}</span>
      <RoomTime run={run} />
      <span className="muted num">{t('now.left', { v: fmtDur(run.left_s) })}</span>
      <span className="spacer" />
      <span className="muted">{t('now.see_overlay')}</span>
    </div>
  );
}

/** «3:53 из ~5:02» — по обычной длительности комнаты; затянулась — «5:40 · дольше обычного на 0:38». */
export function RoomTime({ run }: { run: LiveRun }) {
  const avg = run.room_avg_s ?? null;
  const slow = avg != null && run.room_elapsed_s > avg;
  return (
    <span className={`num room-t${slow ? ' slow' : ' muted'}`} data-testid="room-t">
      {fmtShort(run.room_elapsed_s)}{avg != null && (slow ? <> · {t('room.slower', { v: fmtShort(run.room_elapsed_s - avg) })}</> : <> {t('room.of', { v: fmtShort(avg) })}</>)}
    </span>
  );
}

type Mark = 'ok' | 'bad' | 'warn' | 'info';
function Check({ mark, children, testid }: { mark: Mark; children: ReactNode; testid?: string }) {
  const icon = mark === 'ok' ? '✓' : mark === 'bad' ? '✗' : mark === 'warn' ? '⚠' : '·';
  return (
    <li className={`chk ${mark}`} data-testid={testid}>
      <i className="chk-i">{icon}</i>
      <div className="chk-body">{children}</div>
    </li>
  );
}

function esiOf(esi: EsiCharacter[] | null, id: number): 'ok' | 'expired' | 'none' | null {
  if (!esi) return null;
  const e = esi.find((x) => x.char_id === id);
  if (!e) return 'none';
  return e.error ? 'expired' : 'ok';
}

const srcText = (src: 'copy' | 'esi' | null | undefined, at?: string | null) =>
  src === 'copy' ? t('now.src_copy') : src === 'esi' ? t('now.src_esi', { t: fmtTime(at) }) : '';

/** «Готов к заходу?»: трюм скопирован, филамент, EVE API, фит, хватит ли зарядов. */
function ReadyCard({ c, esi, onHide }: { c: CharLive; esi: EsiCharacter[] | null; onHide?: () => void }) {
  const r: Readiness | null | undefined = c.ready;
  const [fitOpen, setFitOpen] = useState(false);
  const api = esiOf(esi, c.char_id);
  const lr = c.last_run;
  const shorts = r?.supplies.filter((s) => s.status === 'short') ?? [];
  return (
    <section className="card ready" data-testid="ready">
      <header>
        <IconAnchor size={15} />
        <h3>{c.name}</h3>
        <span className="muted">{c.system ?? '—'}</span>
        {onHide && <button className="btn ghost small hide-char" data-testid="hide-char" onClick={onHide} title={t('ov.hide_char')}>{t('now.hide')}</button>}
      </header>
      <ul className="checklist">
        {/* трюм */}
        {r?.cargo_ok
          ? <Check mark="ok" testid="chk-cargo">{rich('now.cargo_ok', { t: fmtTime(r.cargo_copy_at) })}</Check>
          : <Check mark="bad" testid="chk-cargo">
              {r?.cargo_copy_at && lr ? t('now.cargo_stale') : t('now.cargo_never')}
              <span className="sub">{rich('now.cargo_how')}</span>
            </Check>}
        {/* филамент */}
        {r?.filament
          ? <Check mark={r.filament_qty === 0 ? 'bad' : 'ok'} testid="chk-filament">
              {rich('now.filament', { f: r.filament })}
              {r.filament_qty != null && <span className="sub">{r.filament_qty === 0 ? t('now.fil_none') : t('now.pcs', { v: fmtNum(r.filament_qty) })} {srcText(r.filament_src, r.filament_at)}{r.filament_src === 'esi' ? t('now.fil_esi') : ''}</span>}
            </Check>
          : <Check mark="bad" testid="chk-filament">{t('now.fil_unset')} <span className="sub">{t('now.fil_unset_sub')}</span></Check>}
        {/* EVE API */}
        {api === 'ok' && <Check mark="ok" testid="chk-esi">{t('now.esi_ok')}</Check>}
        {(api === 'none' || api === 'expired') && (
          <Check mark="bad" testid="chk-esi">{api === 'expired' ? t('now.esi_expired') : t('now.esi_none')} <span className="sub">{t('now.esi_sub')}</span></Check>
        )}
        {/* фит */}
        {r?.ship_name ? (
          <Check mark="info" testid="chk-fit">
            <button className="link-btn inline" onClick={() => setFitOpen(!fitOpen)} title={t('fit.last_run')}>
              {r.ship_name} · {t('fit.fit_h', { h: r.fit_hash ? fitShort(r.fit_hash) : '?' })} {fitOpen ? '▾' : '▸'}
            </button>
          </Check>
        ) : <Check mark="info" testid="chk-fit"><span className="muted">{t('now.fit_later')}</span></Check>}
        {/* заряды */}
        {r && <SupplyCheckLine r={r} shorts={shorts} />}
      </ul>
      {fitOpen && r?.ship_name && <FitPanel hash={r.fit_hash} charId={r.fit_hash ? undefined : c.char_id} stale={!r.fit_hash} title={t('fit.last_run')} />}
    </section>
  );
}

function SupplyCheckLine({ r, shorts }: { r: Readiness; shorts: Readiness['supplies'] }) {
  const [open, setOpen] = useState(false);
  const known = r.supplies.filter((s) => s.status !== 'few');
  const diag = <SupplyDiag r={r} />;
  if (r.supply_runs < MIN_SUPPLY_RUNS) {
    return (
      <Check mark="info" testid="chk-supply">
        {t('now.sup_few')} <span className="num">({r.supply_runs}/{MIN_SUPPLY_RUNS})</span>
        <span className="sub">{t('now.sup_few_sub', { n: MIN_SUPPLY_RUNS })}</span>
        {diag}
      </Check>
    );
  }
  const head = shorts.length
    ? shorts.map((s) => <div key={s.type_id} className="supply-warn" title={supplyTitle(s)} data-testid="supply-warn">{supplyText(s)}</div>)
    : known.some((s) => s.status === 'unknown')
      ? <>{t('now.sup_unknown')} <span className="sub">{t('now.sup_unknown_sub')}</span></>
      : <>{t('now.sup_ok')} <span className="sub">{srcText(r.supply_src, r.supply_at)}</span></>;
  return (
    <Check mark={shorts.length ? 'warn' : known.some((s) => s.status === 'unknown') ? 'info' : 'ok'} testid="chk-supply">
      {head}
      {shorts.length > 0 && <span className="sub">{srcText(r.supply_src, r.supply_at)}</span>}
      {diag}
      <button className="link-btn" onClick={() => setOpen(!open)}>{open ? t('common.hide') : t('now.sup_all', { n: r.supplies.length })}</button>
      {open && (
        <div className="supply-table">
          <div className="st-head"><span>{t('now.st_item')}</span><span className="r">{t('now.st_have')}</span><span className="r">{t('now.st_need')}</span><span className="r">{t('now.st_avgmax')}</span></div>
          {r.supplies.map((s) => (
            <div key={s.type_id} className={`st-row s-${s.status}`} title={supplyTitle(s)}>
              <span className="t">{s.name} <span className="muted">· {kindLabel(s.kind)}</span></span>
              <span className="r num">{s.have != null ? fmtNum(s.have) : '?'}{s.loaded ? <span className="muted"> +{fmtNum(s.loaded)}</span> : null}</span>
              <span className="r num">{fmtNum(s.need)}</span>
              <span className="r num muted">{fmtAvg(s.avg)} / {fmtNum(s.max)}</span>
            </div>
          ))}
        </div>
      )}
    </Check>
  );
}

/** Диагностика: по какой группе считается расход и сколько забегов с копиями учтено. */
function SupplyDiag({ r }: { r: Readiness }) {
  const n = r.supply_runs;
  return (
    <span className="sub supply-diag" data-testid="supply-diag">
      {t('now.diag', { n })}
      {r.supply_group_label ? <> ({supplyGroupLabel(r.supply_group, r.supply_group_label)})</> : null}
      {r.runs_7d != null && <> · {t('now.diag_7d', { a: r.copy_runs_7d ?? 0, b: r.runs_7d })}</>}
    </span>
  );
}

/** Разбор последнего забега: итог, время по комнатам, кто скрамил/нейтил, расход, фит. */
function LastRunReview({ run, snap }: { run: RunSummary; snap: Snapshot }) {
  const [fitOpen, setFitOpen] = useState(false);
  const maxRoom = Math.max(...run.rooms.map((r) => r.duration_s), 1);
  return (
    <section className="section">
      <h2>{t('now.last_run')}</h2>
      <div className="card review" data-testid="last-run">
        <header className="review-head">
          <b>{run.char_name}</b>
          <span className="muted">{fmtTime(run.started_at)} · {fmtAgo(run.ended_at ?? run.started_at, snap.now)}</span>
          <b className="num review-dur">{fmtShort(run.duration_s)}</b>
          <StatusChip status={run.status} />
          <TierChip tier={run.tier} source={run.tier_source} weather={run.weather} filament={run.filament} short />
          <WeatherChip weather={run.weather} level={run.weather_level} />
          <span className="spacer" />
          {shipFitLabel(run) && (
            <button className="link-btn" onClick={() => setFitOpen(!fitOpen)} title={t('fit.run')}>{shipFitLabel(run)} {fitOpen ? '▾' : '▸'}</button>
          )}
        </header>
        <RunLootLine l={run.loot} sync={snap.esi_sync} now={snap.now} />
        <div className="review-rooms">
          {run.rooms.map((room) => {
            const lines = threatLines(room.threats).filter((l) => !l.kinds.includes('dps') || l.log.length);
            return (
              <div key={room.idx} className="rv-room" data-testid="review-room">
                <span className="rv-n">{t('ov.room')} {room.idx}</span>
                <div className="rv-bar"><div className={`rv-fill r${room.idx}`} style={{ width: `${(room.duration_s / maxRoom) * 100}%` }}><span>{room.spawn}</span></div></div>
                <b className="num rv-t">{fmtShort(room.duration_s)}</b>
                <div className="rv-threats">
                  {lines.length ? lines.map((l) => (
                    <span key={l.title} className={`rv-th k-${l.kinds[0]}`}>
                      {l.icon} {l.title}: {l.log.slice(0, 2).map((m) => m.name + (m.amount != null && l.kinds.includes('neut') ? ` ${fmtNum(m.amount)} ${t('th.gj')}` : m.amount != null && l.kinds.includes('scram') && m.amount > 1 ? ` ×${m.amount}` : m.amount != null && l.kinds.includes('dps') ? ` ${fmtNum(m.amount)}` : '')).join(', ')}
                    </span>
                  )) : <span className="muted">{t('now.no_threats')}</span>}
                </div>
              </div>
            );
          })}
        </div>
        {(run.consumables?.length ?? 0) > 0 && (
          <div className="review-use" data-testid="review-use">
            <span className="lbl">{t('now.use')}</span>
            {run.consumables!.map((x) => <span key={x.type_id} className="use-chip">{x.name} <b className="num">{fmtNum(x.qty)}</b></span>)}
          </div>
        )}
        {fitOpen && <FitPanel hash={run.fit_hash} charId={run.fit_hash ? undefined : run.char_id} stale={run.fit_stale} title={t('fit.run')} />}
      </div>
    </section>
  );
}

/** Самый первый запуск: логи найдены?, подключить EVE, как пользоваться оверлеем. Скрывается кнопкой «Понятно». */
function FirstRunCard({ snap, esi, onSettings, onDone }: { snap: Snapshot; esi: EsiCharacter[] | null; onSettings: () => void; onDone: () => void }) {
  const [busy, setBusy] = useState(false);
  const pick = async () => {
    setBusy(true);
    try {
      const p = await pickLogsDir();
      if (p) await setLogsDir(p);
    } finally {
      setBusy(false);
    }
  };
  const needEsi = esi != null && esiNeedsLogin(esi);
  return (
    <section className="card first-run" data-testid="first-run">
      <h3>{t('first.title')}</h3>
      <div className={`fr-step ${snap.logs_ok ? 'ok' : 'bad'}`} data-testid="first-logs">
        <span className="fr-ico">{snap.logs_ok ? <IconCheck size={16} /> : <IconFolder size={16} />}</span>
        <div className="fr-text">
          {snap.logs_ok
            ? <>{t('first.logs_ok')} <code data-raw>{snap.logs_dir ?? 'Documents\\EVE\\logs'}</code></>
            : t('first.logs_bad')}
        </div>
        <button className={`btn sm${snap.logs_ok ? ' ghost' : ' primary'}`} onClick={pick} disabled={busy} data-testid="first-pick">
          <IconFolder size={13} />{t('first.pick')}
        </button>
      </div>
      {needEsi && (
        <div className="fr-step" data-testid="first-esi">
          <span className="fr-ico"><IconWallet size={16} /></span>
          <div className="fr-text">{t('first.esi')}</div>
        </div>
      )}
      {needEsi && <EsiConnectCard onSettings={onSettings} />}
      <div className="fr-step" data-testid="first-overlay">
        <span className="fr-ico"><IconOverlay size={16} /></span>
        <div className="fr-text">{rich('first.overlay')}<br /><span className="muted">{t('first.tray')}</span></div>
      </div>
      <div className="fr-foot">
        <button className="btn primary" onClick={onDone} data-testid="first-ok">{t('first.ok')}</button>
      </div>
    </section>
  );
}
