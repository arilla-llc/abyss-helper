import { useEffect, useState } from 'react';
import Overlay from './overlay/Overlay';
import MainWindow from './main/MainWindow';
import { isTauri } from './api';
import { useLang } from './i18n';
import { applyTheme, lastTheme } from './prefs';

function route(): 'overlay' | 'main' {
  return location.hash.startsWith('#/overlay') ? 'overlay' : 'main';
}

export default function App() {
  const [r, setR] = useState(route());
  // смена языка перерисовывает всё заново (тексты берутся из t() во время отрисовки)
  const lang = useLang();
  useEffect(() => {
    const on = () => setR(route());
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  useEffect(() => {
    document.documentElement.dataset.route = r;
    document.documentElement.dataset.env = isTauri ? 'tauri' : 'browser';
    applyTheme(lastTheme()); // оверлей — всегда тёмный
  }, [r]);
  return r === 'overlay' ? <Overlay key={lang} /> : <MainWindow key={lang} />;
}
