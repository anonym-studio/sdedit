// 括弧のネスト深さに応じた色分け（VW-03: Rainbow Brackets）
import { RangeSetBuilder } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';

export type BracketMark = {
  pos: number;
  level: number;
};

const OPENERS = new Set(['(', '[', '{']);
const CLOSERS = new Set([')', ']', '}']);
const LEVELS = 4;

// 文字列リテラルや単純な行コメントをスキップしつつ括弧の深さを計算する
export function collectBracketMarks(text: string, fromOffset = 0, toOffset = text.length): BracketMark[] {
  const marks: BracketMark[] = [];
  let depth = 0;
  let quote: string | null = null;
  let inLineComment = false;

  for (let i = 0; i < toOffset; i += 1) {
    const ch = text[i];
    if (inLineComment) {
      if (ch === '\n') inLineComment = false;
      continue;
    }
    if (quote) {
      if (ch === '\\') {
        i += 1;
        continue;
      }
      if (ch === quote || (quote !== '`' && ch === '\n')) {
        quote = null;
      }
      continue;
    }
    if (ch === '/' && text[i + 1] === '/') {
      inLineComment = true;
      i += 1;
      continue;
    }
    if (ch === '"' || ch === '\'' || ch === '`') {
      quote = ch;
      continue;
    }
    if (OPENERS.has(ch)) {
      const level = depth % LEVELS;
      if (i >= fromOffset) marks.push({ pos: i, level });
      depth += 1;
    } else if (CLOSERS.has(ch)) {
      depth = Math.max(0, depth - 1);
      const level = depth % LEVELS;
      if (i >= fromOffset) marks.push({ pos: i, level });
    }
  }
  return marks;
}

const decorationsByLevel = Array.from({ length: LEVELS }, (_, level) =>
  Decoration.mark({ class: `cm-bracket-${level}` }),
);

function buildDecorations(view: EditorView): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  const doc = view.state.doc;
  // 大きすぎるファイルでは負荷を抑えるため色分けをスキップする
  if (doc.length > 256 * 1024) return builder.finish();
  const visible = view.visibleRanges;
  if (!visible.length) return builder.finish();
  const maxTo = visible[visible.length - 1].to;
  const minFrom = visible[0].from;
  const marks = collectBracketMarks(doc.sliceString(0, maxTo), minFrom, maxTo);
  for (const mark of marks) {
    builder.add(mark.pos, mark.pos + 1, decorationsByLevel[mark.level]);
  }
  return builder.finish();
}

export function rainbowBrackets() {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = buildDecorations(view);
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.viewportChanged) {
          this.decorations = buildDecorations(update.view);
        }
      }
    },
    { decorations: value => value.decorations },
  );
}
