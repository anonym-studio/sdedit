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

const { explorerKey, topLevelPaths } = await import('../src/services/filePaths.ts');

test('SE2: items inside another selected folder are not handled twice', () => {
  assert.deepEqual(topLevelPaths(['/w/a/b.txt', '/w/a', '/w/ab', '/w/c/d']), ['/w/a', '/w/ab', '/w/c/d']);
  assert.deepEqual(topLevelPaths(['C:\\w\\a', 'C:\\w\\a\\b']), ['C:\\w\\a']);
});

test('SE2: the explorer takes only the plain cut and paste keys of the platform', () => {
  const key = (code, extra = {}) => ({ code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, repeat: false, ...extra });
  assert.equal(explorerKey(key('KeyX', { metaKey: true }), true), 'cut');
  assert.equal(explorerKey(key('KeyV', { ctrlKey: true }), false), 'paste');
  assert.equal(explorerKey(key('KeyV', { ctrlKey: true }), true), undefined);
  assert.equal(explorerKey(key('KeyV', { metaKey: true, shiftKey: true }), true), undefined);
  assert.equal(explorerKey(key('KeyV', { metaKey: true, repeat: true }), true), undefined);
  assert.equal(explorerKey(key('KeyC', { metaKey: true }), true), undefined);
});
