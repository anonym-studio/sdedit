// 外部のファイル変更を表示へ反映するための小さな部品（FW2〜FW4）

/** 同じキーの要求のうち、最後の応答だけを採用する。戻り値は「まだ最新か」を返す */
export function createLatest() {
  const sequence = new Map<string, number>();
  return (key: string) => {
    const ticket = (sequence.get(key) ?? 0) + 1;
    sequence.set(key, ticket);
    return () => sequence.get(key) === ticket;
  };
}

/** ファイルごとの版。値が変わったら、そのファイルを読み直す */
export function createFileVersions() {
  let counter = 0;
  let everything = 0;
  const changed = new Map<string, number>();
  const listeners = new Set<() => void>();
  const notify = () => { for (const listener of listeners) listener(); };
  return {
    bump(paths: Iterable<string>) {
      counter += 1;
      for (const path of paths) changed.set(path, counter);
      notify();
    },
    bumpAll() {
      everything = ++counter;
      changed.clear();
      notify();
    },
    /** 自身か上位のフォルダーが最後に変わった時の番号 */
    version(path: string) {
      let latest = everything;
      for (let current = path; current;) {
        latest = Math.max(latest, changed.get(current) ?? 0);
        const separator = Math.max(current.lastIndexOf('/'), current.lastIndexOf('\\'));
        current = separator > 0 ? current.slice(0, separator) : '';
      }
      return latest;
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
  };
}

export const fileVersions = createFileVersions();

/** `interval` の間に1回だけ実行する */
export function throttle(run: () => void, interval: number, now: () => number = Date.now) {
  let last = -Infinity;
  return () => {
    const at = now();
    if (at - last < interval) return;
    last = at;
    run();
  };
}
