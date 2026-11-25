import { autocompletion } from '@codemirror/autocomplete';
import { hoverTooltip } from '@codemirror/view';
import type { EditorDocument } from './editorDocument';
import type { WorkspaceLanguageService } from './languageService';

const completionTypes: Record<string, string> = {
  method: 'method', function: 'function', class: 'class', interface: 'interface',
  keyword: 'keyword', property: 'property', const: 'constant', let: 'variable', var: 'variable',
};

export function projectLanguageFeatures(service: WorkspaceLanguageService, document: EditorDocument) {
  return [
    autocompletion({
      override: [async context => {
        const word = context.matchBefore(/[\p{ID_Continue}$]*/u);
        if (!context.explicit && !word?.text && context.state.sliceDoc(context.pos - 1, context.pos) !== '.') return null;
        const revision = service.getRevision();
        try {
          const entries = await service.request(document, context.state.doc.toString(), 'completion', context.pos);
          if (context.aborted || revision !== service.getRevision() || !entries.length) return null;
          return {
            from: word?.from ?? context.pos,
            options: entries.map(entry => ({
              label: entry.name,
              type: completionTypes[entry.kind] ?? 'variable',
              apply: (view, _completion, from, to) => {
                const start = entry.from ?? from;
                const end = entry.to ?? to;
                const insert = entry.insert ?? entry.name;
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
