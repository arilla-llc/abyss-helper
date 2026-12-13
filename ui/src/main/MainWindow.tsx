import { DonateLink } from './Donate';
import { useEffect, useState, type ReactNode } from 'react';
import { useSnapshot } from '../common';
import { overlayVisible, setOverlayVisible, subscribeMainTab, subscribeOverlayVisible } from '../api';
import { IconActivity, IconChart, IconGlobe, IconList, IconOverlay, IconSettings, IconWindows } from '../icons';
import NowTab from './NowTab';
import RunsTab from './RunsTab';
import StatsTab from './StatsTab';
import SettingsTab from './SettingsTab';
import MultiboxTab from '../multibox/MultiboxTab';
import SystemsTab from './SystemsTab';
import { t as tr } from '../i18n';
import '../styles/main.css';

/** Подпись вкладки. */
export const tabLabel = (id: string) => tr(`nav.${id}`);

type Tab = 'now' | 'runs' | 'stats' | 'systems' | 'multibox' | 'settings';
const TABS: { id: Tab; icon: ReactNode }[] = [
  { id: 'now', icon: <IconActivity size={18} /> },
  { id: 'runs', icon: <IconList size={18} /> },
  { id: 'stats', icon: <IconChart size={18} /> },
  { id: 'systems', icon: <IconGlobe size={18} /> },
  { id: 'multibox', icon: <IconWindows size={18} /> },
  { id: 'settings', icon: <IconSettings size={18} /> },
];

const tabFromHash = (): Tab => {
  const t = location.hash.split('?')[0].split('/')[2] as Tab | undefined;
  return t && TABS.some((x) => x.id === t) ? t : 'now';
};

export default function MainWindow() {
  const snap = useSnapshot();
  const [tab, setTab] = useState<Tab>(tabFromHash());
  useEffect(() => {
    const on = () => setTab(tabFromHash());
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  // оверлей просит открыть вкладку (например, «EVE API не подключён — открыть»)
  useEffect(() => subscribeMainTab((t) => { if (TABS.some((x) => x.id === t)) go(t as Tab); }), []); // eslint-disable-line react-hooks/exhaustive-deps
  const go = (t: Tab) => { history.replaceState(null, '', `${location.pathname}${location.search}#/main/${t}`); setTab(t); };
  const liveCount = snap?.chars.filter((c) => c.run).length ?? 0;
  const [ovShown, setOvShown] = useState(true);
  useEffect(() => {
    overlayVisible().then(setOvShown).catch(() => {});
    return subscribeOverlayVisible(setOvShown);
  }, []);
  const toggleOverlay = () => { const v = !ovShown; setOvShown(v); setOverlayVisible(v).catch(() => setOvShown(!v)); };

  return (
    <div className="app">
      <nav className="side">
        <div className="brand">
          <i className="logo" />
          <div><b>Abyss</b><span>Helper</span></div>
        </div>
        {TABS.map((t) => (
          <button key={t.id} className={`nav${tab === t.id ? ' active' : ''}`} onClick={() => go(t.id)}>
            {t.icon}
            <span>{tabLabel(t.id)}</span>
            {t.id === 'now' && liveCount > 0 && <i className="badge">{liveCount}</i>}
          </button>
        ))}
        <div className="side-foot">
          <button className="nav small" onClick={toggleOverlay} title={tr('nav.overlay_title')}>
            <IconOverlay size={16} /><span>{ovShown ? tr('nav.overlay_hide') : tr('nav.overlay_show')}</span>
          </button>
          <div className={`logs-state${snap && !snap.logs_ok ? ' bad' : ''}`}>
            <i />{snap ? (snap.logs_ok ? tr('nav.logs_ok') : tr('nav.logs_bad')) : '…'}
          </div>
          <DonateLink />
        </div>
      </nav>
      <main className="content">
        {tab === 'now' && <NowTab snap={snap} onSettings={() => go('settings')} />}
        {tab === 'runs' && <RunsTab />}
        {tab === 'stats' && <StatsTab onSettings={() => go('settings')} />}
        {tab === 'systems' && <SystemsTab />}
        {tab === 'multibox' && <MultiboxTab />}
        {tab === 'settings' && <SettingsTab snap={snap} />}
      </main>
    </div>
  );
}

export function PageHead({ title, sub, right }: { title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <header className="page-head">
      <div>
        <h1>{title}</h1>
        {sub && <p>{sub}</p>}
      </div>
      {right && <div className="page-head-right">{right}</div>}
    </header>
  );
}

export function Segmented<T extends string | number>({ value, options, onChange }: { value: T; options: { v: T; label: string }[]; onChange: (v: T) => void }) {
  return (
    <div className="seg">
      {options.map((o) => (
        <button key={String(o.v)} className={o.v === value ? 'on' : ''} onClick={() => onChange(o.v)}>{o.label}</button>
      ))}
    </div>
  );
}
