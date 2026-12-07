// «Сейчас»: приглашение подключить персонажа к EVE API, пока никто не подключён (или у всех вход устарел).
import { useEffect, useState } from 'react';
import type { EsiAppInfo, EsiCharacter } from '../types';
import { esiAppInfo, esiCharacters, esiLogin, esiNeedsLogin, getSettings, subscribeEsi } from '../api';
import { IconWallet } from '../icons';

export function EsiConnectCard({ onSettings }: { onSettings: () => void }) {
  const [chars, setChars] = useState<EsiCharacter[] | null>(null);
  const [info, setInfo] = useState<EsiAppInfo | null>(null);
  const [ownId, setOwnId] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    esiCharacters().then(setChars).catch(() => setChars([]));
    esiAppInfo().then(setInfo).catch(() => setInfo({ builtin_client_id: false, default_contact: '' }));
    getSettings().then((s) => setOwnId(!!s.esi_client_id)).catch(() => {});
    return subscribeEsi(setChars);
  }, []);

  if (chars == null || info == null || !esiNeedsLogin(chars)) return null;
  const expired = chars.length > 0;
  const canLogin = info.builtin_client_id || ownId;

  const login = async () => {
    setErr(null);
    setBusy(true);
    try {
      await esiLogin();
      setChars(await esiCharacters());
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="card esi-connect" data-testid="esi-connect">
      <div className="esi-connect-ico"><IconWallet size={20} /></div>
      <div className="esi-connect-body">
        <b>{expired ? 'Вход в EVE устарел — войди заново' : 'Подключи персонажа через EVE — будет профит, лут и фит'}</b>
        <span>
          Программа будет видеть, что выпало из абисса и сколько сгорело филаментов, и запомнит фит корабля.
          Пароль в программу не вводится — вход на сайте EVE.{' '}
          <button className="link-btn inline" onClick={onSettings}>Подробнее</button>
        </span>
        {busy && <span className="hint"><i />Ждём подтверждения в браузере… (до 5 минут)</span>}
        {err && <span className="hint bad"><i />{err}</span>}
        {!canLogin && <span className="hint bad"><i />В этой сборке нет встроенного Client ID — укажите свой в «Настройках»</span>}
      </div>
      {canLogin
        ? <button className="btn primary" onClick={login} disabled={busy}>{busy ? 'Ждём вход…' : 'Войти через EVE'}</button>
        : <button className="btn" onClick={onSettings}>Настройки</button>}
    </section>
  );
}
