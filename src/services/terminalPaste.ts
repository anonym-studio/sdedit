export const workspacePathsType = 'application/x-sdedit-paths';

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
  return paths.map(path => powershell
    ? "'" + path.replace(/['‘’]/g, quote => quote + quote) + "'"
    : "'" + path.replaceAll("'", "'\\''") + "'").join(' ');
}
