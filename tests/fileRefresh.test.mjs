import assert from 'node:assert/strict';
import test from 'node:test';
import { createFileVersions, createLatest, throttle } from '../src/services/fileRefresh.ts';

test('FW3: only the response to the latest request for a folder is applied', () => {
  const latest = createLatest();
  const first = latest('/w/src');
  const other = latest('/w/docs');
  const second = latest('/w/src');
  assert.equal(first(), false);
  assert.equal(second(), true);
  assert.equal(other(), true);
});

test('FW4: a file version changes when the file or a folder above it changes', () => {
  const versions = createFileVersions();
  const image = '/w/img/a.png';
  const initial = versions.version(image);
  versions.bump(['/w/other.png']);
  assert.equal(versions.version(image), initial);
  versions.bump([image]);
  const changed = versions.version(image);
  assert.notEqual(changed, initial);
  versions.bump(['/w/img']);
  assert.notEqual(versions.version(image), changed);
});

test('FW4: refreshing everything changes every file version and notifies', () => {
  const versions = createFileVersions();
  let notified = 0;
  const stop = versions.subscribe(() => { notified += 1; });
  const initial = versions.version('/w/a.png');
  versions.bumpAll();
  assert.notEqual(versions.version('/w/a.png'), initial);
  assert.equal(notified, 1);
  stop();
  versions.bumpAll();
  assert.equal(notified, 1);
});

test('FW2: returning to the window refreshes at most once per interval', () => {
  let now = 10_000;
  let runs = 0;
  const run = throttle(() => { runs += 1; }, 1000, () => now);
  run();
  run();
  now += 999;
  run();
  assert.equal(runs, 1);
  now += 1;
  run();
  assert.equal(runs, 2);
});
