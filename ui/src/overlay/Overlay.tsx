import { useEffect, useRef, useState, type MouseEvent } from 'react';
import type { Ask, CargoOutcome, CharLive, CurrentFilament, Enemy, LiveRun, RoomThreat, Snapshot } from '../types';
import { esiCharacters, esiNeedsLogin, getSettings, isTauri, nextRoom, openMain, setClickThrough, setCurrentFilament, setGroupSplit, setOverlayVisible, setRunShare, subscribeCargo, subscribeEsi } from '../api';
import { FilamentGrid, TierChip, useSnapshot, WeatherChip } from '../common';
import { fmtAgo, fmtDur, fmtIsk, fmtIskSigned, fmtShort, fmtTime, parseLocal, plural } from '../format';
import { supplyText, supplyTitle } from '../supplies';
import { dayCaption, TodayBreakdown } from '../loot';
import { RoomMobs, ThreatBlock } from '../threats';
import { IconAlert, IconAnchor, IconExpand, IconLayers, IconPointer, IconPointerOff, IconSkip, IconX } from '../icons';
import '../styles/overlay.css';

/** Сколько секунд после входа показывать быстрый выбор филамента. */
const PICK_WINDOW_S = 60;
const WEATHER_SHORT: Record<string, string> = { Electrical: 'Эл', Dark: 'Тьма', Firestorm: 'Огонь', Exotic: 'Экз', Gamma: 'Гам' };

/** Перетаскивание окна за любое «пустое» место карточки; двойной клик — главное окно. */
async function onCardMouseDown(e: MouseEvent) {
  if (e.button !== 0) return;
  const t = e.target as HTMLElement;
  if (t.closest('button, input, a, [data-nodrag]')) return;
  if (e.detail === 2) { openMain(); return; }
  if (!isTauri || t.hasAttribute('data-tauri-drag-region')) return; // Tauri сам начнёт drag
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  getCurrentWindow().startDragging().catch(() => {});
}

export default function Overlay() {
  const snap = useSnapshot();
  const [opacity, setOpacity] = useState(0.92);
  const [through, setThrough] = useState(false);
  const [cf, setCf] = useState<CurrentFilament | null>(null);
  const [menu, setMenu] = useState(false);
  const [cargoOn, setCargoOn] = useState(true);
  const [toast, setToast] = useState<CargoOutcome | null>(null);

  // копия трюма → короткое уведомление на 5 с
  useEffect(() => {
    let t: number | undefined;
    const un = subscribeCargo((o) => {
      setToast(o);
      window.clearTimeout(t);
      t = window.setTimeout(() => setToast(null), 5000);
    });
    return () => { un(); window.clearTimeout(t); };
  }, []);

  useEffect(() => {
    const load = () => getSettings().then((s) => { setOpacity(s.overlay_opacity); setCf(s.current_filament ?? null); setCargoOn(s.cargo_clipboard !== false); }).catch(() => {});
    load();
    // оверлей почти никогда не получает фокус, поэтому настройки перечитываем по таймеру —
    // ползунок в главном окне применяется в течение секунды
    const id = window.setInterval(load, 1000);
    window.addEventListener('focus', load);
    return () => { window.clearInterval(id); window.removeEventListener('focus', load); };
  }, []);

  // EVE API не подключён — маленькая строка-напоминание (список персонажей ESI хранится в памяти, опрос дешёвый)
  const [esiMissing, setEsiMissing] = useState(false);
  useEffect(() => {
    const load = () => esiCharacters().then((l) => setEsiMissing(esiNeedsLogin(l))).catch(() => {});
    load();
    const id = window.setInterval(load, 10_000);
    const un = subscribeEsi((l) => setEsiMissing(esiNeedsLogin(l)));
    return () => { window.clearInterval(id); un(); };
  }, []);

  // горячая клавиша Ctrl+Shift+A меняет режим на стороне Rust — синхронизируем кнопку
  useEffect(() => {
    if (!isTauri) return;
    let un: (() => void) | undefined;
    import('@tauri-apps/api/event').then(({ listen }) =>
      listen<boolean>('click_through', (e) => setThrough(e.payload)).then((f) => (un = f)),
    );
    return () => un?.();
  }, []);

  // высота окна подстраивается под содержимое (несколько персонажей → карточка выше)
  const cardRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!isTauri || !cardRef.current) return;
    const el = cardRef.current;
    const ro = new ResizeObserver(async () => {
      const { getCurrentWindow, LogicalSize } = await import('@tauri-apps/api/window');
      const h = Math.ceil(el.getBoundingClientRect().height) + 24;
      getCurrentWindow().setSize(new LogicalSize(360, Math.min(Math.max(h, 120), 900))).catch(() => {});
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const pickFilament = (f: { tier: number; weather: string } | null, charId?: number) => {
    setCf(f);
    setMenu(false);
    setCurrentFilament(f, charId).catch(console.error);
  };

  const toggleThrough = () => {
    const v = !through;
    setThrough(v);
    setClickThrough(v).catch(() => setThrough(!v));
  };

  return (
    <div className="ov-stage">
      <div
        ref={cardRef}
        className={`ov-card${through ? ' through' : ''}`}
        data-tauri-drag-region
        onMouseDown={onCardMouseDown}
        style={{ ['--ov-alpha' as string]: String(opacity) }}
      >
        <header className="ov-head" data-tauri-drag-region>
          <span className="ov-brand" data-tauri-drag-region><i className="logo" />Abyss Helper</span>
          <div className="ov-actions">
            <button className={`ov-btn fil${menu ? ' on' : ''}${cf ? ' set' : ''}`} onClick={() => setMenu(!menu)}
              title={cf ? `Сейчас жгу: T${cf.tier} ${cf.weather} — сменить` : 'Какой филамент жгу (тир для прогноза)'}>
              {cf ? <span className="num">T{cf.tier}<small>{WEATHER_SHORT[cf.weather] ?? cf.weather}</small></span> : <IconLayers size={14} />}
            </button>
            <button className={`ov-btn${through ? ' on' : ''}`} onClick={toggleThrough} title={through ? 'Клики сквозь окно включены (Ctrl+Shift+A)' : 'Клики сквозь окно (Ctrl+Shift+A)'}>
              {through ? <IconPointerOff size={14} /> : <IconPointer size={14} />}
            </button>
            <button className="ov-btn" onClick={() => openMain()} title="Открыть главное окно">
              <IconExpand size={14} />
            </button>
            <button className="ov-btn close" onClick={() => setOverlayVisible(false)} title="Скрыть оверлей (вернуть: Ctrl+Shift+O или трей)">
              <IconX size={14} />
            </button>
          </div>
        </header>
        {menu && (
          <div className="ov-menu">
            <div className="ov-menu-head">Сейчас жгу <span className="muted">· для всех новых забегов</span></div>
            <FilamentGrid value={cf} onPick={(tier, weather) => pickFilament({ tier, weather })} onReset={cf ? () => pickFilament(null) : undefined} resetLabel="Сбросить — определять сам" />
          </div>
        )}
        {toast && <CargoToast o={toast} />}
        {esiMissing && (
          <button className="ov-esi" data-nodrag onClick={() => openMain('now')} title="Подключить персонажа к EVE API — профит, лут и фит">
            EVE API не подключён — <span>открыть</span>
          </button>
        )}
        {snap ? <OverlayBody snap={snap} onTier={() => setMenu(true)} onPick={pickFilament} cargoOn={cargoOn} /> : <div className="ov-empty">Загрузка…</div>}
      </div>
    </div>
  );
}

type PickFn = (f: { tier: number; weather: string } | null, charId?: number) => void;

/** Уведомление после копии трюма. */
function CargoToast({ o }: { o: CargoOutcome }) {
  let body;
  if (o.kind === 'run') {
    body = <>Лут забега: <b className={`num ${o.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>+{fmtIsk(o.isk_loot)}</b>{o.isk_burned > 0 && <span className="muted"> · филамент −{fmtIsk(o.isk_burned)} · итог {fmtIskSigned(o.isk_net)}</span>}</>;
  } else if (o.kind === 'no_before') {
    body = <>Трюм запомнен. <span className="muted">Копии до входа нет — лут забега посчитает ESI</span></>;
  } else if (o.kind === 'in_run') {
    body = <>Трюм запомнен <span className="muted">(во время забега)</span></>;
  } else {
    body = <>Запомнил трюм ✓ <span className="muted">— следующая копия после забега посчитает лут</span></>;
  }
  return <div className={`ov-toast k-${o.kind}`} data-tauri-drag-region>{body}</div>;
}

/** Подсказка про копию трюма (персонаж не в абиссе). */
function CargoHint({ c }: { c: CharLive }) {
  const st = c.cargo;
  if (!st) return null;
  if (st.need === 'after') return <div className="ov-hint warn">Скопируй трюм (<kbd>Ctrl+C</kbd>), чтобы посчитать лут забега</div>;
  if (st.need === 'before') return <div className="ov-hint">Перед заходом: <kbd>Ctrl+C</kbd> в трюме <span className="muted">(выделить всё → копировать)</span></div>;
  return st.last_copy_at ? <div className="ov-hint ok">✓ трюм запомнен {fmtTime(st.last_copy_at)}</div> : null;
}

function TodayFoot({ snap }: { snap: Snapshot }) {
  const t = snap.today;
  const [hover, setHover] = useState(false);
  const [pin, setPin] = useState(false);
  const open = hover || pin;
  return (
    <>
      <footer className="ov-foot" data-tauri-drag-region>
        Сегодня: <b>{t.runs}</b> {plural(t.runs, 'забег', 'забега', 'забегов')}
        {t.avg_s != null && <> · ср. <b className="num">{fmtShort(t.avg_s)}</b></>}
        {t.best_s != null && <> · лучший <b className="num">{fmtShort(t.best_s)}</b></>}
        {t.isk_net != null && (
          <> · <button className={`ov-isk nowrap${pin ? ' on' : ''}`} onClick={() => setPin(!pin)} onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}
            title="Откуда эта цифра — клик закрепляет">
            <b className={`num ${t.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>{fmtIskSigned(t.isk_net)}</b> ISK
          </button></>
        )}
        {t.isk_net != null && dayCaption(t) && <div className="ov-cap">{dayCaption(t)}</div>}
      </footer>
      {open && <div className="ov-tb"><TodayBreakdown t={t} sync={snap.esi_sync} now={snap.now} /></div>}
    </>
  );
}

function OverlayBody({ snap, onTier, onPick, cargoOn }: { snap: Snapshot; onTier: () => void; onPick: PickFn; cargoOn: boolean }) {
  if (!snap.logs_ok) {
    return (
      <div className="ov-warn" data-tauri-drag-region>
        <IconAlert size={16} />
        <div>
          <b>Логи не найдены</b>
          <span>Укажите папку в настройках</span>
        </div>
        <button className="ov-link" onClick={() => openMain()}>Открыть</button>
      </div>
    );
  }
  const live = snap.chars.filter((c) => c.run);
  const idle = snap.chars.filter((c) => !c.run);
  // свои окна в одном абиссе — одна карточка группы
  const blocks: CharLive[][] = [];
  live.forEach((c) => {
    const g = c.run!.group_id;
    const b = g ? blocks.find((x) => x[0].run!.group_id === g) : undefined;
    if (b) b.push(c); else blocks.push([c]);
  });
  return (
    <>
      <Asks asks={snap.asks ?? []} />
      {blocks.map((b) => b.length > 1
        ? <LiveBlock key={b[0].run!.group_id!} c={b[0]} run={mergeRuns(b)} members={b} onTier={onTier} onPick={onPick} />
        : <LiveBlock key={b[0].char_id} c={b[0]} run={b[0].run!} onTier={onTier} onPick={onPick} />)}
      {idle.length > 0 && (
        <div className="ov-idle">
          {idle.map((c) => <IdleRow key={c.char_id} c={c} now={snap.now} hint={cargoOn} />)}
        </div>
      )}
      {snap.chars.length === 0 && <div className="ov-empty">Нет активных персонажей</div>}
      <TodayFoot snap={snap} />
    </>
  );
}

/** Карточка группы: таймер — от первого входа, комната — самая дальняя, угрозы и мобы — по логам всех окон. */
function mergeRuns(b: CharLive[]): LiveRun {
  const runs = b.map((c) => c.run!);
  const lead = [...runs].sort((x, y) => y.room - x.room || y.elapsed_s - x.elapsed_s)[0];
  const first = [...runs].sort((x, y) => y.elapsed_s - x.elapsed_s)[0];
  const enemies = new Map<string, Enemy>();
  runs.filter((r) => r.room === lead.room).flatMap((r) => r.enemies).forEach((e) => {
    const x = enemies.get(e.name);
    if (!x) { enemies.set(e.name, { ...e }); return; }
    x.hits_in += e.hits_in; x.hits_out += e.hits_out;
    x.dmg_in = (x.dmg_in ?? 0) + (e.dmg_in ?? 0); x.dmg_out = (x.dmg_out ?? 0) + (e.dmg_out ?? 0);
    x.neut_gj = (x.neut_gj ?? 0) + (e.neut_gj ?? 0); x.scrams = (x.scrams ?? 0) + (e.scrams ?? 0);
  });
  const threats: RoomThreat[] = [];
  runs.filter((r) => r.room === lead.room).flatMap((r) => r.room_threats ?? []).forEach((t) => {
    const x = threats.find((y) => y.kind === t.kind && y.source === t.source);
    if (!x) { threats.push({ ...t, mobs: t.mobs.map((m) => ({ ...m })) }); return; }
    t.mobs.forEach((m) => {
      const y = x.mobs.find((z) => z.name === m.name);
      if (!y) x.mobs.push({ ...m });
      else if (m.amount != null) y.amount = (y.amount ?? 0) + m.amount;
    });
  });
  // факт из журнала любого окна главнее справочника
  const logged = (k: string, n: string) => threats.some((t) => t.kind === k && t.source === 'log' && t.mobs.some((m) => m.name === n));
  threats.forEach((t) => { if (t.source === 'ref') t.mobs = t.mobs.filter((m) => !logged(t.kind, m.name)); });
  return {
    ...lead,
    elapsed_s: first.elapsed_s, left_s: first.left_s, started_at: first.started_at,
    predicted_left_s: lead.predicted_left_s != null ? lead.predicted_left_s - (lead.left_s - first.left_s) : null,
    verdict: runs.some((r) => r.verdict === 'danger') ? 'danger' : runs.some((r) => r.verdict === 'tight') ? 'tight' : lead.verdict,
    dmg_in: runs.reduce((a, r) => a + r.dmg_in, 0), dmg_out: runs.reduce((a, r) => a + r.dmg_out, 0),
    enemies: [...enemies.values()].sort((x, y) => y.hits_in + y.hits_out - x.hits_in - x.hits_out),
    room_threats: threats.filter((t) => t.mobs.length),
  };
}

/** Вопросы после забега: делить ли лут группы своих окон, сколько человек делили лут. */
function Asks({ asks }: { asks: Ask[] }) {
  const [done, setDone] = useState<string[]>([]);
  const a = asks.find((x) => !done.includes(x.kind + x.key));
  if (!a) return null;
  const close = () => setDone([...done, a.kind + a.key]);
  if (a.kind === 'group_split') {
    return (
      <div className="ov-ask" data-nodrag>
        <div className="ov-ask-q">Забег группой (<b>{a.chars.join(' + ')}</b>): лут общий — делить поровну?</div>
        <div className="ov-ask-btns">
          <button className="ov-ask-btn main" onClick={() => { close(); setGroupSplit(a.key, 'split').catch(console.error); }}>Делить на {a.n}</button>
          <button className="ov-ask-btn" onClick={() => { close(); setGroupSplit(a.key, 'own').catch(console.error); }}>У каждого свой</button>
          <button className="ov-ask-x" onClick={close} title="Позже (можно выбрать в «Забегах»)"><IconX size={11} /></button>
        </div>
        <div className="ov-ask-note">запомню для этой связки персонажей</div>
      </div>
    );
  }
  const seen = a.others.length ? <>видны: <b>{a.others.join(', ')}</b></> : <>флот по ESI/чату</>;
  return (
    <div className="ov-ask" data-nodrag>
      <div className="ov-ask-q">Похоже, ты был в группе ({seen}). Сколько человек делили лут?</div>
      <div className="ov-ask-btns">
        {[1, 2, 3, 4].map((n) => (
          <button key={n} className={`ov-ask-btn num${n === 1 ? '' : ' main'}`} title={n === 1 ? 'Только я — лут весь мой' : `Ваша доля 1/${n}`}
            onClick={() => { close(); setRunShare(a.key, n).catch(console.error); }}>{n}</button>
        ))}
        <button className="ov-ask-x" onClick={close} title="Позже (можно поменять в «Забегах»)"><IconX size={11} /></button>
      </div>
    </div>
  );
}

/** План забега на шкале 20 минут: по сегменту на комнату (прошлые — фактически, текущая и следующие — по истории). */
function roomSegments(run: LiveRun) {
  const total = Math.max(1, run.rooms_total);
  const segs: { n: number; start: number; end: number; state: 'done' | 'cur' | 'next' }[] = [];
  let t = 0;
  for (let i = 0; i < total; i++) {
    const n = i + 1;
    if (n < run.room) {
      const start = run.room_starts_s[i] ?? t;
      const end = run.room_starts_s[i + 1] ?? start;
      segs.push({ n, start, end, state: 'done' });
      t = end;
    } else if (n === run.room) {
      const start = run.room_starts_s[i] ?? run.elapsed_s - run.room_elapsed_s;
      const plan = run.room_plan_s[0] ?? run.room_elapsed_s;
      const end = Math.max(run.elapsed_s, start + plan);
      segs.push({ n, start, end, state: 'cur' });
      t = end;
    } else {
      const d = run.room_plan_s[n - run.room] ?? 0;
      segs.push({ n, start: t, end: t + d, state: 'next' });
      t += d;
    }
  }
  return { segs };
}

function LiveBlock({ c, run, members, onTier, onPick }: { c: CharLive; run: LiveRun; members?: CharLive[]; onTier: () => void; onPick: PickFn }) {
  const left = run.left_s;
  const { segs } = roomSegments(run);
  const exitIn = run.exit_in_s;
  const margin = run.predicted_left_s;
  const verdictText = run.verdict === 'ok' ? 'успеваешь' : run.verdict === 'tight' ? 'впритык' : run.verdict === 'danger' ? 'не успеваешь' : '';
  const roomPlan = run.room_plan_s[0];
  const [mobsOpen, setMobsOpen] = useState(false);
  return (
    <section className={`ov-run v-${run.verdict}`}>
      <div className="ov-row ov-top">
        {members ? (
          <span className="ov-name" title={`Групповой забег: ${members.map((m) => m.name).join(' + ')} — таймер от первого входа, угрозы по логам всех окон`}>
            <i className="live" /><span className="ov-grp num">{members.length}×</span><span className="nm">{members.map((m) => m.name).join(' + ')}</span>
          </span>
        ) : <span className="ov-name"><i className="live" /><span className="nm">{c.name}</span></span>}
        <TierChip tier={run.tier} source={run.tier_source} weather={run.weather} filament={run.filament} short onClick={onTier} />
        <WeatherChip weather={run.weather} level={run.weather_level} short />
        <button className="ov-btn sm" onClick={() => (members ?? [c]).forEach((m) => nextRoom(m.char_id))} title="Следующая комната (ручная поправка)" disabled={run.room >= run.rooms_total}>
          <IconSkip size={12} />
        </button>
      </div>
      <div className="ov-row ov-main">
        <div className="ov-timer-box">
          <div className={`ov-timer num${left < 0 ? ' over' : ''}`}>{fmtDur(left)}</div>
          <span className="lbl">до закрытия абисса</span>
        </div>
        {exitIn != null && margin != null && run.verdict !== 'unknown' ? (
          <div className="ov-forecast" title="Прогноз по твоим прошлым забегам этого тира и спавна">
            <span className="lbl">выход по прогнозу через</span>
            <span className="ov-exit num">~{fmtShort(exitIn)}</span>
            <span className={`ov-margin v-${run.verdict}`}>
              <i className="dot" />{verdictText}{' · '}
              {margin >= 0 ? <>в запасе <b className="num">{fmtShort(margin)}</b></> : <>не хватит <b className="num">{fmtShort(-margin)}</b></>}
            </span>
          </div>
        ) : (
          <div className="ov-forecast"><span className="lbl">прогноз появится после первых забегов</span></div>
        )}
      </div>
      <div className="ov-plan" title="Комнаты абисса: пройденные закрашены, текущая заполняется относительно её обычной длительности">
        {segs.map((g) => {
          const w = g.end - g.start;
          const frac = g.state === 'done' ? 1 : g.state === 'next' ? 0 : w > 0 ? Math.min(1, (run.elapsed_s - g.start) / w) : 0;
          const over = g.state === 'cur' && roomPlan != null && run.room_elapsed_s > roomPlan;
          return (
            <div key={g.n} className={`seg s-${g.state}${over ? ' over' : ''}`}>
              <div className="seg-fill" style={{ width: `${frac * 100}%` }} />
              <span className="seg-n">{g.n}</span>
            </div>
          );
        })}
      </div>
      <div className={`ov-row ov-room click${mobsOpen ? ' open' : ''}`} data-nodrag role="button" tabIndex={0}
        onClick={() => setMobsOpen(!mobsOpen)} title={mobsOpen ? 'Свернуть список мобов' : 'Все мобы комнаты и что они делают'}>
        <span className="ov-room-txt">
          <i className="ov-chev">{mobsOpen ? '▾' : '▸'}</i>Комната <b>{run.room}/{run.rooms_total}</b>
          {run.spawn ? <> · <b>{run.spawn}</b></> : <span className="muted"> · ждём бой</span>}
        </span>
        <span className="num muted" title="Сколько ты в этой комнате / сколько она обычно занимает">
          {fmtShort(run.room_elapsed_s)}{roomPlan != null && <> из ~{fmtShort(roomPlan)}</>}
        </span>
      </div>
      {mobsOpen ? <RoomMobs enemies={run.enemies} /> : <ThreatBlock threats={run.room_threats} />}
      {members && (
        <div className="ov-members">
          {members.map((m) => (
            <span key={m.char_id} className="ov-member"><i className="dot" />{m.name}<span className="muted num"> · {fmtShort(m.run!.room_elapsed_s)} в к.{m.run!.room}</span></span>
          ))}
        </div>
      )}
      {(run.party?.others.length ?? 0) > 0 && (
        <div className="ov-party" title="Ремонт/чат флота с другими игроками — после забега спрошу, сколько человек делили лут">
          👥 в группе: <b>{run.party!.others.join(', ')}</b>
        </div>
      )}
      {run.elapsed_s < PICK_WINDOW_S && run.filament_choices.length > 0 && (
        <div className="ov-pick" title="Какой филамент сожгли? Клик — для этого забега и дальше">
          <span className="lbl">филамент?</span>
          {run.filament_choices.map((f) => (
            <button key={`${f.tier}${f.weather}`} className={`ov-pick-chip w-${f.weather.toLowerCase()}${f.current ? ' on' : ''}`}
              title={f.label} onClick={() => onPick({ tier: f.tier, weather: f.weather }, c.char_id)}>
              T{f.tier} {WEATHER_SHORT[f.weather] ?? f.weather}
            </button>
          ))}
          <span className="ov-pick-t num">{PICK_WINDOW_S - run.elapsed_s}</span>
        </div>
      )}
    </section>
  );
}

/** Сколько минут после выхода показывать итог забега вместо «последний забег». */
const AFTER_RUN_MIN = 15;

function IdleRow({ c, now, hint }: { c: CharLive; now: string; hint: boolean }) {
  const lr = c.last_run;
  const recent = !!lr && (parseLocal(now).getTime() - parseLocal(lr.ended_at ?? lr.started_at).getTime()) / 60000 <= AFTER_RUN_MIN;
  const warn = c.ready?.warning;
  return (
    <>
    <div className="ov-idle-row">
      <IconAnchor size={12} />
      <span className="ov-name"><span className="nm">{c.name}</span></span>
      <span className="muted">{c.system ?? '—'}</span>
      <span className="spacer" />
      {lr ? (
        <span className="muted" title={recent ? 'Забег только что закончился' : 'Последний забег'}>
          <b className="num">{fmtShort(lr.duration_s)}</b> · {recent ? 'вышел ' : ''}{fmtAgo(lr.ended_at ?? lr.started_at, now)}
        </span>
      ) : <span className="muted">нет забегов</span>}
    </div>
    {recent && <AfterRun c={c} />}
    {warn && <div className="ov-supply" title={supplyTitle(warn)} data-testid="ov-supply">⚠ {supplyText(warn)}</div>}
    {hint && !(recent && c.cargo?.need === 'after') && <CargoHint c={c} />}
    </>
  );
}

/** Итог забега сразу после выхода: «Лут +X · филамент −Y · итог +Z» или чего ждём. */
function AfterRun({ c }: { c: CharLive }) {
  const l = c.last_run?.loot;
  if (l && l.attribution !== 'pending') {
    return (
      <div className="ov-after" data-testid="ov-after" title={l.attribution === 'clipboard' ? 'по копиям трюма до и после' : 'по ESI'}>
        Лут <b className="num isk-pos">+{fmtIsk(l.isk_loot)}</b>
        <span className="sep"> · </span>филамент <b className="num isk-neg">{l.isk_burned ? '−' + fmtIsk(l.isk_burned) : '—'}</b>
        <span className="sep"> · </span>итог <b className={`num ${l.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>{fmtIskSigned(l.isk_net)}</b>
      </div>
    );
  }
  const wait = c.cargo?.need === 'after' ? <>ждём копию трюма (<kbd>Ctrl+C</kbd>) — посчитаю лут</> : <>ждём синхронизацию ESI — лут посчитается</>;
  return <div className="ov-after wait" data-testid="ov-after">Забег окончен · {wait}</div>;
}
