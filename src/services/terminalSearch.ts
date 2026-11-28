// xterm.js スクロールバックバッファ内の前後検索（TM-14）

export type TerminalSearchMatch = {
  row: number;
  column: number;
  length: number;
};

export function findTerminalMatches(
  lines: readonly string[],
  query: string,
  caseSensitive = false,
): TerminalSearchMatch[] {
  if (!query) return [];
  const needle = caseSensitive ? query : query.toLowerCase();
  const matches: TerminalSearchMatch[] = [];
  for (let row = 0; row < lines.length; row += 1) {
    const source = caseSensitive ? lines[row] : lines[row].toLowerCase();
    let offset = 0;
    while (offset <= source.length - needle.length) {
      const found = source.indexOf(needle, offset);
      if (found < 0) break;
      matches.push({ row, column: found, length: query.length });
      offset = found + Math.max(1, needle.length);
      if (matches.length >= 2000) return matches;
    }
  }
  return matches;
}

export function stepMatchIndex(count: number, current: number, backwards: boolean): number {
  if (count <= 0) return -1;
  if (current < 0) return backwards ? count - 1 : 0;
  return (current + (backwards ? -1 : 1) + count) % count;
}
