import { Check, ChevronRight } from 'lucide-react';
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';
import {
  computeMenuPosition,
  computeSubmenuPosition,
  isSeparatorItem,
  isSubmenuItem,
  nextFocusableIndex,
  normalizeContextMenuItems,
  type ContextMenuItem,
  type MenuRect,
} from '../../services/contextMenuModel';
import { useDisplayLanguage } from '../../services/displayLanguage';

export type {
  ContextMenuActionItem,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSubmenuItem,
} from '../../services/contextMenuModel';

export type ContextMenuState = {
  x: number;
  y: number;
  anchor: HTMLElement;
  items: ContextMenuItem[];
};

export function menuAt(
  event: MouseEvent<HTMLElement>,
  items: ContextMenuItem[],
  anchor: HTMLElement = event.currentTarget,
): ContextMenuState {
  event.preventDefault();
  event.stopPropagation();
  const bounds = anchor.getBoundingClientRect();
  return {
    x: event.clientX || bounds.left,
    y: event.clientY || bounds.bottom,
    anchor,
    items,
  };
}

type AnchorSpec =
  | { kind: 'point'; x: number; y: number }
  | { kind: 'rect'; rect: MenuRect };

type OpenSubmenu = {
  id: string;
  rect: MenuRect;
  focusFirst: boolean;
  openToken: number;
};

function MenuPanel({
  items,
  anchor,
  ariaLabel,
  autoFocusFirst,
  focusToken,
  onCloseAll,
  onCloseSubmenu,
}: {
  items: ContextMenuItem[];
  anchor: AnchorSpec;
  ariaLabel: string;
  autoFocusFirst: boolean;
  focusToken: number;
  onCloseAll(): void;
  onCloseSubmenu?(): void;
}) {
  const popupRef = useRef<HTMLDivElement>(null);
  const buttonRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const [openSubmenu, setOpenSubmenu] = useState<OpenSubmenu>();
  const openTokenRef = useRef(0);
  const hasChecks = useMemo(
    () => items.some(item => !isSeparatorItem(item) && !isSubmenuItem(item) && item.checked !== undefined),
    [items],
  );

  useEffect(() => {
    setOpenSubmenu(undefined);
  }, [items]);

  useLayoutEffect(() => {
    const popup = popupRef.current;
    if (!popup) return;
    const position = anchor.kind === 'point'
      ? computeMenuPosition({
          anchorX: anchor.x,
          anchorY: anchor.y,
          menuWidth: popup.offsetWidth,
          menuHeight: popup.offsetHeight,
          viewportWidth: window.innerWidth,
          viewportHeight: window.innerHeight,
        })
      : computeSubmenuPosition({
          parentRect: anchor.rect,
          submenuWidth: popup.offsetWidth,
          submenuHeight: popup.offsetHeight,
          viewportWidth: window.innerWidth,
          viewportHeight: window.innerHeight,
        });
    popup.style.left = `${position.left}px`;
    popup.style.top = `${position.top}px`;
  }, [anchor, items]);

  useLayoutEffect(() => {
    if (!autoFocusFirst) return;
    const firstIndex = nextFocusableIndex(items, -1, 'first');
    if (firstIndex >= 0) {
      buttonRefs.current[firstIndex]?.focus();
    } else {
      popupRef.current?.focus();
    }
  }, [autoFocusFirst, focusToken, items]);

  function openSubmenuFor(itemId: string, index: number, focusFirst: boolean) {
    const button = buttonRefs.current[index];
    if (!button) return;
    const rect = button.getBoundingClientRect();
    openTokenRef.current += 1;
    setOpenSubmenu({
      id: itemId,
      rect: { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom },
      focusFirst,
      openToken: openTokenRef.current,
    });
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Tab') {
      event.stopPropagation();
      event.preventDefault();
      onCloseAll();
      return;
    }
    if (event.key === 'Escape') {
      event.stopPropagation();
      event.preventDefault();
      if (onCloseSubmenu) onCloseSubmenu();
      else onCloseAll();
      return;
    }
    if (event.key === 'ArrowLeft' && onCloseSubmenu) {
      event.stopPropagation();
      event.preventDefault();
      onCloseSubmenu();
      return;
    }

    const currentIndex = buttonRefs.current.findIndex(button => button === document.activeElement);
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp' || event.key === 'Home' || event.key === 'End') {
      event.stopPropagation();
      event.preventDefault();
      const direction = event.key === 'ArrowDown'
        ? 'next'
        : event.key === 'ArrowUp'
          ? 'prev'
          : event.key === 'Home'
            ? 'first'
            : 'last';
      const nextIndex = nextFocusableIndex(items, currentIndex, direction);
      if (nextIndex >= 0) {
        const nextItem = items[nextIndex];
        if (openSubmenu && nextItem.id !== openSubmenu.id) {
          setOpenSubmenu(undefined);
        }
        buttonRefs.current[nextIndex]?.focus();
      }
      return;
    }

    if (currentIndex >= 0) {
      const currentItem = items[currentIndex];
      if (event.key === 'ArrowRight' && isSubmenuItem(currentItem) && !currentItem.disabled) {
        event.stopPropagation();
        event.preventDefault();
        openSubmenuFor(currentItem.id, currentIndex, true);
      }
    }
  }

  const activeSubmenuIndex = openSubmenu
    ? items.findIndex(item => item.id === openSubmenu.id && isSubmenuItem(item) && !item.disabled)
    : -1;
  const activeSubmenuItem = activeSubmenuIndex >= 0 ? items[activeSubmenuIndex] : undefined;

  return (
    <>
      <div
        className="work-context-menu"
        ref={popupRef}
        role="menu"
        aria-label={ariaLabel}
        tabIndex={-1}
        onKeyDown={handleKeyDown}
      >
        {items.map((item, index) => {
          if (isSeparatorItem(item)) {
            return <div key={item.id} className="work-context-menu-separator" role="separator" />;
          }
          if (isSubmenuItem(item)) {
            const isOpen = openSubmenu?.id === item.id;
            return (
              <button
                type="button"
                key={item.id}
                ref={node => { buttonRefs.current[index] = node; }}
                className="work-context-menu-item"
                role="menuitem"
                aria-haspopup="menu"
                aria-expanded={isOpen}
                data-submenu-open={isOpen ? 'true' : undefined}
                disabled={item.disabled}
                onMouseEnter={() => {
                  if (!item.disabled) openSubmenuFor(item.id, index, false);
                }}
                onClick={event => {
                  event.stopPropagation();
                  if (!item.disabled) openSubmenuFor(item.id, index, event.detail === 0);
                }}
              >
                {hasChecks && <span className="work-context-menu-check" aria-hidden="true" />}
                <span className="work-context-menu-label">{item.label}</span>
                <ChevronRight className="work-context-menu-arrow" size={13} aria-hidden="true" />
              </button>
            );
          }
          const hasCheck = item.checked !== undefined;
          return (
            <button
              type="button"
              key={item.id}
              ref={node => { buttonRefs.current[index] = node; }}
              className="work-context-menu-item"
              role={hasCheck ? 'menuitemcheckbox' : 'menuitem'}
              aria-checked={hasCheck ? item.checked : undefined}
              disabled={item.disabled}
              onMouseEnter={() => {
                if (openSubmenu) setOpenSubmenu(undefined);
              }}
              onClick={() => {
                onCloseAll();
                item.run();
              }}
            >
              {hasChecks && (
                <span className="work-context-menu-check" aria-hidden="true">
                  {item.checked ? <Check size={12} /> : null}
                </span>
              )}
              <span className="work-context-menu-label">{item.label}</span>
              {item.shortcut && <kbd className="work-context-menu-shortcut">{item.shortcut}</kbd>}
            </button>
          );
        })}
      </div>
      {openSubmenu && activeSubmenuItem && isSubmenuItem(activeSubmenuItem) && (
        <MenuPanel
          items={activeSubmenuItem.items}
          anchor={{ kind: 'rect', rect: openSubmenu.rect }}
          ariaLabel={activeSubmenuItem.label}
          autoFocusFirst={openSubmenu.focusFirst}
          focusToken={openSubmenu.openToken}
          onCloseAll={onCloseAll}
          onCloseSubmenu={() => {
            const triggerIndex = activeSubmenuIndex;
            setOpenSubmenu(undefined);
            if (triggerIndex >= 0) {
              buttonRefs.current[triggerIndex]?.focus();
            }
          }}
        />
      )}
    </>
  );
}

export function ContextMenu({ menu, dismiss }: { menu: ContextMenuState; dismiss(): void }) {
  const labels = useDisplayLanguage();
  const layerRef = useRef<HTMLDivElement>(null);
  const normalizedItems = useMemo(() => normalizeContextMenuItems(menu.items), [menu.items]);
  const rootAnchor = useMemo<AnchorSpec>(() => ({ kind: 'point', x: menu.x, y: menu.y }), [menu.x, menu.y]);

  useEffect(() => {
    const outside = (event: PointerEvent) => {
      if (!layerRef.current?.contains(event.target as Node)) dismiss();
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', dismiss);
    window.addEventListener('resize', dismiss);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('blur', dismiss);
      window.removeEventListener('resize', dismiss);
    };
  }, [dismiss]);

  if (normalizedItems.length === 0) return null;

  function closeAll() {
    dismiss();
    menu.anchor.focus({ preventScroll: true });
  }

  return createPortal(
    <div className="work-context-menu-layer" ref={layerRef} onContextMenu={event => event.preventDefault()}>
      <MenuPanel
        items={normalizedItems}
        anchor={rootAnchor}
        ariaLabel={labels.contextActions}
        autoFocusFirst
        focusToken={0}
        onCloseAll={closeAll}
      />
    </div>,
    document.body,
  );
}

export function selectElementContents(element: HTMLElement | null) {
  if (!element) return;
  const selection = window.getSelection();
  if (!selection) return;
  const range = document.createRange();
  range.selectNodeContents(element);
  selection.removeAllRanges();
  selection.addRange(range);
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
