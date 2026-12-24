// GB1、GS1: 実行中の Git の操作。画面を閉じても続くため、画面の外に置く
export type GitOperation = 'fetch' | 'pull' | 'push' | 'branch';
type State = { busy?: GitOperation; notice?: string; error?: string };

let state: State = {};
const listeners = new Set<() => void>();

export const getGitOperation = () => state;
export function subscribeGitOperation(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
export function setGitOperation(next: State) {
  state = next;
  for (const listener of listeners) listener();
}

/** 操作を1つだけ実行し、結果を残す。`explain` は、エラーを表示する内容に変える */
export async function runGitOperation(
  busy: GitOperation, run: () => Promise<string | undefined>, explain: (error: unknown) => string,
) {
  if (state.busy) return false;
  setGitOperation({ busy });
  try {
    setGitOperation({ notice: await run() });
    return true;
  } catch (error) {
    setGitOperation({ error: explain(error) });
    return false;
  }
}
