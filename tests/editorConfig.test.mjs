import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier)) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const {
  clearEditorConfigCache,
  matchEditorConfigPattern,
  parseEditorConfig,
  resolveEditorConfig,
  subscribeEditorConfigChange,
} = await import('../src/services/editorConfig.ts');

test('parseEditorConfig and matchEditorConfigPattern handle globs and properties (ED-03)', () => {
  const parsed = parseEditorConfig(`
root = true

[*]
indent_style = space
indent_size = 2
end_of_line = lf
trim_trailing_whitespace = true
insert_final_newline = true

[*.{rs,py}]
indent_size = 4

[Makefile]
indent_style = tab
tab_width = 4
`);
  assert.equal(parsed.root, true);
  assert.equal(parsed.sections.length, 3);
  assert.equal(matchEditorConfigPattern('*', 'src/main.ts'), true);
  assert.equal(matchEditorConfigPattern('*.{rs,py}', 'src/lib.rs'), true);
  assert.equal(matchEditorConfigPattern('*.{rs,py}', 'src/main.ts'), false);
  assert.equal(matchEditorConfigPattern('Makefile', 'sub/Makefile'), true);
  // R3-11: ワイルドカード付きブレース、数値範囲、設定直下への **/ マッチ
  assert.equal(matchEditorConfigPattern('{*.js,*.ts}', 'src/app.ts'), true);
  assert.equal(matchEditorConfigPattern('{*.js,*.ts}', 'src/app.rs'), false);
  assert.equal(matchEditorConfigPattern('file{1..3}.txt', 'file2.txt'), true);
  assert.equal(matchEditorConfigPattern('file{1..3}.txt', 'file4.txt'), false);
  assert.equal(matchEditorConfigPattern('**/*.js', 'a.js'), true);
  assert.equal(matchEditorConfigPattern('**/*.js', 'src/nested/a.js'), true);

  let notified = 0;
  const unsubscribe = subscribeEditorConfigChange(() => { notified += 1; });
  clearEditorConfigCache();
  unsubscribe();
  clearEditorConfigCache();
  assert.equal(notified, 1);
});

test('resolveEditorConfig merges nested configs and stops at root = true or workspace boundary (ED-03)', async () => {
  const files = new Map([
    ['/outside/.editorconfig', '[*]\nindent_size = 8\n'],
    ['/ws/.editorconfig', 'root = true\n[*]\nindent_style = space\nindent_size = 2\ntrim_trailing_whitespace = true\n'],
    ['/ws/src/.editorconfig', '[*.rs]\nindent_size = 4\ninsert_final_newline = true\n'],
  ]);
  const reader = async path => files.get(path) ?? null;

  const rustConfig = await resolveEditorConfig('/ws/src/main.rs', '/ws', reader);
  assert.deepEqual(rustConfig, {
    indentStyle: 'space',
    indentSize: 4,
    trimTrailingWhitespace: true,
    insertFinalNewline: true,
  });

  const tsConfig = await resolveEditorConfig('/ws/src/app.ts', '/ws', reader);
  assert.deepEqual(tsConfig, {
    indentStyle: 'space',
    indentSize: 2,
    trimTrailingWhitespace: true,
  });

  // ワークスペース外のパスは空を返す
  const outside = await resolveEditorConfig('/outside/a.ts', '/ws', reader);
  assert.deepEqual(outside, {});
});
