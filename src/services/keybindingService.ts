type KeybindingScope = {
  terminalIntercept?: boolean;
  editor?: boolean;
};

export function canHandleKey(event: KeyboardEvent, scope: KeybindingScope = {}) {
  if (event.defaultPrevented || event.isComposing) return false;
  const target = event.target;
  if (!(target instanceof Element)) return true;
  if (target.closest('.terminal-host')) return scope.terminalIntercept === true;
  return scope.editor !== false || !target.closest('.editor-source');
}
