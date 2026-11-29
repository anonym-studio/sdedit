import assert from 'node:assert/strict';
import test from 'node:test';
import {
  computeMenuPosition,
  computeSubmenuPosition,
  nextFocusableIndex,
  normalizeContextMenuItems,
} from '../src/services/contextMenuModel.ts';

const noop = () => {};

test('normalizeContextMenuItems strips leading, trailing, and duplicate separators', () => {
  const items = normalizeContextMenuItems([
    { type: 'separator', id: 's0' },
    { id: 'copy', label: 'Copy', run: noop },
    { type: 'separator', id: 's1' },
    { type: 'separator', id: 's2' },
    { id: 'paste', label: 'Paste', run: noop },
    { type: 'separator', id: 's3' },
  ]);
  assert.deepEqual(items.map(item => item.id), ['copy', 's1', 'paste']);
});

test('normalizeContextMenuItems normalizes submenus and disables empty ones', () => {
  const items = normalizeContextMenuItems([
    {
      type: 'submenu',
      id: 'empty-sub',
      label: 'Empty',
      items: [{ type: 'separator', id: 'only-sep' }],
    },
    {
      type: 'submenu',
      id: 'color',
      label: 'Tab Color',
      items: [
        { type: 'separator', id: 'lead' },
        { id: 'color-blue', label: 'Blue', run: noop },
        { type: 'separator', id: 'trail' },
      ],
    },
  ]);

  assert.equal(items[0].type, 'submenu');
  assert.equal(items[0].disabled, true);
  assert.deepEqual(items[0].items, []);

  assert.equal(items[1].type, 'submenu');
  assert.equal(items[1].disabled, false);
  assert.deepEqual(items[1].items.map(item => item.id), ['color-blue']);
});

test('nextFocusableIndex skips separators and disabled items and wraps around', () => {
  const items = [
    { id: 'a', label: 'A', run: noop, disabled: true },
    { id: 'b', label: 'B', run: noop },
    { type: 'separator', id: 'sep' },
    { type: 'submenu', id: 'sub', label: 'Sub', items: [{ id: 'c', label: 'C', run: noop }] },
    { id: 'd', label: 'D', run: noop, disabled: true },
  ];

  assert.equal(nextFocusableIndex(items, -1, 'first'), 1);
  assert.equal(nextFocusableIndex(items, -1, 'last'), 3);
  assert.equal(nextFocusableIndex(items, 1, 'next'), 3);
  assert.equal(nextFocusableIndex(items, 3, 'next'), 1);
  assert.equal(nextFocusableIndex(items, 1, 'prev'), 3);
  assert.equal(nextFocusableIndex(items, -1, 'prev'), 3);

  const allDisabled = [
    { id: 'x', label: 'X', run: noop, disabled: true },
    { type: 'separator', id: 's' },
  ];
  assert.equal(nextFocusableIndex(allDisabled, -1, 'first'), -1);
  assert.equal(nextFocusableIndex(allDisabled, 0, 'next'), -1);
});

test('computeMenuPosition clamps menus inside the viewport', () => {
  assert.deepEqual(
    computeMenuPosition({
      anchorX: 100,
      anchorY: 120,
      menuWidth: 200,
      menuHeight: 160,
      viewportWidth: 1000,
      viewportHeight: 800,
    }),
    { left: 100, top: 120 },
  );

  assert.deepEqual(
    computeMenuPosition({
      anchorX: 950,
      anchorY: 760,
      menuWidth: 200,
      menuHeight: 160,
      viewportWidth: 1000,
      viewportHeight: 800,
    }),
    { left: 796, top: 636 },
  );

  assert.deepEqual(
    computeMenuPosition({
      anchorX: -20,
      anchorY: -10,
      menuWidth: 200,
      menuHeight: 160,
      viewportWidth: 180,
      viewportHeight: 120,
    }),
    { left: 4, top: 4 },
  );
});

test('computeSubmenuPosition flips to the left when right edge overflows and clamps vertically', () => {
  assert.deepEqual(
    computeSubmenuPosition({
      parentRect: { left: 100, top: 120, right: 280, bottom: 148 },
      submenuWidth: 180,
      submenuHeight: 140,
      viewportWidth: 1000,
      viewportHeight: 800,
    }),
    { left: 278, top: 116, side: 'right' },
  );

  assert.deepEqual(
    computeSubmenuPosition({
      parentRect: { left: 800, top: 700, right: 980, bottom: 728 },
      submenuWidth: 180,
      submenuHeight: 160,
      viewportWidth: 1000,
      viewportHeight: 800,
    }),
    { left: 622, top: 636, side: 'left' },
  );
});
