// GH2: ディスクの内容に対する blame を、編集中の行に対応付ける
import { computeGutterHunks } from './diffModel';

export type BlameCommit = { hash: string; shortHash: string; author: string; time: number; summary: string; uncommitted: boolean };
export type Blame = { commits: BlameCommit[]; lines: number[] };

/** 表示中の行ごとのコミット。`null` は、まだ保存していない行 */
export function blameLines(blame: Blame, disk: string, current: string): (BlameCommit | null | undefined)[] {
  const result: (BlameCommit | null | undefined)[] = [];
  let base = 0;
  // 上限を超えると「差分なし」になり、別の行のコミットを示してしまうため、上限を設けない
  const copy = (end: number) => { while (result.length < end) result.push(blame.commits[blame.lines[base++]]); };
  for (const hunk of computeGutterHunks(disk, current, Infinity)) {
    copy(hunk.curFrom);
    while (result.length < hunk.curTo) result.push(null);
    base += hunk.baseLines.length;
  }
  copy(current.split('\n').length);
  return result;
}
