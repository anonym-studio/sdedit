import assert from 'node:assert/strict';
import test from 'node:test';
import { formatPastePreview, hasTerminalInputControls } from '../src/services/terminalPaste.ts';

test('formatPastePreview shows line count, character count, and full text for short input (N9)', () => {
  const text = 'echo first\necho second';
  const preview = formatPastePreview(text);
  assert.equal(preview, `2 lines, ${text.length} characters\n\n${text}`);
});

test('formatPastePreview includes both head and tail when long text is abbreviated (N9)', () => {
  const head = 'START_LINE\n' + 'x'.repeat(400);
  const tail = '\nDANGEROUS_TAIL_COMMAND';
  const text = head + tail;
  const preview = formatPastePreview(text, 100, 60);
  assert.match(preview, /^3 lines, \d+ characters\n\nSTART_LINE/);
  assert.match(preview, /characters omitted/);
  assert.ok(preview.endsWith('DANGEROUS_TAIL_COMMAND'));
});

test('hasTerminalInputControls rejects control characters while allowing tabs and newlines', () => {
  assert.equal(hasTerminalInputControls('echo\thello\nworld'), false);
  assert.equal(hasTerminalInputControls('hello\x1b[31m'), true);
  assert.equal(hasTerminalInputControls('null\x00byte'), true);
});
