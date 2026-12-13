// Окно-миниатюра мультибокса (`#/thumb?label=mbthumb-…`). Картинку окна EVE рисует DWM поверх области `.mt-slot`
// (её место сообщаем в Rust), поэтому подписи — в полосах сверху и снизу, рамка — вокруг.
// Клик — сделать это окно EVE активным (одно переключение), перетаскивание — переместить, угол — размер.
// Программа НИКОГДА не отправляет в клиенты EVE клавиши, клики или движение курсора.
import { useEffect, useRef, useState, type MouseEvent as RMouseEvent } from 'react';
import type { EveWindow, MbState } from '../types';
import { mbThumbClick, mbThumbDrag, mbThumbResize, mbThumbSlot, subscribeMbState } from '../api';
import { t } from '../i18n';
import { fmtNum } from './fmt';
import '../styles/multibox.css';

const labelFromHash = () => new URLSearchParams(location.hash.split('?')[1] ?? '').get('label') ?? '';

export default function Thumb() {
  const label = labelFromHash();
  const [st, setSt] = useState<MbState | null>(null);
  useEffect(() => subscribeMbState(setSt), []);
  const w: EveWindow | undefined = st?.windows.find((x) => x.thumb === label);
  const slot = useRef<HTMLDivElement>(null);

  // область миниатюры → Rust (физические пиксели)
  useEffect(() => {
    const el = slot.current;
    if (!el) return;
    let last = '';
    const report = () => {
      const r = el.getBoundingClientRect();
      const k = window.devicePixelRatio || 1;
      const rect = { x: Math.round(r.left * k), y: Math.round(r.top * k), w: Math.round(r.width * k), h: Math.round(r.height * k) };
      const key = JSON.stringify(rect);
      if (key !== last) { last = key; mbThumbSlot(rect).catch(() => {}); }
    };
    report();
    const ro = new ResizeObserver(report);
    ro.observe(el);
    window.addEventListener('resize', report);
    return () => { ro.disconnect(); window.removeEventListener('resize', report); };
  }, [st?.labels, !!w]);

  const locked = !!st?.locked;
  // клик без движения — активировать окно EVE; сдвиг > 4 px — перетаскивание окна-миниатюры (если не закреплено)
  const onDown = (e: RMouseEvent) => {
    if (e.button !== 0) return;
    const x0 = e.screenX, y0 = e.screenY;
    let moved = false;
    const move = (ev: MouseEvent) => {
      if (moved || locked) return;
      if (Math.abs(ev.screenX - x0) + Math.abs(ev.screenY - y0) > 4) {
        moved = true;
        cleanup();
        mbThumbDrag().catch(() => {});
      }
    };
    const up = () => {
      cleanup();
      if (!moved) mbThumbClick(label).catch(() => {});
    };
    const cleanup = () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
  };

  const c = w?.combat ?? null;
  const alert = !!c && (c.hit || c.scram || c.neut);
  const labels = st?.labels ?? true;
  const cls = ['mt', w?.active ? 'active' : '', labels && alert ? 'alert' : '', labels ? '' : 'bare', locked ? 'locked' : ''].filter(Boolean).join(' ');
  const name = w ? (w.name ?? t('mb.login')) : '…';

  return (
    <div className={cls} style={{ ['--op' as string]: String(st?.opacity ?? 0.9) }} onMouseDown={onDown} data-testid="thumb" title={w?.title}>
      {labels && (
        <div className="mt-top">
          {w?.order != null && <span className="mt-ord num" data-testid="mt-ord" title={t('mb.order_title')}>{w.order}</span>}
          <b className="mt-name" data-testid="mt-name">{name}</b>
          {c?.scram && <span className="mt-flag scram" data-testid="mt-scram">{t('mb.scram')}</span>}
          {c?.neut && <span className="mt-flag neut" data-testid="mt-neut">{t('mb.neut')}</span>}
          {c && c.hit && <span className="mt-in num" data-testid="mt-in">−{fmtNum(c.in_dps)}/{t('mb.s')}</span>}
          {c && c.out_dps > 0 && <span className="mt-dps num" data-testid="mt-dps" title={t('mb.dps_title')}>{fmtNum(c.out_dps)}/{t('mb.s')}</span>}
        </div>
      )}
      <div className="mt-slot" ref={slot} data-testid="mt-slot">
        {w?.minimized && <span className="mt-min">{t('mb.minimized')}</span>}
      </div>
      {labels && (
        <div className="mt-bot" data-testid="mt-bot">
          {c?.target ? (
            <>
              <span className="mt-tgt" data-testid="mt-target">⌖ {c.target}</span>
              <b className="mt-sec num" data-testid="mt-sec" title={t('mb.sec_title')}>{t('mb.sec', { n: c.target_s })}</b>
              {c.other_target && <span className="mt-other" data-testid="mt-other">{t('mb.other_target')}</span>}
            </>
          ) : c ? <span className="mt-idle">{t('mb.no_target')}</span> : null}
        </div>
      )}
      {!locked && <i className="mt-grip" data-testid="mt-grip" title={t('mb.resize')} onMouseDown={(e) => { e.stopPropagation(); if (e.button === 0) mbThumbResize().catch(() => {}); }} />}
    </div>
  );
}
