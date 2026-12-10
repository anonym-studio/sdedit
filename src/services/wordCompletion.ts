import { completeAnyWord } from '@codemirror/autocomplete';
import { EditorState, type Extension } from '@codemirror/state';
import { isTypeScriptOrJavaScript } from './languageProtocol';

/** 型に基づく補完がないファイルでは、開いているファイル内の単語を候補にする（SE3） */
export function wordCompletion(name: string): Extension {
  return isTypeScriptOrJavaScript(name) ? [] : EditorState.languageData.of(() => [{ autocomplete: completeAnyWord }]);
}
