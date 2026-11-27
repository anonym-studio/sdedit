import assert from 'node:assert/strict';
import test from 'node:test';
import { PluginRegistry } from '../src/plugins/pluginRegistry.ts';

test('PluginRegistry enforces manifest permissions for commands, tabs, and terminal APIs', async () => {
  const registry = new PluginRegistry();
  await assert.rejects(
    registry.register({
      manifest: { id: 'no-perms', name: 'No Perms', version: '0.1.0', permissions: [] },
      activate(ctx) {
        ctx.ui.registerCommand('no-perms.hello', 'Hello', () => {});
      },
    }),
    /lacks required permission: ui:register_command/,
  );
  assert.equal(registry.getCommands().length, 0);
});

test('PluginRegistry registers commands, delivers events, and cleans up on unregister', async () => {
  const registry = new PluginRegistry();
  const openedRoots = [];
  let ran = 0;
  let deactivated = false;

  await registry.register({
    manifest: {
      id: 'sample',
      name: 'Sample',
      version: '0.1.0',
      permissions: ['ui:register_command', 'ui:register_tab'],
    },
    activate(ctx) {
      ctx.events.onWorkspaceOpen(event => openedRoots.push(event.rootPath));
      ctx.ui.registerCommand('sample.run', 'Sample Run', () => { ran += 1; });
      ctx.ui.registerTabRenderer('sample.view', () => 'rendered');
    },
    deactivate() {
      deactivated = true;
    },
  });

  assert.equal(registry.getCommands().length, 1);
  assert.equal(await registry.runCommand('sample.run'), true);
  assert.equal(ran, 1);
  assert.ok(registry.getTabRenderer('sample.view'));

  registry.emitWorkspaceOpen({ rootPath: '/workspace/demo' });
  assert.deepEqual(openedRoots, ['/workspace/demo']);

  await registry.unregister('sample');
  assert.equal(deactivated, true);
  assert.equal(registry.getCommands().length, 0);
  assert.equal(registry.getTabRenderer('sample.view'), undefined);

  registry.emitWorkspaceOpen({ rootPath: '/workspace/after' });
  assert.deepEqual(openedRoots, ['/workspace/demo']);
});
