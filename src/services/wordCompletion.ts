import { completeAnyWord, completeFromList, type Completion, type CompletionContext, type CompletionResult, type CompletionSource } from '@codemirror/autocomplete';
import { EditorState, type Extension } from '@codemirror/state';
import { isTypeScriptOrJavaScript } from './languageProtocol';

/** 型に基づく補完がないファイルでは、開いているファイル内の単語を候補にする（SE3） */
export function wordCompletion(name: string): Extension {
  return isTypeScriptOrJavaScript(name) ? [] : EditorState.languageData.of(() => [{ autocomplete: completeAnyWord }]);
}

/** 言語サーバーや型の解析を使えない間の候補。言語の構文が持つもの（Python の組み込み関数など）と、ファイル内の単語 */
export async function languageCompletions(context: CompletionContext): Promise<CompletionResult | null> {
  const found = context.state.languageDataAt<CompletionSource | readonly (string | Completion)[]>('autocomplete', context.pos);
  // 単語の候補は、種類や説明のある候補を優先するため、最後に加える
  const sources = [...found.filter(source => source !== completeAnyWord), completeAnyWord];
  const results = (await Promise.all(sources.map(source => typeof source === 'function' ? source(context) : completeFromList(source)(context))))
    .filter(result => result !== null);
  if (!results.length) return null;
  const { from } = results[0];
  const options = new Map<string, Completion>();
  for (const result of results) {
    if (result.from !== from) continue;
    for (const option of result.options) if (!options.has(option.label)) options.set(option.label, option);
  }
  return options.size ? { from, options: [...options.values()] } : null;
}
