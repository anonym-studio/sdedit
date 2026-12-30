import assert from 'node:assert/strict';
import test from 'node:test';
import { collectAppData } from '../src/services/migrationExport.ts';

test('collects only the application keys and leaves the storage unchanged', () => {
  const entries = [['sdedit.settings', '{}'], ['other', 'x'], ['sdedit.hotExit.v2:/a', '']];
  const storage = {
    length: entries.length,
    key: index => entries[index]?.[0] ?? null,
    getItem: key => entries.find(entry => entry[0] === key)?.[1] ?? null,
  };
  assert.deepEqual(collectAppData(storage), { 'sdedit.settings': '{}', 'sdedit.hotExit.v2:/a': '' });
});
