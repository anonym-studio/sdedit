export function parentPath(path: string) {
  const windows = /^(?:[A-Za-z]:|\\\\)/.test(path);
  const separator = windows ? Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) : path.lastIndexOf('/');
  if (separator < 0) return '';
  const parent = path.slice(0, separator);
  return separator === 0 || /^[A-Za-z]:$/.test(parent) ? path.slice(0, separator + 1) : parent;
}

export function baseName(path: string) {
  const trimmed = path.replace(/[/\\]+$/, '');
  const idx = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  return idx >= 0 ? trimmed.slice(idx + 1) : trimmed;
}

// Where an entry dropped on a row goes: into a folder, or beside a file (BG4).
export function dropDirectory(entry: { path: string; isDirectory: boolean }) {
  return entry.isDirectory ? entry.path : parentPath(entry.path);
}

export function joinChildPath(parent: string, childName: string) {
  const sep = parent.includes('\\') && !parent.includes('/') ? '\\' : '/';
  return parent.endsWith('/') || parent.endsWith('\\') ? `${parent}${childName}` : `${parent}${sep}${childName}`;
}

/** 選択のうち、選択したフォルダーの中にある項目を除く（同じ項目を2回扱わないため） */
export function topLevelPaths(paths: Iterable<string>) {
  const all = [...paths];
  return all.filter(path => !all.some(other => other !== path
    && (path.startsWith(`${other}/`) || path.startsWith(`${other}\\`))));
}

/** Explorer にフォーカスがある時に受ける切り取りと貼り付け */
export function explorerKey(
  event: Pick<KeyboardEvent, 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'repeat'>,
  mac: boolean,
): 'cut' | 'paste' | undefined {
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!modifier || event.altKey || event.shiftKey || event.repeat) return undefined;
  return event.code === 'KeyX' ? 'cut' : event.code === 'KeyV' ? 'paste' : undefined;
}
