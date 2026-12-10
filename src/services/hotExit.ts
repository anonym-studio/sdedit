// 未保存バッファの退避と復元（Hot Exit: ED-06）

export type HotExitDraft = {
  content: string;
  baseRevision: string;
  updatedAt: number;
  untitled?: boolean;
};

export type SaveHotExitResult = 'saved' | 'too_large' | 'evicted' | 'storage_error';

// 複数のウィンドウが互いの退避を上書きしないように、ファイルごとに別のキーへ保存する
const LEGACY_KEY = 'sdedit.hotExit.v1';
const KEY_PREFIX = 'sdedit.hotExit.v2:';
export const MAX_HOT_EXIT_BYTES = 512 * 1024;
export const MAX_HOT_EXIT_DRAFTS = 20;

const draftKey = (filePath: string) => `${KEY_PREFIX}${filePath}`;

function parseDraft(raw: string | null): HotExitDraft | undefined {
  if (!raw) return undefined;
  try {
    const entry = JSON.parse(raw);
    return typeof entry?.content === 'string' && typeof entry.baseRevision === 'string' ? entry : undefined;
  } catch {
    return undefined;
  }
}

/** `v0.1.4` までの1つのキーを、ファイルごとのキーへ移す。保存できない場合は元を残す */
function migrate() {
  try {
    const raw = localStorage.getItem(LEGACY_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw);
    for (const [filePath, entry] of Object.entries(parsed ?? {})) {
      if (localStorage.getItem(draftKey(filePath)) === null) {
        localStorage.setItem(draftKey(filePath), JSON.stringify(entry));
      }
    }
    localStorage.removeItem(LEGACY_KEY);
  } catch {
    // 読み出しと保存の失敗では、元の退避を残す
  }
}

function evictOldest(keep: string): boolean {
  const drafts: { key: string; updatedAt: number }[] = [];
  for (let index = 0; index < localStorage.length; index += 1) {
    const key = localStorage.key(index);
    if (!key?.startsWith(KEY_PREFIX) || key === keep) continue;
    drafts.push({ key, updatedAt: parseDraft(localStorage.getItem(key))?.updatedAt ?? 0 });
  }
  const excess = drafts.length + 1 - MAX_HOT_EXIT_DRAFTS;
  if (excess <= 0) return false;
  drafts.sort((a, b) => a.updatedAt - b.updatedAt);
  for (const { key } of drafts.slice(0, excess)) localStorage.removeItem(key);
  return true;
}

export function readHotExitDraft(filePath: string): HotExitDraft | undefined {
  if (typeof localStorage === 'undefined') return undefined;
  migrate();
  return parseDraft(localStorage.getItem(draftKey(filePath)));
}

export function saveHotExitDraft(
  filePath: string,
  content: string,
  baseRevision: string,
  untitled = false,
): SaveHotExitResult {
  if (content.length > MAX_HOT_EXIT_BYTES) return 'too_large';
  if (typeof localStorage === 'undefined') return 'storage_error';
  migrate();
  const entry: HotExitDraft = { content, baseRevision, updatedAt: Date.now() };
  if (untitled) entry.untitled = true;
  try {
    // ストレージ容量超過時は、前の退避が残る
    localStorage.setItem(draftKey(filePath), JSON.stringify(entry));
  } catch {
    return 'storage_error';
  }
  return evictOldest(draftKey(filePath)) ? 'evicted' : 'saved';
}

export function clearHotExitDraft(filePath: string) {
  if (typeof localStorage === 'undefined') return;
  migrate();
  localStorage.removeItem(draftKey(filePath));
}

export function renameHotExitDraft(oldPath: string, newPath: string) {
  if (oldPath === newPath || typeof localStorage === 'undefined') return;
  migrate();
  const raw = localStorage.getItem(draftKey(oldPath));
  if (raw === null) return;
  try {
    localStorage.setItem(draftKey(newPath), raw);
    localStorage.removeItem(draftKey(oldPath));
  } catch {
    // 保存できない場合は、元の名前で残す
  }
}
