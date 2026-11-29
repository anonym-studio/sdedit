// E7: エディタ行番号横の Git 変更ガター（追加・変更・削除マーカー）とクリックによるハンク戻し

import { RangeSetBuilder, StateEffect, StateField, type Extension } from '@codemirror/state';
import { EditorView, GutterMarker, gutter } from '@codemirror/view';
import { computeGutterHunks, type GutterChangeKind, type LineHunk } from './diffModel';

export const setGitBaseEffect = StateEffect.define<string | null>();

type GitGutterState = {
  baseText: string | null;
  hunks: LineHunk[];
};

const gitGutterState = StateField.define<GitGutterState>({
  create() {
    return { baseText: null, hunks: [] };
  },
  update(value, tr) {
    let baseText = value.baseText;
    let baseChanged = false;
    for (const effect of tr.effects) {
      if (effect.is(setGitBaseEffect)) {
        baseText = effect.value;
        baseChanged = true;
      }
    }
    if (!baseChanged && !tr.docChanged) return value;
    if (baseText === null) return { baseText: null, hunks: [] };
    return {
      baseText,
      hunks: computeGutterHunks(baseText, tr.newDoc.toString()),
    };
  },
});

class GitHunkMarker extends GutterMarker {
  readonly kind: GutterChangeKind;
  readonly tooltip: string;

  constructor(kind: GutterChangeKind, tooltip: string) {
    super();
    this.kind = kind;
    this.tooltip = tooltip;
  }

  override eq(other: GutterMarker) {
    return other instanceof GitHunkMarker && other.kind === this.kind && other.tooltip === this.tooltip;
  }

  override toDOM() {
    const el = document.createElement('span');
    el.className = 'cm-git-gutter-marker';
    el.dataset.kind = this.kind;
    el.title = this.tooltip;
    return el;
  }
}

/** 選択された変更ハンクを HEAD の行配列へ 1 回の Undo 可能なトランザクションで戻す */
export function revertHunk(view: EditorView, hunk: LineHunk): boolean {
  const doc = view.state.doc;
  const totalLines = doc.lines;
  const { curFrom, curTo, baseLines } = hunk;
  const lineBreak = view.state.lineBreak;

  // 追加のみのハンクを削除する
  if (baseLines.length === 0) {
    if (curFrom >= curTo || curFrom >= totalLines) return false;
    const startLine = doc.line(curFrom + 1);
    const endLine = doc.line(Math.min(curTo, totalLines));
    const from = endLine.to < doc.length ? startLine.from : Math.max(0, startLine.from - (curFrom > 0 ? lineBreak.length : 0));
    const to = endLine.to < doc.length ? endLine.to + lineBreak.length : endLine.to;
    view.dispatch({ changes: { from, to, insert: '' } });
    return true;
  }

  const insertBody = baseLines.join(lineBreak);

  // 削除のみのハンクを復元する
  if (curFrom === curTo) {
    if (curFrom < totalLines) {
      const target = doc.line(curFrom + 1);
      view.dispatch({ changes: { from: target.from, to: target.from, insert: insertBody + lineBreak } });
    } else {
      const prefix = doc.length > 0 ? lineBreak : '';
      view.dispatch({ changes: { from: doc.length, to: doc.length, insert: prefix + insertBody } });
    }
    return true;
  }

  // 変更ハンクを置換する
  const startLine = doc.line(curFrom + 1);
  const endLine = doc.line(Math.min(curTo, totalLines));
  view.dispatch({ changes: { from: startLine.from, to: endLine.to, insert: insertBody } });
  return true;
}

export function gitGutter(tooltip: string, isReadOnly: () => boolean): Extension {
  return [
    gitGutterState,
    gutter({
      class: 'cm-git-gutter',
      markers(view) {
        const builder = new RangeSetBuilder<GutterMarker>();
        const { hunks } = view.state.field(gitGutterState);
        const doc = view.state.doc;
        for (const hunk of hunks) {
          const fromLine = Math.max(1, Math.min(hunk.startLine, doc.lines));
          const toLine = Math.max(fromLine, Math.min(hunk.endLine, doc.lines));
          const marker = new GitHunkMarker(hunk.kind, tooltip);
          for (let lineNo = fromLine; lineNo <= toLine; lineNo += 1) {
            const line = doc.line(lineNo);
            builder.add(line.from, line.from, marker);
          }
        }
        return builder.finish();
      },
      domEventHandlers: {
        mousedown(view, lineBlock) {
          if (isReadOnly()) return false;
          const lineNo = view.state.doc.lineAt(lineBlock.from).number;
          const { hunks } = view.state.field(gitGutterState);
          const hit = hunks.find(h => lineNo >= h.startLine && lineNo <= h.endLine);
          if (!hit) return false;
          return revertHunk(view, hit);
        },
      },
    }),
  ];
}
