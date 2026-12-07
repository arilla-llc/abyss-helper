import { useEffect, useState } from 'react';
import type { Settings, Snapshot } from '../types';
import { exportRuns, getSettings, isTauri, saveSettings, setLogsDir } from '../api';
import { IconCheck, IconDownload, IconFolder, IconLayers, IconOverlay, IconShare } from '../icons';
import { PageHead } from './MainWindow';
import { EsiSection, FittingsSection } from './EsiSettings';

export default function SettingsTab({ snap }: { snap: Snapshot | null }) {
  const [s, setS] = useState<Settings | null>(null);
  const [path, setPath] = useState('');
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    getSettings().then((v) => { setS(v); setPath(v.logs_dir ?? ''); }).catch(() => {});
  }, []);

  const flash = (msg: string) => { setSaved(msg); setTimeout(() => setSaved(null), 2200); };

  const savePath = async () => {
    const p = path.trim();
    await setLogsDir(p);
    // держим локальную копию настроек в актуальном виде, иначе следующее сохранение
    // (например, ползунок прозрачности) вернёт старый путь
    setS((cur) => (cur ? { ...cur, logs_dir: p || null } : cur));
    flash('Путь сохранён');
  };

  const setOpacity = (v: number) => {
    if (!s) return;
    const next = { ...s, overlay_opacity: v };
    setS(next);
    saveSettings(next).catch(() => {});
  };

  const doExport = async () => {
    const json = await exportRuns();
    const blob = new Blob([json], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `abyss-runs-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    flash('Файл сохранён');
  };

  return (
    <div className="page narrow">
      <PageHead title="Настройки" right={saved && <span className="toast"><IconCheck size={14} />{saved}</span>} />

      <section className="card setting">
        <div className="set-ico"><IconFolder size={18} /></div>
        <div className="set-body">
          <h3>Папка логов EVE</h3>
          <p>Внутри должны быть <code>Chatlogs</code> и <code>Gamelogs</code>. По умолчанию — <code>Documents\EVE\logs</code>.</p>
          <div className="field-row">
            <input className="input mono" value={path} onChange={(e) => setPath(e.target.value)} placeholder="C:\Users\…\Documents\EVE\logs" spellCheck={false} />
            <button className="btn primary" onClick={savePath} disabled={!path.trim() || path === s?.logs_dir}>Сохранить</button>
          </div>
          {snap && (
            <span className={`hint ${snap.logs_ok ? 'ok' : 'bad'}`}><i />{snap.logs_ok ? 'Логи найдены и читаются' : 'Логи не найдены по этому пути'}</span>
          )}
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconOverlay size={18} /></div>
        <div className="set-body">
          <h3>Оверлей</h3>
          <p>Плотность фона карточки поверх игры. Клики сквозь окно — <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>A</kbd>.</p>
          <div className="field-row">
            <input type="range" className="range" min={0.3} max={1} step={0.01} value={s?.overlay_opacity ?? 0.9}
              onChange={(e) => setOpacity(Number(e.target.value))}
              style={{ ['--p' as string]: `${(((s?.overlay_opacity ?? 0.9) - 0.3) / 0.7) * 100}%` }} />
            <span className="num range-val">{Math.round((s?.overlay_opacity ?? 0.9) * 100)}%</span>
          </div>
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconLayers size={18} /></div>
        <div className="set-body">
          <h3>Точный лут забега по трюму</h3>
          <p>Перед заходом и после выхода выделите всё в трюме и нажмите <kbd>Ctrl</kbd> <kbd>C</kbd> — разница копий и есть лут забега.
            Приложение читает только текст из буфера обмена и только пока запущено; содержимое никуда не отправляется. Расходники (заряды, паста) не учитываются.</p>
          <div className="toggles">
            <label className="toggle">
              <input type="checkbox" checked={s?.cargo_clipboard !== false}
                onChange={(e) => { if (!s) return; const next = { ...s, cargo_clipboard: e.target.checked }; setS(next); saveSettings(next).catch(() => {}); }} />
              <span className="sw" />Читать трюм из буфера обмена (Ctrl+C)
            </label>
          </div>
        </div>
      </section>

      <section className="card setting">
        <div className="set-ico"><IconShare size={18} /></div>
        <div className="set-body">
          <h3>Обмен результатами <span className="soon">скоро</span></h3>
          <p>Сравнение времени с другими пилотами. Пока можно выгрузить забеги в файл.</p>
          <div className="toggles disabled">
            <label className="toggle"><input type="checkbox" checked={s?.sharing_enabled ?? false} disabled readOnly /><span className="sw" />Отправлять забеги на сервер</label>
            <label className="toggle"><input type="checkbox" checked={s?.share_anonymous ?? true} disabled readOnly /><span className="sw" />Анонимно, без имени персонажа</label>
            <input className="input mono" value={s?.share_server ?? ''} placeholder="https://…" disabled readOnly />
          </div>
          <div className="field-row">
            <button className="btn" onClick={doExport}><IconDownload size={15} />Экспорт забегов в JSON</button>
          </div>
        </div>
      </section>

      <EsiSection settings={s} now={snap?.now} onSaved={setS} flash={flash} />
      <FittingsSection />

      <p className="foot-note muted">{isTauri ? 'Abyss Helper' : 'Демо-режим: данные ненастоящие'}</p>
    </div>
  );
}
