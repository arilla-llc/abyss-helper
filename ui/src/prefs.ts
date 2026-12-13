// Тема и язык: применяются к окну сразу после чтения настроек и при каждом их изменении.
import type { Settings, Theme } from './types';
import { resolveLang, setLang } from './i18n';

let mq: MediaQueryList | null = null;
let last: Theme | undefined;
/** Последняя применённая настройка темы (для смены маршрута overlay ↔ main в браузере). */
export const lastTheme = () => last;
let mqOn: (() => void) | null = null;

/** Тема главного окна: data-theme на <html>. Оверлей — всегда тёмное стекло. «system» — по ОС, с подпиской. */
export function applyTheme(theme: Theme | undefined) {
  last = theme;
  const root = document.documentElement;
  const overlay = location.hash.startsWith('#/overlay') || location.hash.startsWith('#/thumb'); // и миниатюры мультибокса
  const want: Theme = overlay ? 'dark' : theme === 'light' || theme === 'system' ? theme : 'dark';
  if (mq && mqOn) { mq.removeEventListener('change', mqOn); mqOn = null; }
  root.dataset.themePref = want;
  if (want !== 'system') { root.dataset.theme = want; return; }
  mq ??= window.matchMedia('(prefers-color-scheme: dark)');
  mqOn = () => { root.dataset.theme = mq!.matches ? 'dark' : 'light'; };
  mqOn();
  mq.addEventListener('change', mqOn);
}

/** Язык и тема из настроек. */
export function applyPrefs(s: Pick<Settings, 'theme' | 'language'> | null | undefined) {
  setLang(resolveLang(s?.language));
  applyTheme(s?.theme);
}
