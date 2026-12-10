export const recentWorkspacesKey = 'sdedit.recentWorkspaces';
const MAX_RECENT = 8;

export function readRecentWorkspaces(): string[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(recentWorkspacesKey);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((item): item is string => typeof item === 'string' && item.trim().length > 0).slice(0, MAX_RECENT);
  } catch {
    return [];
  }
}

export function recordRecentWorkspace(path: string): string[] {
  const next = [path, ...readRecentWorkspaces().filter(item => item !== path)].slice(0, MAX_RECENT);
  if (typeof localStorage !== 'undefined') {
    localStorage.setItem(recentWorkspacesKey, JSON.stringify(next));
  }
  return next;
}

export function removeRecentWorkspace(path: string): string[] {
  const next = readRecentWorkspaces().filter(item => item !== path);
  if (typeof localStorage !== 'undefined') {
    localStorage.setItem(recentWorkspacesKey, JSON.stringify(next));
  }
  return next;
}
