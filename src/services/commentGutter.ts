// AI2: コメントのある行に付ける印
import { StateEffect, StateField, type Extension } from '@codemirror/state';
import { EditorView, GutterMarker, gutter } from '@codemirror/view';

export const setCommentLinesEffect = StateEffect.define<ReadonlySet<number>>();

const commentLines = StateField.define<ReadonlySet<number>>({
  create: () => new Set(),
  update(value, transaction) {
    for (const effect of transaction.effects) if (effect.is(setCommentLinesEffect)) return effect.value;
    return value;
  },
});

class CommentMarker extends GutterMarker {
  readonly title: string;
  constructor(title: string) {
    super();
    this.title = title;
  }
  override eq(other: GutterMarker) {
    return other instanceof CommentMarker && other.title === this.title;
  }
  override toDOM() {
    const element = document.createElement('span');
    element.className = 'cm-comment-marker';
    element.title = this.title;
    return element;
  }
}

export function commentGutter(title: string, open: (line: number) => void): Extension {
  const marker = new CommentMarker(title);
  return [commentLines, gutter({
    class: 'cm-comment-gutter',
    lineMarker: (view, block) => view.state.field(commentLines).has(view.state.doc.lineAt(block.from).number) ? marker : null,
    lineMarkerChange: update => update.docChanged || update.startState.field(commentLines) !== update.state.field(commentLines),
    domEventHandlers: { mousedown(view, block) {
      const line = view.state.doc.lineAt(block.from).number;
      if (!view.state.field(commentLines).has(line)) return false;
      open(line);
      return true;
    } },
  })];
}
