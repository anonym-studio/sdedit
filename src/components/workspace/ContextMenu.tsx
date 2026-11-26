import { useLayoutEffect, useRef, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';

export type ContextMenuState = {
  x: number;
  y: number;
  anchor: HTMLElement;
  items: { label: string; run(): void; disabled?: boolean }[];
};

export function menuAt(event: MouseEvent<HTMLElement>, items: ContextMenuState['items']): ContextMenuState {
  event.preventDefault();
  event.stopPropagation();
  const bounds = event.currentTarget.getBoundingClientRect();
  return {
    x: event.clientX || bounds.left,
    y: event.clientY || bounds.bottom,
    anchor: event.currentTarget,
    items,
  };
}

export function ContextMenu({ menu, dismiss }: { menu: ContextMenuState; dismiss(): void }) {
  const element = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const popup = element.current;
    if (!popup) return;
    popup.style.left = Math.max(4, Math.min(menu.x, window.innerWidth - popup.offsetWidth - 4)) + 'px';
    popup.style.top = Math.max(4, Math.min(menu.y, window.innerHeight - popup.offsetHeight - 4)) + 'px';
    (popup.querySelector<HTMLButtonElement>('button:not(:disabled)') ?? popup).focus();
    const outside = (event: PointerEvent) => { if (!popup.contains(event.target as Node)) dismiss(); };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', dismiss);
    window.addEventListener('resize', dismiss);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('blur', dismiss);
      window.removeEventListener('resize', dismiss);
    };
  }, [menu]);

  function close() {
    dismiss();
    menu.anchor.focus({ preventScroll: true });
  }

  return createPortal(<div className="work-context-menu" ref={element} role="menu" aria-label="Context actions" tabIndex={-1}
    onKeyDown={event => {
      if (event.key === 'Escape' || event.key === 'Tab') {
        event.stopPropagation();
        event.preventDefault();
        close();
      } else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
        event.preventDefault();
        const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'));
        const current = buttons.findIndex(button => button === document.activeElement);
        const offset = event.key === 'ArrowDown' ? 1 : -1;
        const next = event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1
          : (current + offset + buttons.length) % buttons.length;
        buttons[next]?.focus();
      }
    }}>
    {menu.items.map(item => <button type="button" key={item.label} role="menuitem" disabled={item.disabled}
      onClick={() => { close(); item.run(); }}>{item.label}</button>)}
  </div>, document.body);
}

export async function copyText(text: string) {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch {
      // WebView clipboard availability varies by platform.
    }
  }
  const previous = document.activeElement;
  const input = document.createElement('textarea');
  input.value = text;
  input.style.cssText = 'position:fixed;top:0;left:-10000px';
  document.body.append(input);
  try {
    input.select();
    if (!document.execCommand('copy')) throw new Error('Could not copy to the clipboard.');
  } finally {
    input.remove();
    if (previous instanceof HTMLElement) previous.focus();
  }
}
