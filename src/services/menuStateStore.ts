export type WorkspaceMenuContext = {
  hasPanel: boolean;
  hasEditor: boolean;
  hasActiveFile: boolean;
  hasLanguageService: boolean;
  hasTerminal: boolean;
  canCloseWorkset: boolean;
};

let snapshot: WorkspaceMenuContext = {
  hasPanel: false,
  hasEditor: false,
  hasActiveFile: false,
  hasLanguageService: false,
  hasTerminal: false,
  canCloseWorkset: false,
};

const listeners = new Set<() => void>();

export function getWorkspaceMenuContext(): WorkspaceMenuContext {
  return snapshot;
}

export function subscribeWorkspaceMenuContext(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function updateWorkspaceMenuContext(next: WorkspaceMenuContext) {
  if (
    snapshot.hasPanel === next.hasPanel
    && snapshot.hasEditor === next.hasEditor
    && snapshot.hasActiveFile === next.hasActiveFile
    && snapshot.hasLanguageService === next.hasLanguageService
    && snapshot.hasTerminal === next.hasTerminal
    && snapshot.canCloseWorkset === next.canCloseWorkset
  ) {
    return;
  }
  snapshot = next;
  for (const listener of listeners) listener();
}
