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

/**
 * 表示する対象を読み直す順序をまとめる。同じ対象の読み込み中に届いた要求は、終わってから
 * 最後の1回だけ実行し、途中の結果も表示する（捨てると、変更が続く間ずっと更新されないため）。
 * 対象が変わった時は、前の対象の結果を捨てる。
 */
export function createReloader<T>(apply: (value: T) => void, fail: (error: unknown) => void) {
  let target: string | undefined;
  let generation = 0;
  let loading = false;
  let next: (() => Promise<T>) | undefined;
  function start(load: () => Promise<T>) {
    const mine = generation;
    loading = true;
    const done = (show: () => void) => {
      if (mine !== generation) return;
      loading = false;
      const queued = next;
      next = undefined;
      show();
      if (queued) start(queued);
    };
    load().then(value => done(() => apply(value)), error => done(() => fail(error)));
  }
  function cancel() {
    generation += 1;
    target = undefined;
    loading = false;
    next = undefined;
  }
  return {
    request(key: string, load: () => Promise<T>) {
      if (key !== target) {
        cancel();
        target = key;
      }
      if (loading) next = load;
      else start(load);
    },
    cancel,
  };
}

/** 対象（フォルダーなど）ごとに `createReloader` を持つ。`target` が変わると前の結果を捨てる。 */
export function createReloaders<T>(apply: (key: string, value: T) => void) {
  const reloaders = new Map<string, ReturnType<typeof createReloader<T>>>();
  return {
    request(key: string, target: string, load: () => Promise<T>) {
      let reloader = reloaders.get(key);
      if (!reloader) {
        // `load` は失敗も値で返すため、ここでは例外を扱わない。
        reloader = createReloader<T>(value => apply(key, value), () => undefined);
        reloaders.set(key, reloader);
      }
      reloader.request(target, load);
    },
  };
}
