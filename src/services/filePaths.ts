export function parentPath(path: string) {
  const windows = /^(?:[A-Za-z]:|\\\\)/.test(path);
  const separator = windows ? Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) : path.lastIndexOf('/');
  if (separator < 0) return '';
  const parent = path.slice(0, separator);
  return separator === 0 || /^[A-Za-z]:$/.test(parent) ? path.slice(0, separator + 1) : parent;
}
