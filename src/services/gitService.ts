export type GitFile = { path: string; relativePath: string; index: string; worktree: string };
export type GitStatus = { branch: string | null; files: GitFile[] };

const conflicts = new Set(['DD', 'AU', 'UD', 'UA', 'DU', 'AA', 'UU']);
const descriptions: Record<string, string> = {
  A: 'Added', D: 'Deleted', M: 'Modified', T: 'Type changed',
};

export function gitBadge({ index, worktree }: GitFile) {
  if (conflicts.has(index + worktree)) return { mark: '!', label: 'Git: Conflict' };
  if (worktree === '?') return { mark: '?', label: 'Git: Untracked' };
  const mark = worktree === ' ' ? index : worktree;
  const description = descriptions[mark] ?? 'Changed';
  return { mark, label: worktree === ' ' ? `Git: ${description} (staged)` : `Git: ${description}` };
}
