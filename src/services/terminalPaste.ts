export const workspacePathsType = 'application/x-sdedit-paths';

export function hasTerminalInputControls(text: string) {
  return /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/.test(text);
}

// 改行を含む貼り付け確認用に、行数・文字数と先頭・末尾を含むプレビューを生成する（N9）
export function formatPastePreview(text: string, maxHead = 320, maxTail = 160) {
  const lines = text.split(/\r\n|\r|\n/).length;
  const header = `${lines} lines, ${text.length} characters`;
  if (text.length <= maxHead + maxTail) {
    return `${header}\n\n${text}`;
  }
  const omitted = text.length - maxHead - maxTail;
  return `${header}\n\n${text.slice(0, maxHead)}\n… (${omitted} characters omitted) …\n${text.slice(text.length - maxTail)}`;
}

let workspaceDrag: { paths: string[]; expiresAt: number } | undefined;

export function startWorkspacePathDrag(paths: string[]) {
  workspaceDrag = { paths, expiresAt: performance.now() + 120_000 };
}

export function endWorkspacePathDrag() {
  // The native drop can be delivered after the source receives dragend.
  if (workspaceDrag) workspaceDrag.expiresAt = performance.now() + 250;
}

export function takeWorkspacePathDrag() {
  const drag = workspaceDrag;
  workspaceDrag = undefined;
  return drag && performance.now() <= drag.expiresAt ? drag.paths : [];
}

export function quotePaths(paths: string[]) {
  const powershell = /Windows/.test(navigator.userAgent);
  const plainPath = powershell ? /^[\p{L}\p{M}\p{N}_./:\\-]+$/u : /^[\p{L}\p{M}\p{N}_./-]+$/u;
  return paths.map(path => {
    if (plainPath.test(path)) return path;
    return powershell
      ? "'" + path.replace(/['‘’]/g, quote => quote + quote) + "'"
      : "'" + path.replaceAll("'", "'\\''") + "'";
  }).join(' ');
}
