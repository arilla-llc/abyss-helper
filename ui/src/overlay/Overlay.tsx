import { useEffect, useRef, useState, type MouseEvent } from 'react';
import type { Ask, ShareAnswer, ShareAsk, CargoOutcome, CharLive, CurrentFilament, Enemy, LiveRun, RoomThreat, RunGroup, RunLoot, Snapshot, SoundSettings } from '../types';
import { esiCharacters, esiNeedsLogin, getSettings, isTauri, nextRoom, openMain, patchSettings, setCharHidden, setClickThrough, setCurrentFilament, setGroupSplit, setOverlayVisible, setRunShare, shareAnswer, subscribeCargo, subscribeEsi } from '../api';
import { FilamentGrid, TierChip, useSnapshot, WeatherChip, weatherName, weatherShort } from '../common';
import { fmtAgo, fmtDur, fmtIsk, fmtIskSigned, fmtShort, fmtTime, parseLocal } from '../format';
import { rich, t } from '../i18n';
import { applyPrefs } from '../prefs';
import { useSoundPlayer } from '../sound/bridge';
import { normalizeSounds } from '../sound/alerts';
import { supplyText, supplyTitle } from '../supplies';
import { dayCaption, dayCaptionTip, gapsText, gapWhy, lootSource, TodayBreakdown } from '../loot';
import { RoomMobs, ThreatBlock } from '../threats';
import { IconAlert, IconAnchor, IconExpand, IconLayers, IconPointer, IconPointerOff, IconSkip, IconVolume, IconVolumeOff, IconX } from '../icons';
import '../styles/overlay.css';

/** Сколько секунд после входа показывать быстрый выбор филамента. */
const PICK_WINDOW_S = 60;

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
  const [hidden, setHidden] = useState<number[]>([]);
  const [toast, setToast] = useState<CargoOutcome | null>(null);
  const [sounds, setSounds] = useState<SoundSettings | undefined>(undefined);
  useSoundPlayer(snap, sounds);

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
    const load = () => getSettings().then((s) => {
      setOpacity(s.overlay_opacity); setCf(s.current_filament ?? null); setCargoOn(s.cargo_clipboard !== false); setHidden(s.hidden_chars ?? []);
      setSounds(normalizeSounds(s.sounds)); applyPrefs(s); // язык меняют в главном окне
    }).catch(() => {});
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

  // быстро заглушить: общий выключатель звука (тот же, что в «Настройках → Звук»)
  const soundOn = sounds?.enabled !== false;
  const toggleSound = () => {
    const next = normalizeSounds({ ...sounds, enabled: !soundOn });
    setSounds(next);
    patchSettings({ sounds: next }).catch(() => setSounds(sounds));
  };

  const cfStale = !!cf && !!snap && currentStale(cf, snap);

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
            <button className={`ov-btn fil${menu ? ' on' : ''}${cf ? ' set' : ''}${cfStale ? ' stale' : ''}`} onClick={() => setMenu(!menu)} data-testid="ov-fil"
              title={cf ? t(cfStale ? 'ov.fil_stale' : 'ov.fil_now', { tier: cf.tier, w: weatherName(cf.weather) }) : t('ov.fil_pick')}>
              {cf ? <span className="num">T{cf.tier}<small>{weatherShort(cf.weather)}</small>{cfStale && <i className="q">?</i>}</span> : <IconLayers size={14} />}
            </button>
            <button className={`ov-btn snd${soundOn ? '' : ' off'}`} onClick={toggleSound} disabled={!sounds} data-testid="ov-sound"
              title={soundOn ? t('ov.sound_on') : t('ov.sound_off')} aria-pressed={!soundOn}>
              {soundOn ? <IconVolume size={14} /> : <IconVolumeOff size={14} />}
            </button>
            <button className={`ov-btn${through ? ' on' : ''}`} onClick={toggleThrough} title={through ? t('ov.through_on') : t('ov.through')}>
              {through ? <IconPointerOff size={14} /> : <IconPointer size={14} />}
            </button>
            <button className="ov-btn" onClick={() => openMain()} title={t('ov.open_main')}>
              <IconExpand size={14} />
            </button>
            <button className="ov-btn close" onClick={() => setOverlayVisible(false)} title={t('ov.hide')}>
              <IconX size={14} />
            </button>
          </div>
        </header>
        {menu && (
          <div className="ov-menu">
            <div className="ov-menu-head">{rich('ov.menu_head')}</div>
            <FilamentGrid value={cf} onPick={(tier, weather) => pickFilament({ tier, weather })} onReset={cf ? () => pickFilament(null) : undefined} resetLabel={t('ov.menu_reset')} />
          </div>
        )}
        {toast && <CargoToast o={toast} />}
        {esiMissing && (
          <button className="ov-esi" data-nodrag onClick={() => openMain('now')} title={t('ov.esi_title')}>
            {rich('ov.esi_line', undefined, { a: (c) => <span>{c}</span> })}
          </button>
        )}
        {snap ? <OverlayBody snap={snap} onTier={() => setMenu(true)} onPick={pickFilament} cargoOn={cargoOn} hidden={hidden} onHide={(id) => setCharHidden(id, true).then(setHidden).catch(() => {})} /> : <div className="ov-empty">{t('common.loading')}</div>}
      </div>
    </div>
  );
}

/** Как `CURRENT_TTL_S` в ядре: «сейчас жгу» действует, пока от выбора или конца прошлого забега до входа ≤ 2 ч. */
const CURRENT_TTL_MS = 2 * 3600_000;

/** «Сейчас жгу» выбран в прошлую сессию (вчера): на новые забеги не переносится — только подсказка. */
function currentStale(cf: CurrentFilament, snap: Snapshot): boolean {
  const ms = (x: string | null | undefined) => (x ? parseLocal(x).getTime() : NaN);
  const ends = snap.chars.map((c) => ms(c.last_run?.ended_at ?? null)).filter((x) => !isNaN(x));
  const anchor = Math.max(ms(cf.since ?? null), ...ends);
  if (!isFinite(anchor)) return false;
  // идёт забег — по его входу, иначе — «сейчас»
  const starts = snap.chars.filter((c) => c.run).map((c) => ms(c.run!.started_at));
  const ref = starts.length ? Math.min(...starts) : ms(snap.now);
  return ref - anchor > CURRENT_TTL_MS;
}

type PickFn = (f: { tier: number; weather: string } | null, charId?: number) => void;

/** Уведомление после копии трюма. */
function CargoToast({ o }: { o: CargoOutcome }) {
  let body;
  if (o.kind === 'run') {
    const sup = o.isk_supplies ?? 0;
    body = <>{t('ov.toast_run')} <b className={`num ${o.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>+{fmtIsk(o.isk_loot)}</b>{(o.isk_burned > 0 || sup > 0) && <span className="muted">{o.isk_burned > 0 && <> · {t('loot.filament')} −{fmtIsk(o.isk_burned)}</>}{sup > 0 && <> · {t('loot.supplies')} −{fmtIsk(sup)}</>} · {t('loot.net')} {fmtIskSigned(o.isk_net)}</span>}</>;
  } else if (o.kind === 'no_before') {
    body = rich('ov.toast_no_before');
  } else if (o.kind === 'in_run') {
    body = rich('ov.toast_in_run');
  } else {
    body = rich('ov.toast_baseline');
  }
  return <div className={`ov-toast k-${o.kind}`} data-tauri-drag-region>{body}</div>;
}

/** Подсказка про копию трюма (персонаж не в абиссе). */
function CargoHint({ c }: { c: CharLive }) {
  const st = c.cargo;
  if (!st) return null;
  if (st.need === 'after') return <div className="ov-hint warn">{rich('ov.hint_after')}</div>;
  if (st.need === 'before') return <div className="ov-hint">{rich('ov.hint_before')}</div>;
  return st.last_copy_at ? <div className="ov-hint ok">✓ {t('ov.hint_ok', { t: fmtTime(st.last_copy_at) })}</div> : null;
}

function TodayFoot({ snap }: { snap: Snapshot }) {
  const td = snap.today;
  const [hover, setHover] = useState(false);
  const [pin, setPin] = useState(false);
  const open = hover || pin;
  return (
    <>
      <footer className="ov-foot" data-tauri-drag-region data-testid="ov-foot">
        {rich('ov.foot_runs', { n: td.runs })}
        {td.avg_s != null && <> · {t('ov.avg')} <b className="num">{fmtShort(td.avg_s)}</b></>}
        {td.isk_net != null && (
          <> · <button className={`ov-isk nowrap${pin ? ' on' : ''}`} onClick={() => setPin(!pin)} onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}
            title={t('ov.isk_title')}>
            <b className={`num ${td.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>{fmtIskSigned(td.isk_net)}</b>
          </button></>
        )}
        {td.isk_per_hour != null && (
          <> · <b className={`num nowrap ov-iskh ${td.isk_per_hour >= 0 ? 'isk-pos' : 'isk-neg'}`} title={t('ov.iskh_title')} data-testid="ov-iskh">{t('ov.per_hour', { v: fmtIsk(td.isk_per_hour) })}</b></>
        )}
        {td.isk_net != null && dayCaption(td) && <div className="ov-cap" data-testid="ov-cap" title={dayCaptionTip(td)}>{dayCaption(td)}</div>}
      </footer>
      {open && <div className="ov-tb"><TodayBreakdown t={td} sync={snap.esi_sync} now={snap.now} /></div>}
    </>
  );
}

function OverlayBody({ snap, onTier, onPick, cargoOn, hidden = [], onHide }: { snap: Snapshot; onTier: () => void; onPick: PickFn; cargoOn: boolean; hidden?: number[]; onHide?: (id: number) => void }) {
  if (!snap.logs_ok) {
    return (
      <div className="ov-warn" data-tauri-drag-region>
        <IconAlert size={16} />
        <div>
          <b>{t('ov.nologs')}</b>
          <span>{t('ov.nologs_sub')}</span>
        </div>
        <button className="ov-link" onClick={() => openMain()}>{t('ov.open')}</button>
      </div>
    );
  }
  const live = snap.chars.filter((c) => c.run);
  // скрытые вручную лишние окна (в абисс фрегатами — максимум 3) не показываем, пока не войдут в абисс
  const idle = snap.chars.filter((c) => !c.run && !hidden.includes(c.char_id));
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
      {snap.share_ask && <ShareAskCard key={snap.share_ask.run_ids.join(',')} ask={snap.share_ask} />}
      {blocks.map((b) => b.length > 1
        ? <LiveBlock key={b[0].run!.group_id!} c={b[0]} run={mergeRuns(b)} members={b} onTier={onTier} onPick={onPick} />
        : <LiveBlock key={b[0].char_id} c={b[0]} run={b[0].run!} onTier={onTier} onPick={onPick} />)}
      {idle.length > 0 && (
        <div className="ov-idle">
          {idleBlocks(idle, snap.now).map((b) => {
            const row = (c: CharLive, g?: RunGroup) => <IdleRow key={c.char_id} c={c} g={g} now={snap.now} hint={cargoOn} onHide={onHide && (idle.length > 1 ? () => onHide(c.char_id) : undefined)} />;
            return b.g
              ? <div key={'g' + b.g.id} className="ov-gafter" data-testid="ov-gafter"><GroupSum g={b.g} />{b.cs.map((c) => row(c, b.g))}</div>
              : row(b.cs[0]);
          })}
        </div>
      )}
      {snap.chars.length === 0 && <div className="ov-empty">{t('ov.no_chars')}</div>}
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
    // «возможно» — только то, чего не увидело ни одно окно
    room_threats: threats.filter((t) => t.mobs.length && !(t.source === 'maybe' && threats.some((x) => x.kind === t.kind && x.source !== 'maybe'))),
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
        <div className="ov-ask-q">{rich('ov.ask_split', { chars: a.chars.join(' + ') })}</div>
        <div className="ov-ask-btns">
          <button className="ov-ask-btn main" onClick={() => { close(); setGroupSplit(a.key, 'split').catch(console.error); }}>{t('ov.split_n', { n: a.n })}</button>
          <button className="ov-ask-btn" onClick={() => { close(); setGroupSplit(a.key, 'own').catch(console.error); }}>{t('ov.split_own')}</button>
          <button className="ov-ask-x" onClick={close} title={t('ov.later_pick')}><IconX size={11} /></button>
        </div>
        <div className="ov-ask-note">{t('ov.ask_remember')}</div>
      </div>
    );
  }
  const seen = a.others.length ? rich('ov.seen', { who: a.others.join(', ') }) : t('ov.seen_fleet');
  return (
    <div className="ov-ask" data-nodrag>
      <div className="ov-ask-q">{rich('ov.ask_party', { seen })}</div>
      <div className="ov-ask-btns">
        {[1, 2, 3].map((n) => (
          <button key={n} className={`ov-ask-btn num${n === 1 ? '' : ' main'}`} title={n === 1 ? t('ov.only_me') : t('ov.share_n', { s: `1/${n}` })}
            onClick={() => { close(); setRunShare(a.key, n).catch(console.error); }}>{n}</button>
        ))}
        <button className="ov-ask-x" onClick={close} title={t('ov.later_change')}><IconX size={11} /></button>
      </div>
    </div>
  );
}

/** Сколько показывать «Поделиться забегом?» — потом карточка скрывается сама (= «Нет»). */
const SHARE_ASK_MS = 120_000;

/** «Поделиться забегом? [Всё] [Без лута] [Нет] [Всегда]» — после выхода из абисса (режим «спрашивать»). */
function ShareAskCard({ ask }: { ask: ShareAsk }) {
  const [done, setDone] = useState(false);
  const [err, setErr] = useState(false);
  const answered = useRef(false);
  const answer = (a: ShareAnswer) => {
    if (answered.current) return;
    answered.current = true;
    setDone(true);
    shareAnswer(ask.run_ids, a).catch(() => { setErr(true); window.setTimeout(() => setErr(false), 4000); });
  };
  // не ответили за 2 минуты — как «Нет»; вопрос пропал из снимка без ответа (прошли 2 мин, новый забег) — тоже
  const alive = useRef(false);
  useEffect(() => {
    alive.current = true;
    const id = window.setTimeout(() => answer('no'), SHARE_ASK_MS);
    return () => {
      window.clearTimeout(id);
      alive.current = false;
      // StrictMode монтирует эффект дважды — отвечаем, только если карточка действительно ушла
      window.setTimeout(() => { if (!alive.current && !answered.current) { answered.current = true; shareAnswer(ask.run_ids, 'no').catch(() => {}); } }, 0);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  if (err) return <div className="ov-ask" data-testid="ov-share-err">{t('ov.share_failed')}</div>;
  if (done) return null;
  const what = [ask.ship_name, ask.tier != null ? `T${ask.tier}${ask.weather ? ' ' + weatherShort(ask.weather) : ''}` : null, fmtShort(ask.duration_s)].filter(Boolean).join(' · ');
  return (
    <div className="ov-ask" data-nodrag data-testid="ov-share-ask">
      <div className="ov-ask-q">{rich('ov.share_q', { what })}</div>
      <div className="ov-ask-btns">
        <button className="ov-ask-btn main" onClick={() => answer('all')} data-testid="ov-share-all">{t('ov.share_all')}</button>
        <button className="ov-ask-btn" onClick={() => answer('noloot')} data-testid="ov-share-noloot">{t('ov.share_noloot')}</button>
        <button className="ov-ask-btn" onClick={() => answer('no')} data-testid="ov-share-no">{t('ov.share_no')}</button>
        <button className="ov-ask-btn" onClick={() => answer('always')} title={t('ov.share_always_title')} data-testid="ov-share-always">{t('ov.share_always')}</button>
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
  const verdictText = run.verdict === 'unknown' ? '' : t(`verdict.${run.verdict}`);
  // «из ~5:02» — обычная длительность комнаты (не растёт, когда комната затянулась)
  const roomAvg = run.room_avg_s ?? null;
  const slow = roomAvg != null && run.room_elapsed_s > roomAvg;
  const [mobsOpen, setMobsOpen] = useState(false);
  return (
    <section className={`ov-run v-${run.verdict}`}>
      <div className="ov-row ov-top">
        {members ? (
          <span className="ov-name" title={t('ov.group_title', { names: members.map((m) => m.name).join(' + ') })}>
            <i className="live" /><span className="ov-grp num">{members.length}×</span><span className="nm">{members.map((m) => m.name).join(' + ')}</span>
          </span>
        ) : <span className="ov-name"><i className="live" /><span className="nm">{c.name}</span></span>}
        <TierChip tier={run.tier} source={run.tier_source} weather={run.weather} filament={run.filament} short onClick={onTier} />
        <WeatherChip weather={run.weather} level={run.weather_level} short />
        <button className="ov-btn sm" onClick={() => (members ?? [c]).forEach((m) => nextRoom(m.char_id))} title={t('ov.next_room')} disabled={run.room >= run.rooms_total}>
          <IconSkip size={12} />
        </button>
      </div>
      <div className="ov-row ov-main">
        <div className="ov-timer-box">
          <div className={`ov-timer num${left < 0 ? ' over' : ''}`}>{fmtDur(left)}</div>
          <span className="lbl">{t('ov.until_close')}</span>
        </div>
        {exitIn != null && margin != null && run.verdict !== 'unknown' ? (
          <div className="ov-forecast" title={t('ov.forecast_title')}>
            <span className="lbl">{t('ov.exit_in')}</span>
            <span className="ov-exit num">~{fmtShort(exitIn)}</span>
            <span className={`ov-margin v-${run.verdict}`}>
              <i className="dot" />{verdictText}{' · '}
              {margin >= 0 ? rich('ov.margin', { v: fmtShort(margin) }) : rich('ov.short', { v: fmtShort(-margin) })}
            </span>
          </div>
        ) : (
          <div className="ov-forecast"><span className="lbl">{t('ov.no_forecast')}</span></div>
        )}
      </div>
      <div className="ov-plan" title={t('ov.plan_title')}>
        {segs.map((g) => {
          const w = g.end - g.start;
          const frac = g.state === 'done' ? 1 : g.state === 'next' ? 0 : w > 0 ? Math.min(1, (run.elapsed_s - g.start) / w) : 0;
          const over = g.state === 'cur' && slow;
          return (
            <div key={g.n} className={`seg s-${g.state}${over ? ' over' : ''}`}>
              <div className="seg-fill" style={{ width: `${frac * 100}%` }} />
              <span className="seg-n">{g.n}</span>
            </div>
          );
        })}
      </div>
      <div className={`ov-row ov-room click${mobsOpen ? ' open' : ''}`} data-nodrag role="button" tabIndex={0}
        onClick={() => setMobsOpen(!mobsOpen)} title={mobsOpen ? t('ov.mobs_hide') : t('ov.mobs_show')}>
        <span className="ov-room-txt">
          <i className="ov-chev">{mobsOpen ? '▾' : '▸'}</i>{t('ov.room')} <b>{run.room}/{run.rooms_total}</b>
          {run.spawn ? <> · <b>{run.spawn}</b></> : <span className="muted"> · {t('ov.wait_fight')}</span>}
        </span>
        <span className={`num ov-room-t${slow ? ' slow' : ' muted'}`} data-testid="ov-room-t"
          title={slow ? t('ov.slow_title') : t('ov.room_t_title')}>
          {fmtShort(run.room_elapsed_s)}{roomAvg != null && (slow ? <> · {t('room.slower', { v: fmtShort(run.room_elapsed_s - roomAvg) })}</> : <> {t('room.of', { v: fmtShort(roomAvg) })}</>)}
        </span>
      </div>
      {mobsOpen ? <RoomMobs enemies={run.enemies} /> : <ThreatBlock threats={run.room_threats} />}
      {members && (
        <div className="ov-members">
          {members.map((m) => (
            <span key={m.char_id} className="ov-member"><i className="dot" />{m.name}<span className="muted num"> · {t('ov.member_room', { t: fmtShort(m.run!.room_elapsed_s), n: m.run!.room })}</span></span>
          ))}
        </div>
      )}
      {(run.party?.others.length ?? 0) > 0 && (
        <div className="ov-party" title={t('ov.party_title')}>
          👥 {rich('ov.party', { who: run.party!.others.join(', ') })}
        </div>
      )}
      {run.elapsed_s < PICK_WINDOW_S && run.filament_choices.length > 0 && (
        <div className="ov-pick" title={t('ov.pick_title')}>
          <span className="lbl">{t('ov.pick')}</span>
          {run.filament_choices.map((f) => (
            <button key={`${f.tier}${f.weather}`} className={`ov-pick-chip w-${f.weather.toLowerCase()}${f.current ? ' on' : ''}`}
              title={f.label} onClick={() => onPick({ tier: f.tier, weather: f.weather }, c.char_id)}>
              T{f.tier} {weatherShort(f.weather)}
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

const isRecent = (c: CharLive, now: string) => {
  const lr = c.last_run;
  return !!lr && (parseLocal(now).getTime() - parseLocal(lr.ended_at ?? lr.started_at).getTime()) / 60000 <= AFTER_RUN_MIN;
};

/** Окна вне абисса: только что вышедшие из одного группового забега — подряд, одним блоком со сводной строкой. */
function idleBlocks(idle: CharLive[], now: string): { g?: RunGroup; cs: CharLive[] }[] {
  const out: { g?: RunGroup; cs: CharLive[] }[] = [];
  idle.forEach((c) => {
    const g = c.last_run?.group;
    if (!g || g.run_ids.length < 2 || !isRecent(c, now)) { out.push({ cs: [c] }); return; }
    const b = out.find((x) => x.g?.id === g.id);
    if (b) b.cs.push(c); else out.push({ g, cs: [c] });
  });
  return out;
}

/** Сводная строка группы после забега: общий лут и итог (филаменты и расходники всех окон), доля на пилота
 *  при «делить на N», пометка, если лут учтён не по всем окнам. Подробности — в подсказке. */
function GroupSum({ g }: { g: RunGroup }) {
  const n = g.run_ids.length;
  const miss = g.missing ?? [];
  const k = g.loot_known ?? n - miss.length;
  const split = g.split === 'split' && g.per_pilot != null;
  const part = miss.length > 0 && g.isk_net != null;
  const tip = [
    g.isk_net != null && t('ov.gsum_tip', { loot: fmtIsk(g.isk_loot ?? 0), burned: fmtIsk(g.isk_burned ?? 0), sup: fmtIsk(g.isk_supplies ?? 0), net: fmtIskSigned(g.isk_net) }),
    split && t('ov.gsum_tip_split', { n, v: fmtIskSigned(g.per_pilot) }),
    miss.length > 0 && (g.isk_net == null ? t('runs.grp_no_loot', { who: gapsText(g) }) : t('runs.grp_partial', { k, n, who: gapsText(g) })),
    t('ov.gsum_tip_rows'),
  ].filter(Boolean).join('\n');
  return (
    <div className="ov-gsum" data-testid="ov-gsum" title={tip}>
      <div className="ov-gsum-l">
        <span className="ov-grp num">{n}×</span>
        {g.isk_net == null ? <span className="muted">{t('ov.gsum_none')}</span> : <>
          <span className="nowrap">{t('ov.gsum_loot')} <b className="num isk-pos" data-testid="ov-gsum-loot">+{fmtIsk(g.isk_loot ?? 0)}</b></span>
          <span className="sep"> · </span>
          <span className="nowrap">{t('loot.net')} <b className={`num ${g.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`} data-testid="ov-gsum-net">{fmtIskSigned(g.isk_net)}</b></span>
        </>}
      </div>
      {(split || part) && (
        <div className="ov-gsum-l sub">
          {split && <span className="nowrap">{t('ov.gsum_per')} <b className={`num ${g.per_pilot! >= 0 ? 'isk-pos' : 'isk-neg'}`} data-testid="ov-gsum-per">{fmtIskSigned(g.per_pilot)}</b> <span className="muted">(1/{n})</span></span>}
          {split && part && <span className="sep"> · </span>}
          {part && <span className="ov-gsum-part nowrap" data-testid="ov-gsum-part">{t('ov.gsum_part', { k, n })}</span>}
        </div>
      )}
    </div>
  );
}

function IdleRow({ c, g, now, hint, onHide }: { c: CharLive; g?: RunGroup; now: string; hint: boolean; onHide?: () => void }) {
  const lr = c.last_run;
  const recent = isRecent(c, now);
  const warn = c.ready?.warning;
  // окно группы: «трюм запомнен» — в той же строке, что «подобрал сам»
  const okInline = !!g && recent && hint && !c.cargo?.need && !!c.cargo?.last_copy_at;
  return (
    <>
    <div className="ov-idle-row">
      <IconAnchor size={12} />
      <span className="ov-name"><span className="nm">{c.name}</span></span>
      <span className="muted">{c.system ?? '—'}</span>
      <span className="spacer" />
      {lr ? (
        <span className="muted" title={recent ? t('ov.just_ended') : t('ov.last_run')}>
          <b className="num">{fmtShort(lr.duration_s)}</b> · {recent ? t('ov.exited', { ago: fmtAgo(lr.ended_at ?? lr.started_at, now) }) : fmtAgo(lr.ended_at ?? lr.started_at, now)}
        </span>
      ) : <span className="muted">{t('ov.no_runs')}</span>}
      {onHide && <button className="ov-hide" data-nodrag data-testid="ov-hide" onClick={onHide} title={t('ov.hide_char')}><IconX size={10} /></button>}
    </div>
    {recent && (g ? <MemberAfter c={c} g={g} ok={okInline} /> : <AfterRun c={c} />)}
    {warn && <div className="ov-supply" title={supplyTitle(warn)} data-testid="ov-supply">⚠ {supplyText(warn)}</div>}
    {hint && !okInline && !(recent && c.cargo?.need === 'after') && <CargoHint c={c} />}
    </>
  );
}

/** «Лут +X · филамент −Y · расходники −Z · итог W» — одной строкой (подсказка у окна группы). */
const lootLine = (l: RunLoot) => [
  `${t('loot.loot')} +${fmtIsk(l.isk_loot)}`, `${t('loot.filament')} ${l.isk_burned ? '−' + fmtIsk(l.isk_burned) : '—'}`,
  ...(l.isk_supplies ? [`${t('loot.supplies')} −${fmtIsk(l.isk_supplies)}`] : []), `${t('loot.net')} ${fmtIskSigned(l.isk_net)}`,
].join(' · ');

/** Окно группы после забега: что подобрал сам (не доля!) и «трюм запомнен»; полный расчёт окна — в подсказке. */
function MemberAfter({ c, g, ok }: { c: CharLive; g: RunGroup; ok: boolean }) {
  const l = c.last_run?.loot;
  // отметка отделена отступом (не «·»): не помещается — переносится целиком, без висящего разделителя
  const mark = ok && c.cargo?.last_copy_at ? <span className="ov-okmark nowrap">✓ {t('ov.hint_ok', { t: fmtTime(c.cargo.last_copy_at) })}</span> : null;
  // «Делить на N»: главное число окна — его доля (у всех одинаковая); что подобрал сам — мелко рядом
  const share = g.split === 'split' && g.per_pilot != null
    ? <span className="nowrap">{t('ov.share')} <b className={`num ${g.per_pilot >= 0 ? 'isk-pos' : 'isk-neg'}`} data-testid="ov-share">{fmtIskSigned(g.per_pilot)}</b></span>
    : null;
  if (l && l.attribution !== 'pending') {
    const tip = `${t('ov.picked_tip')}\n${lootLine(l)}\n${lootSource(l, null, '')}`;
    return (
      <div className="ov-after mem" data-testid="ov-after" title={tip}>
        {share}
        {share
          ? <span className="nowrap muted"> · {t('ov.picked_short')} <span className="num" data-testid="ov-picked">+{fmtIsk(l.isk_loot)}</span></span>
          : <span className="nowrap">{t('ov.picked')} <b className="num isk-pos" data-testid="ov-picked">+{fmtIsk(l.isk_loot)}</b></span>}
        {mark && <><wbr />{mark}</>}
      </div>
    );
  }
  const gap = g.missing?.find((x) => x.run_id === c.last_run?.id);
  const wait = c.cargo?.need === 'after' ? rich('ov.wait_copy') : gap && gap.reason !== 'pending' ? gapWhy(gap) : t('ov.wait_esi');
  return <div className="ov-after wait mem" data-testid="ov-after">{share}{share && ' · '}{t('ov.picked_none')} · {wait}{mark && <><wbr />{mark}</>}</div>;
}

/** Итог забега сразу после выхода: «Лут +X · филамент −Y · итог +Z» или чего ждём. */
function AfterRun({ c }: { c: CharLive }) {
  const l = c.last_run?.loot;
  if (l && l.attribution !== 'pending') {
    return (
      <div className="ov-after" data-testid="ov-after" title={l.attribution === 'clipboard' ? t('ov.after_clip') : t('ov.after_esi')}>
        {t('loot.loot')} <b className="num isk-pos">+{fmtIsk(l.isk_loot)}</b>
        <span className="sep"> · </span>{t('loot.filament')} <b className="num isk-neg">{l.isk_burned ? '−' + fmtIsk(l.isk_burned) : '—'}</b>
        {!!l.isk_supplies && <><span className="sep"> · </span>{t('loot.supplies')} <b className="num isk-neg">−{fmtIsk(l.isk_supplies)}</b></>}
        <span className="sep"> · </span>{t('loot.net')} <b className={`num ${l.isk_net >= 0 ? 'isk-pos' : 'isk-neg'}`}>{fmtIskSigned(l.isk_net)}</b>
      </div>
    );
  }
  const wait = c.cargo?.need === 'after' ? rich('ov.wait_copy') : t('ov.wait_esi');
  return <div className="ov-after wait" data-testid="ov-after">{t('ov.run_over')} · {wait}</div>;
}
