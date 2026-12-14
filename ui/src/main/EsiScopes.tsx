// Права ESI, которые запрашивает программа, и понятное описание «что читаем и зачем».
// Список должен совпадать с `SCOPES` / `OPTIONAL_SCOPES` в crates/abyss-core/src/esi.rs
// (проверяет тест crates/abyss-core/tests/esi_scopes_ui.rs).
import { useState } from 'react';
import { rich, t } from '../i18n';
import { IconChevron } from '../icons';

/** Запрашиваются при входе (`SCOPES`). */
export const REQUIRED_SCOPES: [scope: string, key: string][] = [
  ['esi-assets.read_assets.v1', 'assets'],
  ['esi-wallet.read_character_wallet.v1', 'wallet'],
  ['esi-killmails.read_killmails.v1', 'killmails'],
  ['esi-location.read_ship_type.v1', 'ship'],
  ['esi-fleets.read_fleet.v1', 'fleet'],
];
/** Опциональные — только по действию пользователя (`OPTIONAL_SCOPES`). */
export const OPTIONAL_SCOPES: [scope: string, key: string][] = [
  ['esi-ui.open_window.v1', 'ui'], // «Поддержать ISK → Открыть в игре»
  ['esi-ui.write_waypoint.v1', 'waypoint'], // «Системы → Маршрут в игре»: единственное право на запись — только поставить точку маршрута
];
export const ALL_SCOPES = [...REQUIRED_SCOPES, ...OPTIONAL_SCOPES];

/** Короткое название права для «Нет прав: …». */
export function scopeLabel(scope: string): string {
  const k = ALL_SCOPES.find(([s]) => s === scope)?.[1];
  return k ? t(`esi.scope.${k}`) : scope;
}

/** Прокрутить к карточке «Обмен результатами» (в «Настройках»); не там — сначала открыть настройки. */
function goShare(onSettings?: () => void) {
  const card = () => document.querySelector('[data-testid="share-card"]');
  const scroll = (left: number) => {
    const el = card();
    if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' });
    else if (left > 0) setTimeout(() => scroll(left - 1), 100); // «Настройки» ещё грузятся
  };
  if (card()) scroll(0);
  else if (onSettings) { onSettings(); scroll(30); }
}

/**
 * «Что программа будет читать и зачем».
 * `brief` — до входа: по строке на право видно сразу, подробности и приватность — раскрываются.
 * Без `brief` — после входа: весь блок свёрнут под «Какие данные читаем и зачем».
 */
export function EsiScopesInfo({ brief, onSettings }: { brief?: boolean; onSettings?: () => void }) {
  const [open, setOpen] = useState(false);
  const [more, setMore] = useState(false);
  const showList = brief || open;
  const showDetails = brief ? more : open;
  return (
    <div className={`esi-scopes${brief ? ' brief' : ''}`} data-testid="esi-scopes">
      {brief
        ? <span className="esi-scopes-h">{t('esi.sc.before')}</span>
        : (
          <button className="link-btn" onClick={() => setOpen(!open)} data-testid="esi-scopes-toggle" aria-expanded={open}>
            <IconChevron size={13} className={open ? 'rot' : ''} />{t('esi.sc.title')}
          </button>
        )}
      {showList && (
        <ul className="esi-scopes-list" data-testid="esi-scopes-list">
          {REQUIRED_SCOPES.map(([s, k]) => (
            <li key={s} data-scope={s}><b>{t(`esi.scope.${k}`)}</b> — {t(`esi.sc.${k}.short`)}</li>
          ))}
          <li className="muted">{t('esi.sc.ro_short')}</li>
        </ul>
      )}
      {brief && (
        <button className="link-btn" onClick={() => setMore(!more)} data-testid="esi-scopes-more" aria-expanded={more}>
          <IconChevron size={13} className={more ? 'rot' : ''} />{t('esi.sc.details')}
        </button>
      )}
      {showDetails && (
        <div className="esi-scopes-details" data-testid="esi-scopes-details">
          <span className="lbl">{t('esi.sc.required')}</span>
          <dl>
            {REQUIRED_SCOPES.map(([s, k]) => (
              <div key={s} data-scope={s}>
                <dt><b>{t(`esi.scope.${k}`)}</b> <code>{s}</code></dt>
                <dd>{t(`esi.sc.${k}.what`)}<br /><span className="muted">{t('esi.sc.why')} {t(`esi.sc.${k}.why`)}</span></dd>
              </div>
            ))}
          </dl>
          <span className="lbl">{t('esi.sc.optional')}</span>
          <dl>
            {OPTIONAL_SCOPES.map(([s, k]) => (
              <div key={s} data-scope={s}>
                <dt><b>{t(`esi.scope.${k}`)}</b> <code>{s}</code></dt>
                <dd>{t(`esi.sc.${k}.what`)}<br /><span className="muted">{t('esi.sc.why')} {t(`esi.sc.${k}.why`)}</span></dd>
              </div>
            ))}
          </dl>
          <ul className="esi-scopes-privacy" data-testid="esi-scopes-privacy">
            <li>{t('esi.sc.ro')}</li>
            <li>{t('esi.sc.tokens')}</li>
            <li>{rich('esi.sc.third', undefined, {
              share: (c) => <button className="link-btn inline" onClick={() => goShare(onSettings)} data-testid="esi-scopes-share">{c}</button>,
            })}</li>
          </ul>
        </div>
      )}
    </div>
  );
}
