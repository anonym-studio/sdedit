export type AgentActivityState =
  | 'idle'
  | 'running'
  | 'needs_attention'
  | 'completed'
  | 'error';

export type TabItem = {
  id: string;
  kind: string;
  title?: string;
  params?: Record<string, unknown>;
};

export type PluginPermission =
  | 'workspace:read'
  | 'workspace:write'
  | 'terminal:spawn'
  | 'terminal:write'
  | 'ui:register_tab'
  | 'ui:register_command';

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  permissions: PluginPermission[];
}

export interface Disposable {
  dispose(): void;
}

export interface ProblemItem {
  filePath: string;
  line: number;
  column: number;
  severity: 'error' | 'warning' | 'info';
  message: string;
  code?: string;
}

export type TabRenderer = (props: {
  tabId: string;
  params?: Record<string, unknown>;
}) => unknown;

export interface PluginCommand {
  id: string;
  title: string;
  pluginId: string;
  handler: () => void | Promise<void>;
}

export interface PluginHostBridge {
  openTab?: (tab: Omit<TabItem, 'id'>) => Promise<string>;
  splitTerminal?: (opts: { direction: 'right' | 'bottom'; command?: string; title?: string }) => Promise<string>;
  sendToTerminal?: (sessionId: string, text: string) => Promise<void>;
  appendOutput?: (channel: string, line: string) => void;
  reportProblems?: (source: string, items: ProblemItem[]) => void;
}

export interface PluginContext {
  events: {
    onAgentStateChange: (
      cb: (e: { sessionId: string; state: AgentActivityState; message?: string }) => void,
    ) => Disposable;
    onFileSaved: (cb: (e: { filePath: string }) => void) => Disposable;
    onWorkspaceOpen: (cb: (e: { rootPath: string }) => void) => Disposable;
  };
  ui: {
    registerTabRenderer: (viewId: string, renderer: TabRenderer) => Disposable;
    registerCommand: (
      commandId: string,
      title: string,
      handler: () => void | Promise<void>,
    ) => Disposable;
  };
  api: {
    openTab: (tab: Omit<TabItem, 'id'>) => Promise<string>;
    splitTerminal: (opts: { direction: 'right' | 'bottom'; command?: string; title?: string }) => Promise<string>;
    sendToTerminal: (sessionId: string, text: string) => Promise<void>;
    appendOutput: (channel: string, line: string) => void;
    reportProblems: (source: string, items: ProblemItem[]) => void;
  };
}

export interface WorkspacePlugin {
  manifest: PluginManifest;
  activate(ctx: PluginContext): void | Promise<void>;
  deactivate?(): void | Promise<void>;
}
