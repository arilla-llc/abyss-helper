import { useCallback, useRef, useState, type ReactNode, type MouseEvent } from 'react';

type TipState = { x: number; y: number; content: ReactNode } | null;

/** Лёгкий тултип для SVG/HTML-графиков. Контейнер должен быть position: relative. */
export function useTip() {
  const [tip, setTip] = useState<TipState>(null);
  const ref = useRef<HTMLDivElement>(null);
  const bind = useCallback((content: ReactNode) => ({
    onMouseMove: (e: MouseEvent) => {
      const r = ref.current?.getBoundingClientRect();
      if (!r) return;
      setTip({ x: e.clientX - r.left, y: e.clientY - r.top, content });
    },
    onMouseLeave: () => setTip(null),
  }), []);
  const node = tip ? (
    <div className="tip" style={{ left: tip.x, top: tip.y }}>{tip.content}</div>
  ) : null;
  return { ref, bind, node };
}
