export type WorksetMeta = {
  id: string;
  name: string;
};

export const MAX_WORKSET_NAME_LENGTH = 40;

// 前後の空白を除き 1〜40 文字に収める。空なら元の名前に戻す。
export function normalizeWorksetName(raw: string, fallback: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return fallback;
  return Array.from(trimmed).slice(0, MAX_WORKSET_NAME_LENGTH).join('');
}

// 既存の名前と重ならない連番名（例: "Group 2" / "グループ 2"）を作る。
export function nextWorksetName(existingNames: readonly string[], prefix: string): string {
  const used = new Set(existingNames.map(name => name.trim()));
  let index = Math.max(1, existingNames.length + 1);
  while (used.has(`${prefix} ${index}`)) {
    index += 1;
  }
  return `${prefix} ${index}`;
}

export function reorderWorksets<T extends WorksetMeta>(
  worksets: readonly T[],
  id: string,
  direction: 'left' | 'right',
): T[] {
  const index = worksets.findIndex(item => item.id === id);
  if (index === -1) return [...worksets];
  const target = direction === 'left' ? index - 1 : index + 1;
  if (target < 0 || target >= worksets.length) return [...worksets];
  const copy = [...worksets];
  const [moved] = copy.splice(index, 1);
  copy.splice(target, 0, moved);
  return copy;
}

export function nextActiveWorksetAfterRemove<T extends WorksetMeta>(
  worksets: readonly T[],
  removedId: string,
  currentActiveId: string,
): string | undefined {
  if (worksets.length <= 1) return currentActiveId;
  const index = worksets.findIndex(item => item.id === removedId);
  if (index === -1) return currentActiveId;
  if (currentActiveId !== removedId) return currentActiveId;
  const remaining = worksets.filter(item => item.id !== removedId);
  return remaining[Math.min(index, remaining.length - 1)]?.id;
}

export function adjacentWorksetId<T extends WorksetMeta>(
  worksets: readonly T[],
  currentActiveId: string,
  previous: boolean,
): string | undefined {
  if (worksets.length <= 1) return currentActiveId;
  const index = worksets.findIndex(item => item.id === currentActiveId);
  if (index === -1) return worksets[0]?.id;
  const offset = previous ? -1 : 1;
  return worksets[(index + offset + worksets.length) % worksets.length]?.id;
}

export class WorksetVisibility {
  private visible: boolean;
  private listeners = new Set<() => void>();

  constructor(initialVisible: boolean) {
    this.visible = initialVisible;
  }

  isVisible = () => this.visible;

  setVisible(next: boolean) {
    if (this.visible === next) return;
    this.visible = next;
    for (const listener of this.listeners) listener();
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };
}
