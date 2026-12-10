import type {
  AgentActivityState,
  Disposable,
  PluginCommand,
  PluginContext,
  PluginHostBridge,
  PluginPermission,
  TabRenderer,
  WorkspacePlugin,
} from './types';

type EventName = 'agentStateChange' | 'fileSaved' | 'workspaceOpen';

type EventPayloads = {
  agentStateChange: { sessionId: string; state: AgentActivityState; message?: string };
  fileSaved: { filePath: string };
  workspaceOpen: { rootPath: string };
};

// Phase 3 の外部プラグイン解放に向けた内部境界レジストリ（権限チェックとライフサイクル管理を担当）
export class PluginRegistry {
  private plugins = new Map<string, { plugin: WorkspacePlugin; disposables: Disposable[] }>();
  private commands = new Map<string, PluginCommand>();
  private tabRenderers = new Map<string, { pluginId: string; renderer: TabRenderer }>();
  private listeners: { [K in EventName]: Set<(payload: EventPayloads[K]) => void> } = {
    agentStateChange: new Set(),
    fileSaved: new Set(),
    workspaceOpen: new Set(),
  };
  private host: PluginHostBridge = {};

  setHostBridge(bridge: PluginHostBridge) {
    this.host = bridge;
  }

  private assertPermission(plugin: WorkspacePlugin, permission: PluginPermission) {
    if (!plugin.manifest.permissions.includes(permission)) {
      throw new Error(`Plugin "${plugin.manifest.id}" lacks required permission: ${permission}`);
    }
  }

  async register(plugin: WorkspacePlugin) {
    const { id } = plugin.manifest;
    if (!id.trim()) throw new Error('Plugin manifest id is required.');
    if (this.plugins.has(id)) throw new Error(`Plugin "${id}" is already registered.`);

    const disposables: Disposable[] = [];
    const track = (disposable: Disposable): Disposable => {
      disposables.push(disposable);
      return disposable;
    };

    const subscribe = <K extends EventName>(
      event: K,
      cb: (payload: EventPayloads[K]) => void,
    ): Disposable => {
      const set = this.listeners[event];
      set.add(cb);
      return track({ dispose: () => { set.delete(cb); } });
    };

    const ctx: PluginContext = {
      events: {
        onAgentStateChange: cb => subscribe('agentStateChange', cb),
        onFileSaved: cb => subscribe('fileSaved', cb),
        onWorkspaceOpen: cb => subscribe('workspaceOpen', cb),
      },
      ui: {
        registerTabRenderer: (viewId, renderer) => {
          this.assertPermission(plugin, 'ui:register_tab');
          if (this.tabRenderers.has(viewId)) {
            throw new Error(`Tab renderer "${viewId}" is already registered.`);
          }
          this.tabRenderers.set(viewId, { pluginId: id, renderer });
          return track({
            dispose: () => {
              if (this.tabRenderers.get(viewId)?.pluginId === id) {
                this.tabRenderers.delete(viewId);
              }
            },
          });
        },
        registerCommand: (commandId, title, handler) => {
          this.assertPermission(plugin, 'ui:register_command');
          if (this.commands.has(commandId)) {
            throw new Error(`Command "${commandId}" is already registered.`);
          }
          this.commands.set(commandId, { id: commandId, title, pluginId: id, handler });
          return track({
            dispose: () => {
              if (this.commands.get(commandId)?.pluginId === id) {
                this.commands.delete(commandId);
              }
            },
          });
        },
      },
      api: {
        openTab: async tab => {
          this.assertPermission(plugin, 'ui:register_tab');
          if (!this.host.openTab) throw new Error('Host openTab API is not available.');
          return this.host.openTab(tab);
        },
        splitTerminal: async opts => {
          this.assertPermission(plugin, 'terminal:spawn');
          if (!this.host.splitTerminal) throw new Error('Host splitTerminal API is not available.');
          return this.host.splitTerminal(opts);
        },
        sendToTerminal: async (sessionId, text) => {
          this.assertPermission(plugin, 'terminal:write');
          if (!this.host.sendToTerminal) throw new Error('Host sendToTerminal API is not available.');
          return this.host.sendToTerminal(sessionId, text);
        },
        appendOutput: (channel, line) => {
          this.host.appendOutput?.(channel, line);
        },
        reportProblems: (source, items) => {
          this.host.reportProblems?.(source, items);
        },
      },
    };

    this.plugins.set(id, { plugin, disposables });
    try {
      await plugin.activate(ctx);
    } catch (error) {
      await this.unregister(id);
      throw error;
    }
  }

  async unregister(id: string) {
    const entry = this.plugins.get(id);
    if (!entry) return;
    this.plugins.delete(id);
    try {
      await entry.plugin.deactivate?.();
    } finally {
      for (const disposable of entry.disposables.splice(0)) {
        disposable.dispose();
      }
    }
  }

  getCommands(): ReadonlyArray<Pick<PluginCommand, 'id' | 'title' | 'pluginId'>> {
    return [...this.commands.values()].map(({ id, title, pluginId }) => ({ id, title, pluginId }));
  }

  async runCommand(commandId: string): Promise<boolean> {
    const command = this.commands.get(commandId);
    if (!command) return false;
    await command.handler();
    return true;
  }

  getTabRenderer(viewId: string): TabRenderer | undefined {
    return this.tabRenderers.get(viewId)?.renderer;
  }

  emitAgentStateChange(payload: EventPayloads['agentStateChange']) {
    for (const listener of this.listeners.agentStateChange) listener(payload);
  }

  emitFileSaved(payload: EventPayloads['fileSaved']) {
    for (const listener of this.listeners.fileSaved) listener(payload);
  }

  emitWorkspaceOpen(payload: EventPayloads['workspaceOpen']) {
    for (const listener of this.listeners.workspaceOpen) listener(payload);
  }
}

export const pluginRegistry = new PluginRegistry();
