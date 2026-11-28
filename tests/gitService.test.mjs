import test from 'node:test';
import assert from 'node:assert/strict';
import { gitDirectoryBadges } from '../src/services/gitService.ts';

test('gitDirectoryBadges propagates highest-priority status and counts to ancestor directories', () => {
  const root = '/repo';
  const badges = gitDirectoryBadges([
    { path: '/repo/src/a/one.ts', relativePath: 'src/a/one.ts', index: '?', worktree: '?' },
    { path: '/repo/src/a/two.ts', relativePath: 'src/a/two.ts', index: ' ', worktree: 'M' },
    { path: '/repo/src/b/conflict.ts', relativePath: 'src/b/conflict.ts', index: 'U', worktree: 'U' },
    { path: '/repo/README.md', relativePath: 'README.md', index: 'M', worktree: ' ' },
  ], root);

  assert.equal(badges.has('/repo'), false);
  assert.deepEqual(badges.get('/repo/src/a'), { mark: 'M', count: 2, label: 'Git: 2 changed files' });
  assert.deepEqual(badges.get('/repo/src/b'), { mark: '!', count: 1, label: 'Git: 1 changed file' });
  assert.deepEqual(badges.get('/repo/src'), { mark: '!', count: 3, label: 'Git: 3 changed files' });
});
