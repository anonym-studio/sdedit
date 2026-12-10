import type { IndentSetting } from './editorMeta';

export type ActiveEditorStatus = {
  panelId: string;
  path: string;
  line: number;
  column: number;
  lineCount: number;
  selectedChars: number;
  cursorCount: number;
  indent: IndentSetting;
  encoding: 'UTF-8' | 'UTF-8 with BOM';
  lineEnding: 'LF' | 'CRLF' | 'CR';
  language: string;
  languageId: string;
  dirty: boolean;
};

type ActiveEditorActions = {
  goToLine(line: number, column: number): void;
  cycleIndent(): void;
  setLineEnding(ending: 'LF' | 'CRLF' | 'CR'): void;
  setLanguage(languageId: string): void;
};

type StatusBarSnapshot = {
  editor?: ActiveEditorStatus;
};

let snapshot: StatusBarSnapshot = {};
let activeActions: { panelId: string; actions: ActiveEditorActions } | undefined;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of listeners) listener();
}

export function getStatusBarSnapshot() {
  return snapshot;
}

export function subscribeStatusBar(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function setActiveEditorStatus(editor: ActiveEditorStatus, actions?: ActiveEditorActions) {
  snapshot = { editor };
  if (actions) activeActions = { panelId: editor.panelId, actions };
  emit();
}

export function clearActiveEditorStatus(panelId?: string) {
  if (panelId && snapshot.editor?.panelId !== panelId) return;
  if (!snapshot.editor) return;
  snapshot = {};
  if (!panelId || activeActions?.panelId === panelId) activeActions = undefined;
  emit();
}

export function goToActiveEditorLine(line: number, column = 1) {
  activeActions?.actions.goToLine(line, column);
}

export function cycleActiveEditorIndent() {
  activeActions?.actions.cycleIndent();
}

export function setActiveEditorLineEnding(ending: 'LF' | 'CRLF' | 'CR') {
  activeActions?.actions.setLineEnding(ending);
}

export function setActiveEditorLanguage(languageId: string) {
  activeActions?.actions.setLanguage(languageId);
}
