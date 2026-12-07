// Настройки: блок «EVE API (ESI)» и «Фиты».
import { Fragment, useEffect, useMemo, useState } from 'react';
import type { EsiAppInfo, EsiCharacter, Fitting, HistoryInfo, Settings } from '../types';
import { esiAppInfo, esiCharacters, esiFittings, esiLogin, esiLogout, esiSyncNow, patchSettings, subscribeEsi } from '../api';
import { fmtAgo, fmtTime, plural } from '../format';
import { IconChevron, IconLayers, IconWallet } from '../icons';
import { Segmented } from './MainWindow';

const SCOPE_LABEL: Record<string, string> = {
  'esi-assets.read_assets.v1': 'ассеты',
  'esi-wallet.read_character_wallet.v1': 'кошелёк',
  'esi-location.read_location.v1': 'местоположение',
  'esi-killmails.read_killmails.v1': 'потери',
  'esi-location.read_ship_type.v1': 'корабль',
  'esi-fittings.read_fittings.v1': 'фиты',
};
const SCOPE_FITTINGS = 'esi-fittings.read_fittings.v1';

const nowIso = (now: string | undefined) => now ?? new Date().toISOString().slice(0, 19);

export function EsiSection({ settings, now, onSaved, flash }: {
  settings: Settings | null; now?: string; onSaved: (s: Settings) => void; flash: (msg: string) => void;
}) {
  const [clientId, setClientId] = useState('');
  const [contact, setContact] = useState('');
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [busy, setBusy] = useState<'login' | 'sync' | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [help, setHelp] = useState(false);
  const [info, setInfo] = useState<EsiAppInfo | null>(null);
  const [adv, setAdv] = useState(false);

  useEffect(() => {
    if (!settings) return;
    setClientId(settings.esi_client_id ?? '');
    setContact(settings.esi_contact ?? '');
  }, [settings?.esi_client_id, settings?.esi_contact]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { esiAppInfo().then(setInfo).catch(() => setInfo({ builtin_client_id: false, default_contact: '' })); }, []);

  useEffect(() => {
    esiCharacters().then(setChars).catch(() => {});
    return subscribeEsi(setChars);
  }, []);

  const savedId = settings?.esi_client_id ?? '';
  const builtin = info?.builtin_client_id ?? false;
  const canLogin = builtin || !!savedId;
  const dirty = clientId.trim() !== savedId || contact.trim() !== (settings?.esi_contact ?? '');

  const save = async () => {
    const next = await patchSettings({ esi_client_id: clientId.trim() || null, esi_contact: contact.trim() || null });
    onSaved(next);
    flash('Настройки ESI сохранены');
  };

  const login = async () => {
    setErr(null);
    setBusy('login');
    try {
      const c = await esiLogin();
      setChars(await esiCharacters());
      flash(`${c.name} подключён`);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(null);
    }
  };

  const sync = async () => {
    setErr(null);
    setBusy('sync');
    try { setChars(await esiSyncNow()); } catch (e) { setErr(String(e)); } finally { setBusy(null); }
  };

  const logout = async (c: EsiCharacter) => {
    await esiLogout(c.char_id);
    setChars(await esiCharacters());
    flash(`${c.name} отключён`);
  };

  const t = nowIso(now);
  const cacheWait = chars.length > 0 && chars.every((c) => c.next_sync != null && c.next_sync > t && !c.error);
  const syncBtn = chars.length > 0 && (
    <button className="btn ghost" onClick={sync} disabled={busy != null || cacheWait} title={cacheWait ? 'ESI ещё отдаёт кэш — обновить можно после времени следующей синхронизации' : undefined}>
      {busy === 'sync' ? 'Обновляем…' : 'Обновить сейчас'}
    </button>
  );

  return (
    <section className="card setting">
      <div className="set-ico"><IconWallet size={18} /></div>
      <div className="set-body">
        <h3>EVE API (ESI)</h3>
        <p>
          Профит по дням: что выпало из абисса — доход по цене Jita, сожжённые филаменты — расход.
          Ассеты и сделки читаются раз в час (так кэширует ESI).
        </p>

        {builtin && (
          <div className="field-row">
            <button className="btn primary" onClick={login} disabled={busy != null}>
              {busy === 'login' ? 'Ждём вход в браузере…' : 'Войти через EVE'}
            </button>
            {syncBtn}
          </div>
        )}

        {builtin && (
          <button className="link-btn" onClick={() => setAdv(!adv)}>
            <IconChevron size={13} className={adv ? 'rot' : ''} />Дополнительно (свой Client ID)
          </button>
        )}
        {(!builtin || adv) && (
          <>
            {builtin && <p className="muted">Не обязательно: вход работает через приложение, встроенное в сборку. Свой Client ID — если хотите вести запросы от своего приложения EVE.</p>}
            <button className="link-btn" onClick={() => setHelp(!help)}>
              <IconChevron size={13} className={help ? 'rot' : ''} />Как получить Client ID
            </button>
            {help && (
              <ol className="steps-list">
                <li>Откройте <code>developers.eveonline.com</code> и войдите аккаунтом EVE.</li>
                <li><b>Create Application</b> → тип <b>Authentication &amp; API Access</b>.</li>
                <li>Callback URL: <code>http://localhost:8765/callback</code></li>
                <li>
                  Отметьте права:
                  <span className="scope-chips">{Object.keys(SCOPE_LABEL).map((s) => <code key={s}>{s}</code>)}</span>
                </li>
                <li>Сохраните и скопируйте <b>Client ID</b> сюда. Секретный ключ не нужен.</li>
              </ol>
            )}

            <div className="esi-fields">
              <label className="lbl">Client ID</label>
              <input className="input mono" value={clientId} onChange={(e) => setClientId(e.target.value)} placeholder={builtin ? 'пусто — встроенный в сборку' : 'например, 6c1f0e2a9b7d4c58…'} spellCheck={false} />
              <label className="lbl">Контакт для ESI</label>
              <input className="input" value={contact} onChange={(e) => setContact(e.target.value)} placeholder={info?.default_contact ? `пусто — ${info.default_contact}` : 'почта или ник в игре — CCP просит указывать в запросах'} spellCheck={false} />
            </div>
            <div className="field-row">
              <button className="btn" onClick={save} disabled={!dirty}>Сохранить</button>
              {!builtin && (
                <button className="btn primary" onClick={login} disabled={!savedId || busy != null}>
                  {busy === 'login' ? 'Ждём вход в браузере…' : 'Войти через EVE'}
                </button>
              )}
              {!builtin && syncBtn}
            </div>
            {!canLogin && <span className="hint"><i />Сначала сохраните Client ID</span>}
          </>
        )}
        {busy === 'login' && <span className="hint"><i />Подтвердите вход на странице EVE в браузере (до 5 минут)</span>}
        {err && <span className="hint bad"><i />{err}</span>}

        {chars.length > 0 && (
          <div className="esi-chars">
            {chars.map((c) => {
              const missing = Object.keys(SCOPE_LABEL).filter((s) => !c.scopes.includes(s)).map((s) => SCOPE_LABEL[s]);
              return (
                <div className="esi-char" key={c.char_id}>
                  <span className="ava">{c.name.split(' ').map((w) => w[0]).slice(0, 2).join('')}</span>
                  <div className="esi-char-body">
                    <b>{c.name}</b>
                    <span className="muted">
                      {c.last_sync ? <>синхронизировано {fmtAgo(c.last_sync, t)}</> : 'ещё не синхронизировано'}
                      {c.next_sync && !c.error && <> · следующее в {fmtTime(c.next_sync)}</>}
                    </span>
                    {c.history && <span className="esi-hist">{historyLine(c.history)}</span>}
                    {c.last_requests != null && <span className="muted small">последняя синхронизация: {c.last_requests} {plural(c.last_requests, 'запрос', 'запроса', 'запросов')}</span>}
                    {c.error && <span className="esi-err">{c.error}</span>}
                    {missing.length > 0 && !c.error && <span className="muted small">Нет прав: {missing.join(', ')} — эти функции отключены</span>}
                  </div>
                  <button className="btn ghost" onClick={() => logout(c)}>Отключить</button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}

function historyLine(h: HistoryInfo) {
  if (h.deals === 0) return 'История продаж: сделок до подключения нет';
  return `Загружена история продаж: ${h.deals} ${plural(h.deals, 'сделка', 'сделки', 'сделок')} за ${h.days} ${plural(h.days, 'день', 'дня', 'дней')}`
    + (h.events ? ` · учтено ${h.events}` : '');
}

const SLOT_ORDER: [string, string][] = [
  ['HiSlot', 'Верхние'], ['MedSlot', 'Средние'], ['LoSlot', 'Нижние'], ['RigSlot', 'Риги'],
  ['SubSystemSlot', 'Подсистемы'], ['ServiceSlot', 'Сервисы'], ['DroneBay', 'Дроны'], ['FighterBay', 'Истребители'], ['Cargo', 'Трюм'],
];

function groupFit(f: Fitting) {
  const groups = new Map<string, Map<string, number>>();
  for (const it of f.items) {
    const slot = SLOT_ORDER.find(([p]) => it.flag.startsWith(p))?.[1] ?? 'Прочее';
    const g = groups.get(slot) ?? new Map<string, number>();
    g.set(it.name, (g.get(it.name) ?? 0) + it.quantity);
    groups.set(slot, g);
  }
  return [...SLOT_ORDER.map(([, l]) => l), 'Прочее'].filter((l) => groups.has(l)).map((l) => [l, [...groups.get(l)!.entries()]] as const);
}

/** Сохранённые фиты (только чтение). Показывается, если у кого-то есть право на фиты. */
export function FittingsSection() {
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [who, setWho] = useState(0);
  const [fits, setFits] = useState<Fitting[] | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    const apply = (l: EsiCharacter[]) => setChars(l.filter((c) => c.scopes.includes(SCOPE_FITTINGS)));
    esiCharacters().then(apply).catch(() => {});
    return subscribeEsi(apply);
  }, []);
  const cur = useMemo(() => chars.find((c) => c.char_id === who) ?? chars[0], [chars, who]);
  useEffect(() => {
    if (!cur) return;
    setFits(null);
    setErr(null);
    esiFittings(cur.char_id).then(setFits).catch((e) => { setErr(String(e)); setFits([]); });
  }, [cur?.char_id]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!cur) return null;
  return (
    <section className="card setting">
      <div className="set-ico"><IconLayers size={18} /></div>
      <div className="set-body">
        <h3>Фиты</h3>
        <p>Сохранённые в игре фиты — пока только просмотр. Публикация появится вместе с обменом результатами.</p>
        {chars.length > 1 && (
          <div className="field-row"><Segmented value={cur.char_id} onChange={setWho} options={chars.map((c) => ({ v: c.char_id, label: c.name }))} /></div>
        )}
        {err && <span className="hint bad"><i />{err}</span>}
        {fits == null ? <span className="muted">Загрузка…</span> : fits.length === 0 ? <span className="muted">Сохранённых фитов нет.</span> : (
          <div className="fits">
            {fits.map((f) => (
              <Fragment key={f.fitting_id}>
                <button className={`fit-row${open === f.fitting_id ? ' open' : ''}`} onClick={() => setOpen(open === f.fitting_id ? null : f.fitting_id)}>
                  <IconChevron size={14} className="chev" />
                  <b>{f.ship_name}</b>
                  <span>{f.name}</span>
                  <span className="muted">{f.items.length} {plural(f.items.length, 'позиция', 'позиции', 'позиций')}</span>
                </button>
                {open === f.fitting_id && (
                  <div className="fit-detail">
                    {f.description && <p className="muted">{f.description}</p>}
                    {groupFit(f).map(([slot, list]) => (
                      <div className="fit-slot" key={slot}>
                        <span className="lbl">{slot}</span>
                        <div>{list.map(([n, q]) => <div key={n}>{q > 1 && <span className="num muted">{q}× </span>}{n}</div>)}</div>
                      </div>
                    ))}
                  </div>
                )}
              </Fragment>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
