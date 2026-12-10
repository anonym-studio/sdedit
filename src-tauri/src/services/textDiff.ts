export type TextChange = {
  from: number;
  to: number;
  insert: string;
};

const MAX_DIFF_CELLS = 2_000_000;

function splitLinesWithNewline(text: string): string[] {
  return text.match(/[^\n]*\n|[^\n]+/g) ?? [];
}

function trimCommonChars(before: string, after: string, baseOffset: number): TextChange | undefined {
  if (before === after) return undefined;
  const limit = Math.min(before.length, after.length);
  let from = 0;
  while (from < limit && before[from] === after[from]) from += 1;
  let suffix = 0;
  while (suffix < limit - from && before[before.length - 1 - suffix] === after[after.length - 1 - suffix]) {
    suffix += 1;
  }
  return {
    from: baseOffset + from,
    to: baseOffset + before.length - suffix,
    insert: after.slice(from, after.length - suffix),
  };
}

// 複数箇所の外部変更でも変更されていない行のカーソル位置を保つため、行単位の差分から変更区間を生成する
export function computeTextChanges(before: string, after: string): TextChange[] {
  if (before === after) return [];

  const beforeLines = splitLinesWithNewline(before);
  const afterLines = splitLinesWithNewline(after);

  let prefixLines = 0;
  let beforeOffset = 0;
  while (
    prefixLines < beforeLines.length &&
    prefixLines < afterLines.length &&
    beforeLines[prefixLines] === afterLines[prefixLines]
  ) {
    beforeOffset += beforeLines[prefixLines].length;
    prefixLines += 1;
  }

  let suffixLines = 0;
  while (
    suffixLines < beforeLines.length - prefixLines &&
    suffixLines < afterLines.length - prefixLines &&
    beforeLines[beforeLines.length - 1 - suffixLines] === afterLines[afterLines.length - 1 - suffixLines]
  ) {
    suffixLines += 1;
  }

  const beforeMid = beforeLines.slice(prefixLines, beforeLines.length - suffixLines);
  const afterMid = afterLines.slice(prefixLines, afterLines.length - suffixLines);
  const m = beforeMid.length;
  const n = afterMid.length;

  if (m === 0 || n === 0 || m * n > MAX_DIFF_CELLS) {
    const fallback = trimCommonChars(beforeMid.join(''), afterMid.join(''), beforeOffset);
    return fallback ? [fallback] : [];
  }

  const cols = n + 1;
  const dp = new Uint32Array((m + 1) * cols);
  for (let i = m - 1; i >= 0; i -= 1) {
    const row = i * cols;
    const nextRow = (i + 1) * cols;
    for (let j = n - 1; j >= 0; j -= 1) {
      if (beforeMid[i] === afterMid[j]) {
        dp[row + j] = dp[nextRow + j + 1] + 1;
      } else {
        const down = dp[nextRow + j];
        const right = dp[row + j + 1];
        dp[row + j] = down >= right ? down : right;
      }
    }
  }

  const changes: TextChange[] = [];
  let i = 0;
  let j = 0;
  let offset = beforeOffset;
  let hunkBefore = '';
  let hunkAfter = '';
  let hunkStart = offset;

  const flushHunk = () => {
    const change = trimCommonChars(hunkBefore, hunkAfter, hunkStart);
    if (change) changes.push(change);
    hunkBefore = '';
    hunkAfter = '';
  };

  while (i < m && j < n) {
    if (beforeMid[i] === afterMid[j]) {
      if (hunkBefore.length > 0 || hunkAfter.length > 0) flushHunk();
      offset += beforeMid[i].length;
      hunkStart = offset;
      i += 1;
      j += 1;
    } else if (dp[(i + 1) * cols + j] >= dp[i * cols + j + 1]) {
      if (hunkBefore.length === 0 && hunkAfter.length === 0) hunkStart = offset;
      hunkBefore += beforeMid[i];
      offset += beforeMid[i].length;
      i += 1;
    } else {
      if (hunkBefore.length === 0 && hunkAfter.length === 0) hunkStart = offset;
      hunkAfter += afterMid[j];
      j += 1;
    }
  }

  if (i < m || j < n) {
    if (hunkBefore.length === 0 && hunkAfter.length === 0) hunkStart = offset;
    while (i < m) {
      hunkBefore += beforeMid[i];
      offset += beforeMid[i].length;
      i += 1;
    }
    while (j < n) {
      hunkAfter += afterMid[j];
      j += 1;
    }
  }
  if (hunkBefore.length > 0 || hunkAfter.length > 0) flushHunk();

  return changes;
}
