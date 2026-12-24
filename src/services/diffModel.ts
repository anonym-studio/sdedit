// E6 / E7: Unified Diff の左右比較行ペア・行内変更強調・変更箇所移動、および行番号横の Git 変更ガター計算

export type InlineSpan = { text: string; changed: boolean };

export type SideBySideCell = {
  line?: number;
  text: string;
  kind: 'context' | 'added' | 'removed' | 'empty' | 'hunk' | 'header';
  spans?: InlineSpan[];
};

export type SideBySideRow = {
  left: SideBySideCell;
  right: SideBySideCell;
  hunkIndex?: number;
};

/** 2 行の共通接頭辞・接尾辞から行内の変更箇所を抽出する */
export function computeInlineDiff(before: string, after: string): { left: InlineSpan[]; right: InlineSpan[] } {
  let prefix = 0;
  const maxPrefix = Math.min(before.length, after.length);
  while (prefix < maxPrefix && before[prefix] === after[prefix]) prefix += 1;

  let suffix = 0;
  const maxSuffix = Math.min(before.length - prefix, after.length - prefix);
  while (
    suffix < maxSuffix &&
    before[before.length - 1 - suffix] === after[after.length - 1 - suffix]
  ) {
    suffix += 1;
  }

  const build = (str: string): InlineSpan[] => {
    const spans: InlineSpan[] = [];
    if (prefix > 0) spans.push({ text: str.slice(0, prefix), changed: false });
    const mid = str.slice(prefix, str.length - suffix);
    if (mid.length > 0) spans.push({ text: mid, changed: true });
    if (suffix > 0) spans.push({ text: str.slice(str.length - suffix), changed: false });
    return spans.length ? spans : [{ text: str, changed: false }];
  };
  return { left: build(before), right: build(after) };
}

/** Unified Diff パッチを左右比較用の行ペア配列と変更箇所（hunk）行インデックス一覧へ変換する */
export function parseSideBySideDiff(patch: string): { rows: SideBySideRow[]; hunkRows: number[] } {
  const lines = patch.split('\n');
  const rows: SideBySideRow[] = [];
  const hunkRows: number[] = [];
  let leftLine: number | undefined;
  let rightLine: number | undefined;
  let leftRem = 0;
  let rightRem = 0;
  let hunkCount = 0;

  let i = 0;
  while (i < lines.length) {
    const raw = lines[i];
    const hunk = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(raw);
    if (hunk) {
      leftLine = Number(hunk[1]);
      leftRem = hunk[2] === undefined ? 1 : Number(hunk[2]);
      rightLine = Number(hunk[3]);
      rightRem = hunk[4] === undefined ? 1 : Number(hunk[4]);
      hunkRows.push(rows.length);
      rows.push({
        left: { text: raw, kind: 'hunk' },
        right: { text: raw, kind: 'hunk' },
        hunkIndex: hunkCount++,
      });
      i += 1;
      continue;
    }

    if (leftLine === undefined || rightLine === undefined) {
      rows.push({
        left: { text: raw, kind: 'header' },
        right: { text: '', kind: 'header' },
      });
      i += 1;
      continue;
    }

    if ((raw.startsWith('-') && leftRem > 0) || (raw.startsWith('+') && rightRem > 0)) {
      const removed: { line: number; text: string }[] = [];
      const added: { line: number; text: string }[] = [];
      while (i < lines.length && lines[i].startsWith('-') && leftRem > 0) {
        removed.push({ line: leftLine++, text: lines[i].slice(1) });
        leftRem -= 1;
        i += 1;
      }
      while (i < lines.length && lines[i].startsWith('+') && rightRem > 0) {
        added.push({ line: rightLine++, text: lines[i].slice(1) });
        rightRem -= 1;
        i += 1;
      }
      const maxLen = Math.max(removed.length, added.length);
      for (let k = 0; k < maxLen; k += 1) {
        const l = removed[k];
        const r = added[k];
        if (l && r) {
          const inline = computeInlineDiff(l.text, r.text);
          rows.push({
            left: { line: l.line, text: l.text, kind: 'removed', spans: inline.left },
            right: { line: r.line, text: r.text, kind: 'added', spans: inline.right },
          });
        } else if (l) {
          rows.push({
            left: { line: l.line, text: l.text, kind: 'removed' },
            right: { text: '', kind: 'empty' },
          });
        } else if (r) {
          rows.push({
            left: { text: '', kind: 'empty' },
            right: { line: r.line, text: r.text, kind: 'added' },
          });
        }
      }
      continue;
    }

    if (raw.startsWith(' ') && leftRem > 0 && rightRem > 0) {
      const content = raw.slice(1);
      rows.push({
        left: { line: leftLine++, text: content, kind: 'context' },
        right: { line: rightLine++, text: content, kind: 'context' },
      });
      leftRem -= 1;
      rightRem -= 1;
      i += 1;
      continue;
    }

    i += 1;
  }

  return { rows, hunkRows };
}

export type GutterChangeKind = 'added' | 'modified' | 'deleted';

export type LineHunk = {
  kind: GutterChangeKind;
  /** 1 始まりの現在ファイル上の開始行（deleted の場合は削除直後の行または最終行） */
  startLine: number;
  /** 1 始まりの現在ファイル上の終了行（inclusive） */
  endLine: number;
  /** 戻す際に置き換える現在側の 0 始まり行範囲 [curFrom, curTo) */
  curFrom: number;
  curTo: number;
  /** 元（HEAD）側の該当行配列 */
  baseLines: string[];
};

/** HEAD のテキストと現在のテキストを比較し、行番号横の変更ハンク一覧を算出する（大きいファイルは上限で安全にスキップ） */
export function computeGutterHunks(baseText: string, currentText: string, maxLines = 4000): LineHunk[] {
  const base = baseText.replace(/\r\n?/g, '\n').split('\n');
  const cur = currentText.replace(/\r\n?/g, '\n').split('\n');
  if (base.length > maxLines || cur.length > maxLines) return [];

  // 共通接頭辞・接尾辞を削ってから LCS を計算する（実務ファイルの大半で高速）
  let start = 0;
  while (start < base.length && start < cur.length && base[start] === cur[start]) start += 1;
  let endB = base.length;
  let endC = cur.length;
  while (endB > start && endC > start && base[endB - 1] === cur[endC - 1]) {
    endB -= 1;
    endC -= 1;
  }
  if (start === endB && start === endC) return [];

  const subB = base.slice(start, endB);
  const subC = cur.slice(start, endC);
  const m = subB.length;
  const n = subC.length;

  // 差分領域が大きすぎる場合は単一ハンクにまとめて OOM / 固まりを防ぐ
  if (m * n > 2_000_000) {
    const kind: GutterChangeKind = m === 0 ? 'added' : n === 0 ? 'deleted' : 'modified';
    const startLine = Math.min(cur.length, start + 1);
    const endLine = Math.max(startLine, endC);
    return [{ kind, startLine, endLine, curFrom: start, curTo: endC, baseLines: subB }];
  }

  const dp = new Int32Array((m + 1) * (n + 1));
  for (let i = m - 1; i >= 0; i -= 1) {
    for (let j = n - 1; j >= 0; j -= 1) {
      if (subB[i] === subC[j]) {
        dp[i * (n + 1) + j] = dp[(i + 1) * (n + 1) + (j + 1)] + 1;
      } else {
        const down = dp[(i + 1) * (n + 1) + j];
        const right = dp[i * (n + 1) + (j + 1)];
        dp[i * (n + 1) + j] = down >= right ? down : right;
      }
    }
  }

  const hunks: LineHunk[] = [];
  let i = 0;
  let j = 0;
  while (i < m || j < n) {
    if (i < m && j < n && subB[i] === subC[j]) {
      i += 1;
      j += 1;
      continue;
    }
    const bStart = i;
    const cStart = j;
    while (i < m || j < n) {
      if (i < m && j < n && subB[i] === subC[j]) break;
      if (i < m && (j === n || dp[(i + 1) * (n + 1) + j] >= dp[i * (n + 1) + (j + 1)])) {
        i += 1;
      } else {
        j += 1;
      }
    }
    const bCount = i - bStart;
    const cCount = j - cStart;
    const kind: GutterChangeKind = bCount === 0 ? 'added' : cCount === 0 ? 'deleted' : 'modified';
    const curFrom = start + cStart;
    const curTo = start + j;
    const startLine = cCount === 0 ? Math.max(1, Math.min(cur.length, curFrom + 1)) : curFrom + 1;
    const endLine = cCount === 0 ? startLine : curTo;
    hunks.push({
      kind,
      startLine,
      endLine,
      curFrom,
      curTo,
      baseLines: subB.slice(bStart, i),
    });
  }
  return hunks;
}

/** 統合形式の差分を、変更後の行番号と種類に分ける */
export function diffLines(patch: string) {
  let line: number | undefined;
  let remaining = 0;
  return patch.split('\n').map(text => {
    const hunk = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(text);
    if (hunk) {
      line = Number(hunk[1]);
      remaining = hunk[2] === undefined ? 1 : Number(hunk[2]);
      return { text, kind: 'hunk' };
    }
    if (line !== undefined && text.startsWith('-')) return { text, kind: 'removed' };
    if (line !== undefined && remaining > 0 && (text.startsWith('+') || text.startsWith(' '))) {
      remaining -= 1;
      return { text, line: line++, kind: text.startsWith('+') ? 'added' : 'context' };
    }
    return { text, kind: 'header' };
  });
}
