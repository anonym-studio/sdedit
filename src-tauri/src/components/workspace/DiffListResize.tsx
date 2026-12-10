import { useRef } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { clampListHeight, minimumListHeight } from '../../services/diffListSize';

/** The border under the file list. Drag or use the arrow keys; double-click returns to automatic height. */
export function DiffListResize({ height, onResize }: { height?: number; onResize: (height?: number) => void }) {
  const labels = useDisplayLanguage();
  const drag = useRef<{ y: number; height: number } | null>(null);
  const measure = (handle: HTMLElement) => ({
    list: handle.previousElementSibling?.clientHeight ?? minimumListHeight,
    panel: handle.parentElement?.clientHeight ?? 0,
  });

  return (
    <div className="diff-list-resize" role="separator" aria-label={labels.resizeFileList}
      aria-orientation="horizontal" aria-valuemin={minimumListHeight} aria-valuenow={height ?? minimumListHeight} tabIndex={0}
      onPointerDown={event => {
        if (event.button !== 0) return;
        drag.current = { y: event.clientY, height: measure(event.currentTarget).list };
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={event => {
        if (!drag.current) return;
        onResize(clampListHeight(drag.current.height + event.clientY - drag.current.y, measure(event.currentTarget).panel));
      }}
      onLostPointerCapture={() => { drag.current = null; }}
      onDoubleClick={() => onResize(undefined)}
      onKeyDown={event => {
        const { list, panel } = measure(event.currentTarget);
        const sizes: Record<string, number> = { ArrowUp: list - 16, ArrowDown: list + 16, Home: minimumListHeight, End: panel };
        if (!Object.hasOwn(sizes, event.key)) return;
        event.preventDefault();
        onResize(clampListHeight(sizes[event.key], panel));
      }} />
  );
}
