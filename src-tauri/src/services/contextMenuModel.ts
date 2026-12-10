export type ContextMenuSeparator = {
  type: 'separator';
  id: string;
};

export type ContextMenuActionItem = {
  type?: 'item';
  id: string;
  label: string;
  run(): void;
  disabled?: boolean;
  shortcut?: string;
  checked?: boolean;
};

export type ContextMenuSubmenuItem = {
  type: 'submenu';
  id: string;
  label: string;
  items: ContextMenuItem[];
  disabled?: boolean;
};

export type ContextMenuItem =
  | ContextMenuSeparator
  | ContextMenuActionItem
  | ContextMenuSubmenuItem;

export type MenuRect = {
  left: number;
  top: number;
  right: number;
  bottom: number;
};

export type MenuPosition = {
  left: number;
  top: number;
};

export type SubmenuPlacement = MenuPosition & {
  side: 'right' | 'left';
};

export function isSeparatorItem(item: ContextMenuItem): item is ContextMenuSeparator {
  return item.type === 'separator';
}

export function isSubmenuItem(item: ContextMenuItem): item is ContextMenuSubmenuItem {
  return item.type === 'submenu';
}

export function isFocusableMenuItem(item: ContextMenuItem): boolean {
  return !isSeparatorItem(item) && !item.disabled;
}

// 先頭・末尾・連続する区切り線を取り除き、空の子メニューを無効化する。
export function normalizeContextMenuItems(items: readonly ContextMenuItem[]): ContextMenuItem[] {
  const normalized: ContextMenuItem[] = [];
  for (const item of items) {
    if (isSeparatorItem(item)) {
      if (normalized.length === 0 || isSeparatorItem(normalized[normalized.length - 1])) {
        continue;
      }
      normalized.push(item);
      continue;
    }
    if (isSubmenuItem(item)) {
      const children = normalizeContextMenuItems(item.items);
      normalized.push({
        ...item,
        items: children,
        disabled: item.disabled || children.length === 0,
      });
      continue;
    }
    normalized.push(item);
  }
  while (normalized.length > 0 && isSeparatorItem(normalized[normalized.length - 1])) {
    normalized.pop();
  }
  return normalized;
}

export function nextFocusableIndex(
  items: readonly ContextMenuItem[],
  currentIndex: number,
  direction: 'next' | 'prev' | 'first' | 'last',
): number {
  const focusable: number[] = [];
  for (let i = 0; i < items.length; i += 1) {
    if (isFocusableMenuItem(items[i])) focusable.push(i);
  }
  if (focusable.length === 0) return -1;
  if (direction === 'first') return focusable[0];
  if (direction === 'last') return focusable[focusable.length - 1];
  const position = focusable.indexOf(currentIndex);
  if (position === -1) {
    return direction === 'next' ? focusable[0] : focusable[focusable.length - 1];
  }
  const offset = direction === 'next' ? 1 : -1;
  return focusable[(position + offset + focusable.length) % focusable.length];
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(value, max));
}

export function computeMenuPosition({
  anchorX,
  anchorY,
  menuWidth,
  menuHeight,
  viewportWidth,
  viewportHeight,
  padding = 4,
}: {
  anchorX: number;
  anchorY: number;
  menuWidth: number;
  menuHeight: number;
  viewportWidth: number;
  viewportHeight: number;
  padding?: number;
}): MenuPosition {
  const maxLeft = Math.max(padding, viewportWidth - menuWidth - padding);
  const maxTop = Math.max(padding, viewportHeight - menuHeight - padding);
  return {
    left: clamp(anchorX, padding, maxLeft),
    top: clamp(anchorY, padding, maxTop),
  };
}

export function computeSubmenuPosition({
  parentRect,
  submenuWidth,
  submenuHeight,
  viewportWidth,
  viewportHeight,
  padding = 4,
  overlap = 2,
}: {
  parentRect: MenuRect;
  submenuWidth: number;
  submenuHeight: number;
  viewportWidth: number;
  viewportHeight: number;
  padding?: number;
  overlap?: number;
}): SubmenuPlacement {
  const rightCandidate = parentRect.right - overlap;
  const leftCandidate = parentRect.left - submenuWidth + overlap;
  const fitsRight = rightCandidate + submenuWidth <= viewportWidth - padding;
  const fitsLeft = leftCandidate >= padding;
  const side: 'right' | 'left' = fitsRight || !fitsLeft ? 'right' : 'left';
  const rawLeft = side === 'right' ? rightCandidate : leftCandidate;
  const maxLeft = Math.max(padding, viewportWidth - submenuWidth - padding);
  const maxTop = Math.max(padding, viewportHeight - submenuHeight - padding);
  return {
    left: clamp(rawLeft, padding, maxLeft),
    top: clamp(parentRect.top - padding, padding, maxTop),
    side,
  };
}
