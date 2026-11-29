// E4 (VW-03): 可視範囲の行だけを対象にインデントガイドを描画する軽量 CodeMirror 拡張
import { RangeSetBuilder, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';

const guideMark = Decoration.mark({ class: 'cm-indent-guide' });

/** 行頭空白からインデントガイドを引く文字位置（0 始まりオフセット）を返す */
export function computeIndentGuideOffsets(lineText: string, indentSize: number): number[] {
  const step = Math.max(1, indentSize);
  const offsets: number[] = [];
  let visualColumn = 0;
  for (let i = 0; i < lineText.length; i += 1) {
    const ch = lineText[i];
    if (ch === '\t') {
      if (visualColumn % step === 0) offsets.push(i);
      visualColumn += step - (visualColumn % step);
    } else if (ch === ' ') {
      if (visualColumn % step === 0) offsets.push(i);
      visualColumn += 1;
    } else {
      break;
    }
  }
  return offsets;
}

function buildGuides(view: EditorView, indentSize: number): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  const seenLines = new Set<number>();
  for (const { from, to } of view.visibleRanges) {
    let pos = from;
    while (pos <= to) {
      const line = view.state.doc.lineAt(pos);
      if (!seenLines.has(line.number)) {
        seenLines.add(line.number);
        const offsets = computeIndentGuideOffsets(line.text, indentSize);
        for (const offset of offsets) {
          const abs = line.from + offset;
          if (abs + 1 <= line.to) {
            builder.add(abs, abs + 1, guideMark);
          }
        }
      }
      if (line.to >= to) break;
      pos = line.to + 1;
    }
  }
  return builder.finish();
}

export function indentGuides(indentSize: number): Extension {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = buildGuides(view, indentSize);
      }
      update(update: ViewUpdate) {
        if (update.docChanged || update.viewportChanged) {
          this.decorations = buildGuides(update.view, indentSize);
        }
      }
    },
    { decorations: instance => instance.decorations },
  );
}
