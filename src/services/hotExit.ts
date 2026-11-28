// 未保存バッファの退避と復元（Hot Exit: ED-06）

export type HotExitDraft = {
  content: string;
  baseRevision: string;
  updatedAt: number;
  untitled?: boolean;
};

export type SaveHotExitResult = 'saved' | 'too_large' | 'evicted' | 'storage_error';

const STORAGE_KEY = 'sdedit.hotExit.v1';
export const MAX_HOT_EXIT_BYTES = 512 * 1024;
export const MAX_HOT_EXIT_DRAFTS = 20;

function readStore(): Record<string, HotExitDraft> {
  try {
    if (typeof localStorage === 'undefined') return {};
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    return parsed as Record<string, HotExitDraft>;
  } catch {
    return {};
  }
}

function writeStore(store: Record<string, HotExitDraft>): boolean {
  try {
    if (typeof localStorage === 'undefined') return false;
    const keys = Object.keys(store);
    if (!keys.length) {
      localStorage.removeItem(STORAGE_KEY);
      return true;
    }
    localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
    return true;
  } catch {
    // ストレージ容量超過時は既存の保存を壊さず無視する
    return false;
  }
}

export function readHotExitDraft(filePath: string): HotExitDraft | undefined {
  const entry = readStore()[filePath];
  if (!entry || typeof entry.content !== 'string' || typeof entry.baseRevision !== 'string') {
    return undefined;
  }
  return entry;
}

export function saveHotExitDraft(
  filePath: string,
  content: string,
  baseRevision: string,
  untitled = false,
): SaveHotExitResult {
  if (content.length > MAX_HOT_EXIT_BYTES) return 'too_large';
  const store = readStore();
  store[filePath] = untitled
    ? { content, baseRevision, updatedAt: Date.now(), untitled: true }
    : { content, baseRevision, updatedAt: Date.now() };
  const entries = Object.entries(store);
  if (entries.length > MAX_HOT_EXIT_DRAFTS) {
    entries.sort((a, b) => (b[1].updatedAt ?? 0) - (a[1].updatedAt ?? 0));
    const trimmed = Object.fromEntries(entries.slice(0, MAX_HOT_EXIT_DRAFTS));
    return writeStore(trimmed) ? 'evicted' : 'storage_error';
  }
  return writeStore(store) ? 'saved' : 'storage_error';
}

export function clearHotExitDraft(filePath: string) {
  const store = readStore();
  if (!(filePath in store)) return;
  delete store[filePath];
  writeStore(store);
}

export function renameHotExitDraft(oldPath: string, newPath: string) {
  if (oldPath === newPath) return;
  const store = readStore();
  if (!(oldPath in store)) return;
  store[newPath] = store[oldPath];
  delete store[oldPath];
  writeStore(store);
}
