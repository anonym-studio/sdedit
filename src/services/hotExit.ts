// 未保存バッファの退避と復元（Hot Exit: ED-06）

export type HotExitDraft = {
  content: string;
  baseRevision: string;
  updatedAt: number;
};

const STORAGE_KEY = 'sdedit.hotExit.v1';
const MAX_DRAFT_BYTES = 512 * 1024;
const MAX_DRAFTS = 20;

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

function writeStore(store: Record<string, HotExitDraft>) {
  try {
    if (typeof localStorage === 'undefined') return;
    const keys = Object.keys(store);
    if (!keys.length) {
      localStorage.removeItem(STORAGE_KEY);
      return;
    }
    localStorage.setItem(STORAGE_KEY, JSON.stringify(store));
  } catch {
    // ストレージ容量超過時は既存の保存を壊さず無視する
  }
}

export function readHotExitDraft(filePath: string): HotExitDraft | undefined {
  const entry = readStore()[filePath];
  if (!entry || typeof entry.content !== 'string' || typeof entry.baseRevision !== 'string') {
    return undefined;
  }
  return entry;
}

export function saveHotExitDraft(filePath: string, content: string, baseRevision: string) {
  if (content.length > MAX_DRAFT_BYTES) return;
  const store = readStore();
  store[filePath] = { content, baseRevision, updatedAt: Date.now() };
  const entries = Object.entries(store);
  if (entries.length > MAX_DRAFTS) {
    entries.sort((a, b) => (b[1].updatedAt ?? 0) - (a[1].updatedAt ?? 0));
    const trimmed = Object.fromEntries(entries.slice(0, MAX_DRAFTS));
    writeStore(trimmed);
    return;
  }
  writeStore(store);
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
