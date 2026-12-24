// GH2: 行番号の横に、最後に変更したコミットを表示する
import { StateField, type EditorState, type Extension } from '@codemirror/state';
import { GutterMarker, gutter } from '@codemirror/view';
import { blameLines, type Blame, type BlameCommit } from './blameModel';

type Labels = { unsaved: string; uncommitted: string };

class BlameMarker extends GutterMarker {
  readonly text: string;
  readonly tooltip: string;
  readonly hash?: string;
  constructor(text: string, tooltip: string, hash?: string) {
    super();
    this.text = text;
    this.tooltip = tooltip;
    this.hash = hash;
  }
  override eq(other: GutterMarker) {
    return other instanceof BlameMarker && other.text === this.text && other.tooltip === this.tooltip && other.hash === this.hash;
  }
  override toDOM() {
    const element = document.createElement('span');
    element.className = 'cm-blame-marker';
    element.textContent = this.text;
    element.title = this.tooltip;
    if (this.hash) element.dataset.hash = this.hash;
    return element;
  }
}

export function blameGutter(blame: Blame, disk: string, labels: Labels, open: (hash: string) => void): Extension {
  const markers = new Map<BlameCommit | null, BlameMarker>([[null, new BlameMarker(labels.unsaved, labels.unsaved)]]);
  for (const commit of blame.commits) {
    const date = new Date(commit.time * 1000);
    markers.set(commit, commit.uncommitted
      ? new BlameMarker(labels.uncommitted, labels.uncommitted)
      : new BlameMarker(`${commit.shortHash} ${date.toLocaleDateString()} ${commit.author}`,
        `${commit.summary}\n${commit.author}, ${date.toLocaleString()}\n${commit.shortHash}`, commit.hash));
  }
  const lines = StateField.define({
    create: state => blameLines(blame, disk, state.doc.toString()),
    update: (value, transaction) => transaction.docChanged ? blameLines(blame, disk, transaction.newDoc.toString()) : value,
  });
  const at = (state: EditorState, position: number) => {
    const commit = state.field(lines)[state.doc.lineAt(position).number - 1];
    return commit === undefined ? null : markers.get(commit) ?? null;
  };
  return [lines, gutter({
    class: 'cm-blame-gutter',
    lineMarker: (view, block) => at(view.state, block.from),
    lineMarkerChange: update => update.docChanged,
    domEventHandlers: { mousedown(view, block) {
      const hash = at(view.state, block.from)?.hash;
      if (hash) open(hash);
      return Boolean(hash);
    } },
  })];
}
