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

export function joinChildPath(parent: string, childName: string) {
  const sep = parent.includes('\\') && !parent.includes('/') ? '\\' : '/';
  return parent.endsWith('/') || parent.endsWith('\\') ? `${parent}${childName}` : `${parent}${sep}${childName}`;
}
