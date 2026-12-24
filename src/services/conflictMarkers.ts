// GC1: 競合の箇所に、解決するためのボタンを表示する
import { StateField, type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type DecorationSet } from '@codemirror/view';
import { findConflicts, keptRanges, type Conflict, type ConflictChoice } from './conflictModel';

type Labels = Record<ConflictChoice, string>;

/** 記号の行を含めて置き換える。1回の「元に戻す」で戻せる */
export function resolveConflict(view: EditorView, start: number, choice: ConflictChoice) {
  const { doc } = view.state;
  const conflict = conflictsIn(view.state).find(item => item.start === start);
  if (!conflict || view.state.readOnly) return;
  const last = doc.line(conflict.end + 1);
  const from = doc.line(conflict.start + 1).from;
  const kept = keptRanges(conflict, choice)
    .map(([first, end]) => doc.sliceString(doc.line(first + 1).from, doc.line(end).to)).join('\n');
  const atEnd = last.to === doc.length;
  view.dispatch({
    changes: { from, to: atEnd || kept ? last.to : last.to + 1, insert: view.state.toText(kept) },
    selection: { anchor: from },
    userEvent: 'input.conflict',
  });
  view.focus();
}

function conflictsIn(state: EditorState) {
  return findConflicts(state.doc.iterLines());
}

class ConflictWidget extends WidgetType {
  readonly start: number;
  readonly labels: Labels;
  constructor(start: number, labels: Labels) {
    super();
    this.start = start;
    this.labels = labels;
  }
  override eq(other: ConflictWidget) {
    return other.start === this.start && other.labels === this.labels;
  }
  override toDOM(view: EditorView) {
    const element = document.createElement('div');
    element.className = 'cm-conflict-actions';
    for (const choice of ['current', 'incoming', 'both'] as const) {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = this.labels[choice];
      button.onclick = () => resolveConflict(view, this.start, choice);
      element.append(button);
    }
    return element;
  }
  override ignoreEvent() {
    return true;
  }
}

const line = (kind: string) => Decoration.line({ class: `cm-conflict-${kind}` });
const marker = line('marker');
const current = line('current');
const incoming = line('incoming');

function decorate(state: EditorState, labels: Labels): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  const add = (decoration: Decoration, index: number) => ranges.push(decoration.range(state.doc.line(index + 1).from));
  for (const conflict of conflictsIn(state) as Conflict[]) {
    const { start, base, middle, end } = conflict;
    ranges.push(Decoration.widget({ widget: new ConflictWidget(start, labels), block: true, side: -1 }).range(state.doc.line(start + 1).from));
    for (let index = start; index <= end; index += 1) {
      if (index === start || index === base || index === middle || index === end) add(marker, index);
      else if (index < (base ?? middle)) add(current, index);
      else if (index > middle) add(incoming, index);
    }
  }
  return Decoration.set(ranges, true);
}

export function conflictMarkers(labels: Labels): Extension {
  return StateField.define<DecorationSet>({
    create: state => decorate(state, labels),
    update: (value, transaction) => transaction.docChanged ? decorate(transaction.state, labels) : value,
    provide: field => EditorView.decorations.from(field),
  });
}
