import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import { getSettings } from './api';
import { applyPrefs } from './prefs';
import './styles/base.css';

// Язык и тема — до первой отрисовки, чтобы окно не мигало чужим языком/светлой темой. Настройки не пришли
// за 1,5 с — рисуем по умолчанию (язык системы, тёмная тема) и применим, когда придут.
async function boot() {
  const settings = getSettings().catch(() => null);
  const first = await Promise.race([settings, new Promise<null>((r) => setTimeout(() => r(null), 1500))]);
  applyPrefs(first);
  if (!first) settings.then((s) => s && applyPrefs(s));
  ReactDOM.createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
boot();
