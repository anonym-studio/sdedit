// GC1: 競合の記号の検出と解決。ファイルの内容だけを扱い、Git には触れない

export type ConflictChoice = 'current' | 'incoming' | 'both';
/** 0 始まりの行番号。`base` は diff3 形式の場合だけある */
export type Conflict = { start: number; base?: number; middle: number; end: number };

/** 記号が順番どおりにそろっている箇所だけを返す。途中で始まり直した場合は、後のものを使う */
export function findConflicts(lines: Iterable<string>): Conflict[] {
  const conflicts: Conflict[] = [];
  let open: { start: number; base?: number; middle?: number } | undefined;
  let index = 0;
  for (const line of lines) {
    if (line.startsWith('<<<<<<< ')) open = { start: index };
    else if (open) {
      if (open.middle === undefined && open.base === undefined && /^\|{7}(?: |$)/.test(line)) open.base = index;
      else if (open.middle === undefined && line === '=======') open.middle = index;
      else if (open.middle !== undefined && line.startsWith('>>>>>>> ')) {
        conflicts.push({ start: open.start, base: open.base, middle: open.middle, end: index });
        open = undefined;
      }
    }
    index += 1;
  }
  return conflicts;
}

/** 残す行の範囲（0 始まり、終わりは含まない） */
export function keptRanges({ start, base, middle, end }: Conflict, choice: ConflictChoice): [number, number][] {
  const current: [number, number] = [start + 1, base ?? middle];
  const incoming: [number, number] = [middle + 1, end];
  const ranges = choice === 'current' ? [current] : choice === 'incoming' ? [incoming] : [current, incoming];
  return ranges.filter(([from, to]) => to > from);
}
