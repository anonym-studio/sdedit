// 補完の確定。自動 import などの追加の編集は、候補を選んだ後に届くことがある
import { ChangeSet } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { EditorDocument } from './editorDocument';
import type { LanguageEdit } from './languageProtocol';

/** 追加の編集を待ってから挿入する場合の、待つ時間。過ぎた場合は、候補だけを挿入する */
const DETAILS_TIMEOUT = 1500;

type Completion = {
  start: number;
  end: number;
  insert: string;
  /** 追加の編集があると分かっている場合。届くまで待ち、1回の「元に戻す」で戻せるようにする（E5） */
  wait: boolean;
};

/** `details` の編集の位置は、確定する前の内容に対するもの。届くまでに入力した内容は残す */
export function applyCompletion(
  view: Pick<EditorView, 'state' | 'dispatch'>, document: Pick<EditorDocument, 'subscribeView'>,
  { start, end, insert, wait }: Completion, details: () => Promise<LanguageEdit[]>,
) {
  const main = { from: start, to: end, insert };
  const length = view.state.doc.length;
  // 要求は今の内容をサーバーに送るため、書き換える前に始める
  const request = details().catch(() => []);
  let later = ChangeSet.empty(length);
  const stop = document.subscribeView(changes => { later = later.compose(changes); });
  if (!wait) {
    view.dispatch({ changes: main, selection: { anchor: start + insert.length }, userEvent: 'input.complete' });
  }
  const finish = (extra: LanguageEdit[]) => {
    stop();
    const edits = (wait ? [...extra, main] : [...extra]).sort((a, b) => a.from - b.from);
    if (!edits.length) return;
    const shift = extra.filter(edit => edit.to <= start)
      .reduce((sum, edit) => sum + edit.insert.length - (edit.to - edit.from), 0);
    view.dispatch({
      changes: ChangeSet.of(edits, length).map(later, true),
      selection: wait && later.empty ? { anchor: start + shift + insert.length } : undefined,
      userEvent: 'input.complete',
    });
  };
  const timeout = new Promise<LanguageEdit[]>(resolve => { if (wait) globalThis.setTimeout(resolve, DETAILS_TIMEOUT, []); });
  void Promise.race([timeout, request]).then(finish);
}
