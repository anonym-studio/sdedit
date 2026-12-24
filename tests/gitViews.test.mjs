import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import test from 'node:test';

registerHooks({
  resolve: (specifier, context, next) => next(specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier) ? `${specifier}.ts` : specifier, context),
});
const { Text } = await import('@codemirror/state');
const { conflictChange, findConflicts } = await import('../src/services/conflictModel.ts');
const { blameLines } = await import('../src/services/blameModel.ts');

const apply = (text, choice) => {
  for (const conflict of findConflicts(text.split('\n')).reverse()) {
    const { from, to, insert } = conflictChange(Text.of(text.split('\n')), conflict, choice);
    text = text.slice(0, from) + insert + text.slice(to);
  }
  return text;
};

test('GC1: each choice keeps the right lines and removes every marker', () => {
  const text = 'top\n<<<<<<< HEAD\n現在\n=======\n相手\n二行目\n>>>>>>> topic\nmid\n<<<<<<< HEAD\n=======\nadded\n>>>>>>> topic\nend';
  assert.equal(apply(text, 'current'), 'top\n現在\nmid\nend');
  assert.equal(apply(text, 'incoming'), 'top\n相手\n二行目\nmid\nadded\nend');
  assert.equal(apply(text, 'both'), 'top\n現在\n相手\n二行目\nmid\nadded\nend');
});

test('GC1: a kept side that is one blank line stays, and an empty side leaves no line', () => {
  const text = 'top\n<<<<<<< a\n\n=======\ncode\n>>>>>>> b\nend';
  assert.equal(apply(text, 'current'), 'top\n\nend');
  assert.equal(apply(text, 'both'), 'top\n\ncode\nend');
  assert.equal(apply('top\n<<<<<<< a\n=======\ncode\n>>>>>>> b\nend', 'current'), 'top\nend');
});

test('GC1: the common ancestor of diff3 markers is never kept', () => {
  const text = '<<<<<<< a\nx\n||||||| base\nold\n=======\ny\n>>>>>>> b';
  assert.equal(apply(text, 'both'), 'x\ny');
  assert.equal(apply(text, 'current'), 'x');
});

test('GC1: incomplete markers and headings are left alone', () => {
  for (const text of ['Title\n=======\ntext', '<<<<<<< a\nx\n=======\ny', '<<<<<<< a\n>>>>>>> b', '>>>>>>> b\n=======\n<<<<<<< a']) {
    assert.deepEqual(findConflicts(text.split('\n')), []);
  }
  assert.equal(findConflicts('<<<<<<< a\n<<<<<<< b\n=======\n>>>>>>> c'.split('\n'))[0].start, 1);
});

test('GH2: a buffer that grows over the limit still separates unsaved lines', () => {
  const lines = Array.from({ length: 3995 }, (_, index) => `l${index}`);
  const blame = { commits: lines.map(hash => ({ hash })), lines: lines.map((_, index) => index) };
  const shown = blameLines(blame, lines.join('\n'), [...Array(10).fill('new'), ...lines].join('\n'));
  assert.equal(shown[0], null);
  assert.equal(shown[10].hash, 'l0');
  assert.equal(shown.at(-1).hash, 'l3994');
});

test('GH2: unsaved edits are not attributed to a commit', () => {
  const [a, b] = ['a', 'b'].map(hash => ({ hash }));
  const blame = { commits: [a, b], lines: [0, 1, 0, 1] };
  const disk = '1\n2\n3\n4\n';
  const names = current => blameLines(blame, disk, current).map(commit => commit === null ? 'unsaved' : commit?.hash);
  assert.deepEqual(names(disk), ['a', 'b', 'a', 'b', undefined]);
  assert.deepEqual(names('1\nnew\n2\n4\n'), ['a', 'unsaved', 'b', 'b', undefined]);
  assert.deepEqual(names('1\n2 edited\n3\n4\n'), ['a', 'unsaved', 'a', 'b', undefined]);
  assert.deepEqual(blameLines(blame, '1\r\n2\r\n3\r\n4\r\n', disk).map(commit => commit?.hash), ['a', 'b', 'a', 'b', undefined]);
});
