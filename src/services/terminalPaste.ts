export const workspacePathsType = 'application/x-sdedit-paths';

export function quotePaths(paths: string[]) {
  const powershell = /Windows/.test(navigator.userAgent);
  return paths.map(path => powershell
    ? "'" + path.replace(/['‘’]/g, quote => quote + quote) + "'"
    : "'" + path.replaceAll("'", "'\\''") + "'").join(' ');
}

export function droppedText(data: DataTransfer): string {
  const paths = data.getData(workspacePathsType);
  if (paths) {
    try {
      const parsed: unknown = JSON.parse(paths);
      if (Array.isArray(parsed) && parsed.every(path => typeof path === 'string')) {
        return quotePaths(parsed);
      }
    } catch {
      // Continue with the plain text representation.
    }
  }
  return data.getData('text/plain');
}
