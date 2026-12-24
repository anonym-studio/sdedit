export type GitFile = { path: string; relativePath: string; index: string; worktree: string };
export type GitStatus = {
  branch: string | null;
  /** ブランチにいない場合の、短いコミット名 */
  commit: string | null;
  operation: 'merge' | 'rebase' | 'cherry-pick' | 'revert' | null;
  files: GitFile[];
};
export type GitBranches = { current: string | null; commit: string | null; names: string[]; upstream: string | null; track: string | null };
export type GitCommit = { hash: string; shortHash: string; subject: string; author: string; date: string; relativePath: string | null };
export type GitCommitFile = { status: string; relativePath: string; oldPath: string | null };
export type CommitDetails = { commit: GitCommit; message: string; files: GitCommitFile[]; truncated: boolean };
export type GitDirBadge = { mark: string; label: string; count: number };

const conflicts = new Set(['DD', 'AU', 'UD', 'UA', 'DU', 'AA', 'UU']);
const descriptions: Record<string, string> = {
  A: 'Added', D: 'Deleted', M: 'Modified', T: 'Type changed',
};
const priority: Record<string, number> = {
  '!': 0, M: 1, A: 2, D: 3, R: 4, T: 5, '?': 6,
};

export function isConflict({ index, worktree }: Pick<GitFile, 'index' | 'worktree'>) {
  return conflicts.has(index + worktree);
}

export function gitBadge({ index, worktree }: GitFile) {
  if (conflicts.has(index + worktree)) return { mark: '!', label: 'Git: Conflict' };
  if (worktree === '?') return { mark: '?', label: 'Git: Untracked' };
  const mark = worktree === ' ' ? index : worktree;
  const description = descriptions[mark] ?? 'Changed';
  return { mark, label: worktree === ' ' ? `Git: ${description} (staged)` : `Git: ${description}` };
}

function parentDirectory(filePath: string): string | undefined {
  const index = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
  if (index <= 0) return undefined;
  return filePath.slice(0, index);
}

/** 更新ファイルを含むすべての祖先ディレクトリ（root 未満）に対して代表ステータスと変更件数を集約する */
export function gitDirectoryBadges(files: Iterable<GitFile>, root?: string): Map<string, GitDirBadge> {
  const normalizedRoot = root?.replace(/[/\\]+$/, '');
  const result = new Map<string, GitDirBadge>();
  for (const file of files) {
    const badge = gitBadge(file);
    let current = parentDirectory(file.path);
    while (current && (!normalizedRoot || current !== normalizedRoot)) {
      const existing = result.get(current);
      if (existing) {
        const nextCount = existing.count + 1;
        const nextMark = (priority[badge.mark] ?? 9) < (priority[existing.mark] ?? 9) ? badge.mark : existing.mark;
        result.set(current, {
          mark: nextMark,
          count: nextCount,
          label: `Git: ${nextCount} changed files`,
        });
      } else {
        result.set(current, {
          mark: badge.mark,
          count: 1,
          label: 'Git: 1 changed file',
        });
      }
      if (normalizedRoot && !current.startsWith(normalizedRoot)) break;
      current = parentDirectory(current);
    }
  }
  return result;
}
