import { autocompletion, completeAnyWord } from '@codemirror/autocomplete';
import { StateEffect, StateField } from '@codemirror/state';
import { EditorView, hoverTooltip, showTooltip, type Tooltip } from '@codemirror/view';
import type { EditorDocument } from './editorDocument';
import type { LanguageEdit, SignatureHelpInfo } from './languageProtocol';
import type { EditorLanguageService } from './languageService';

const completionTypes: Record<string, string> = {
  method: 'method', function: 'function', class: 'class', interface: 'interface',
  keyword: 'keyword', property: 'property', const: 'constant', let: 'variable', var: 'variable',
  enum: 'enum', type: 'type', namespace: 'namespace',
};

/** 追加の編集（自動 import）を待つ時間。過ぎた場合は、候補だけを挿入する */
const DETAILS_TIMEOUT = 1500;

const setSignatureEffect = StateEffect.define<{ pos: number; info: SignatureHelpInfo } | null>();

const signatureTooltipField = StateField.define<Tooltip | null>({
  create: () => null,
  update(value, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(setSignatureEffect)) {
        if (!effect.value) return null;
        const { pos, info } = effect.value;
        return {
          pos,
          above: true,
          create() {
            const dom = window.document.createElement('div');
            dom.className = 'type-hover signature-help';
            const pre = window.document.createElement('pre');
            pre.append(info.prefix);
            info.parameters.forEach((param, index) => {
              if (index > 0) pre.append(info.separator);
              if (index === info.activeParameter) {
                const strong = window.document.createElement('strong');
                strong.textContent = param.label;
                pre.append(strong);
              } else {
                pre.append(param.label);
              }
            });
            pre.append(info.suffix);
            dom.append(pre);
            const activeDoc = info.parameters[info.activeParameter]?.documentation || info.documentation;
            if (activeDoc) {
              const p = window.document.createElement('p');
              p.textContent = activeDoc;
              dom.append(p);
            }
            return { dom };
          },
        };
      }
    }
    if (transaction.docChanged || transaction.selection) return null;
    return value;
  },
  provide: field => showTooltip.from(field),
});

export function projectLanguageFeatures(service: EditorLanguageService, document: EditorDocument) {
  let signatureTimer: number | undefined;
  let signatureSeq = 0;

  return [
    signatureTooltipField,
    EditorView.updateListener.of(update => {
      if (!update.selectionSet && !update.docChanged) return;
      window.clearTimeout(signatureTimer);
      if (!service.supports('signature')) return;
      const pos = update.state.selection.main.head;
      const before = update.state.sliceDoc(Math.max(0, pos - 80), pos);
      if (!before.includes('(')) return;
      const seq = ++signatureSeq;
      const docRef = update.state.doc;
      signatureTimer = window.setTimeout(() => {
        void service.request(document, docRef.toString(), 'signature', pos).then(info => {
          if (seq !== signatureSeq || update.view.state.doc !== docRef) return;
          update.view.dispatch({
            effects: setSignatureEffect.of(info ? { pos, info } : null),
          });
        }).catch(() => undefined);
      }, 180);
    }),
    autocompletion({
      override: [async context => {
        // サーバーが使えない間は、開いているファイル内の単語を候補にする
        if (!service.supports('completion')) return completeAnyWord(context);
        const word = context.matchBefore(/[\p{ID_Continue}$]*/u);
        if (!context.explicit && !word?.text && !service.completesAfter(context.state.sliceDoc(Math.max(0, context.pos - 2), context.pos))) return null;
        const revision = service.getRevision();
        try {
          const entries = await service.request(document, context.state.doc.toString(), 'completion', context.pos);
          if (context.aborted || revision !== service.getRevision() || !entries.length) return null;
          return {
            from: word?.from ?? context.pos,
            options: entries.map(entry => ({
              label: entry.name,
              detail: entry.detail ? entry.detail : entry.source ? `auto-import: ${entry.source}` : undefined,
              type: completionTypes[entry.kind] ?? 'variable',
              apply: (view, _completion, from, to) => {
                const start = entry.from ?? from;
                const end = entry.to ?? to;
                const insert = entry.insert ?? entry.name;
                const docBefore = view.state.doc.toString();
                if (entry.hasAction) {
                  // E5: 自動 import の追加編集を取得し、Undo 可能な単一トランザクションで適用する
                  const apply = (extra: LanguageEdit[]) => {
                    if (view.state.doc.toString() !== docBefore) return;
                    const shift = extra.filter(edit => edit.to <= start)
                      .reduce((sum, edit) => sum + edit.insert.length - (edit.to - edit.from), 0);
                    view.dispatch({
                      changes: [...extra, { from: start, to: end, insert }].sort((a, b) => a.from - b.from),
                      selection: { anchor: start + shift + insert.length },
                      userEvent: 'input.complete',
                    });
                  };
                  const timeout = new Promise<null>(resolve => { window.setTimeout(resolve, DETAILS_TIMEOUT, null); });
                  void Promise.race([timeout, service.request(document, docBefore, 'completionDetails', {
                    position: context.pos,
                    name: entry.name,
                    source: entry.source,
                  })]).then(details => apply(details?.edits ?? []), () => apply([]));
                  return;
                }
                view.dispatch({
                  changes: { from: start, to: end, insert },
                  selection: { anchor: start + insert.length },
                  userEvent: 'input.complete',
                });
              },
            })),
          };
        } catch {
          return null;
        }
      }],
    }),
    hoverTooltip(async (view, position) => {
      if (!service.supports('hover')) return null;
      const doc = view.state.doc;
      const revision = service.getRevision();
      try {
        const info = await service.request(document, doc.toString(), 'hover', position);
        if (!info || view.state.doc !== doc || revision !== service.getRevision()) return null;
        return {
          pos: info.from,
          end: info.to,
          above: true,
          create() {
            const dom = window.document.createElement('div');
            dom.className = 'type-hover';
            const signature = window.document.createElement('pre');
            signature.textContent = info.text;
            dom.append(signature);
            if (info.documentation) {
              const details = window.document.createElement('p');
              details.textContent = info.documentation;
              dom.append(details);
            }
            return { dom };
          },
        };
      } catch {
        return null;
      }
    }),
  ];
}
