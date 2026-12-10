import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { completeAnyWord, CompletionContext } from '@codemirror/autocomplete';
import { EditorState } from '@codemirror/state';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier)) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { wordCompletion } = await import('../src/services/wordCompletion.ts');
const { toolTabTitle } = await import('../src/services/toolTabs.ts');
const { getDisplayLanguage } = await import('../src/services/displayLanguage.ts');
const { updateSettings } = await import('../src/services/settings.ts');

const sources = name => EditorState.create({ extensions: wordCompletion(name) }).languageDataAt('autocomplete', 0);

test('SE3: words in the open file are offered for files without TypeScript or JavaScript support', async () => {
  for (const name of ['notes.md', 'main.rs', 'app.py', 'plain']) assert.deepEqual(sources(name), [completeAnyWord], name);
  for (const name of ['a.ts', 'a.tsx', 'a.js', 'a.mjs']) assert.deepEqual(sources(name), [], name);
  const state = EditorState.create({ doc: 'workspace window wor' });
  const result = await completeAnyWord(new CompletionContext(state, state.doc.length, false));
  assert.ok(result.options.some(option => option.label === 'workspace'));
});

test('SE5: tool tab names follow the display language', () => {
  updateSettings({ language: 'ja' });
  assert.equal(toolTabTitle('settings', getDisplayLanguage()), '設定');
  assert.equal(toolTabTitle('diff', getDisplayLanguage()), 'Git の変更');
  updateSettings({ language: 'en' });
  assert.equal(toolTabTitle('terminals', getDisplayLanguage()), 'Terminal Status');
  assert.equal(toolTabTitle('editor', getDisplayLanguage()), undefined);
  assert.equal(toolTabTitle('terminal', getDisplayLanguage()), undefined);
});
