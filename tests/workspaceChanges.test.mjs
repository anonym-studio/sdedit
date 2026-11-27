import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith('./') || specifier.startsWith('../')) && !/\.[a-z]+$/i.test(specifier) && context.parentURL) {
      const candidate = new URL(`${specifier}.ts`, context.parentURL);
      if (existsSync(fileURLToPath(candidate))) {
        return nextResolve(pathToFileURL(fileURLToPath(candidate)).href, context);
      }
    }
    return nextResolve(specifier, context);
  },
});

const { affectsLanguageProject } = await import('../src/services/workspaceChanges.ts');

test('affectsLanguageProject ignores build outputs and unrelated files (N8)', () => {
  const root = '/workspace/app';
  assert.equal(affectsLanguageProject(root, ['/workspace/app/target/debug/app.js']), false);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/dist/assets/index.js']), false);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/README.md', '/workspace/app/server.log']), false);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/src-tauri/src/main.rs']), false);
});

test('affectsLanguageProject triggers on TypeScript/JavaScript sources, configs, and rescans (N8)', () => {
  const root = '/workspace/app';
  assert.equal(affectsLanguageProject(root, ['/workspace/app/src/main.tsx']), true);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/src/types.d.ts']), true);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/tsconfig.json']), true);
  assert.equal(affectsLanguageProject(root, ['/workspace/app/package.json']), true);
  assert.equal(affectsLanguageProject(root, ['/workspace/app']), true);
});
