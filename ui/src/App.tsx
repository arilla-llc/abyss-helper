import { useEffect, useState } from 'react';
import Overlay from './overlay/Overlay';
import MainWindow from './main/MainWindow';
import { isTauri } from './api';

function route(): 'overlay' | 'main' {
  return location.hash.startsWith('#/overlay') ? 'overlay' : 'main';
}

export default function App() {
  const [r, setR] = useState(route());
  useEffect(() => {
    const on = () => setR(route());
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  useEffect(() => {
    document.documentElement.dataset.route = r;
    document.documentElement.dataset.env = isTauri ? 'tauri' : 'browser';
  }, [r]);
  return r === 'overlay' ? <Overlay /> : <MainWindow />;
}
