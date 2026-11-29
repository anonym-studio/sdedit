import { useRef } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';

const minimum = 130;
const maximum = 360;

export function SidebarResize({ width, onResize }: { width: number; onResize: (width: number) => void }) {
  const labels = useDisplayLanguage();
  const drag = useRef<{ x: number; width: number } | null>(null);
  const resize = (value: number) => onResize(Math.max(minimum, Math.min(maximum, value)));

  return (
    <div className="sidebar-resize" role="separator" aria-label={labels.resizeExplorer}
      aria-orientation="vertical" aria-controls="explorer" aria-valuemin={minimum}
      aria-valuemax={maximum} aria-valuenow={width} tabIndex={0}
      onPointerDown={event => {
        if (event.button !== 0) return;
        drag.current = { x: event.clientX, width: event.currentTarget.previousElementSibling?.clientWidth ?? width };
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={event => {
        if (drag.current) resize(drag.current.width + event.clientX - drag.current.x);
      }}
      onLostPointerCapture={() => { drag.current = null; }}
      onKeyDown={event => {
        const sizes: Record<string, number> = {
          ArrowLeft: width - 16, ArrowRight: width + 16, Home: minimum, End: maximum,
        };
        if (!Object.hasOwn(sizes, event.key)) return;
        event.preventDefault();
        resize(sizes[event.key]);
      }} />
  );
}
