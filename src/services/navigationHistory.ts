// ファイル移動履歴（戻る・進む）と最近開いたファイルの管理（NV-02, NV-03）

export type NavigationLocation = {
  path: string;
  name: string;
  relativePath?: string;
  line?: number;
  column?: number;
};

const MAX_HISTORY = 50;
const MAX_RECENT_FILES = 20;

export class NavigationHistory {
  private entries: NavigationLocation[] = [];
  private index = -1;
  private recent: NavigationLocation[] = [];

  push(entry: NavigationLocation) {
    this.recordRecent(entry);
    const current = this.entries[this.index];
    if (
      current &&
      current.path === entry.path &&
      (current.line ?? 1) === (entry.line ?? 1)
    ) {
      return;
    }
    if (this.index < this.entries.length - 1) {
      this.entries.splice(this.index + 1);
    }
    this.entries.push({ ...entry });
    if (this.entries.length > MAX_HISTORY) {
      this.entries.shift();
    }
    this.index = this.entries.length - 1;
  }

  private recordRecent(entry: NavigationLocation) {
    this.recent = [
      { path: entry.path, name: entry.name, relativePath: entry.relativePath },
      ...this.recent.filter(item => item.path !== entry.path),
    ].slice(0, MAX_RECENT_FILES);
  }

  canBack(): boolean {
    return this.index > 0;
  }

  canForward(): boolean {
    return this.index >= 0 && this.index < this.entries.length - 1;
  }

  back(): NavigationLocation | undefined {
    if (!this.canBack()) return undefined;
    this.index -= 1;
    return this.entries[this.index];
  }

  forward(): NavigationLocation | undefined {
    if (!this.canForward()) return undefined;
    this.index += 1;
    return this.entries[this.index];
  }

  getRecentFiles(): NavigationLocation[] {
    return this.recent;
  }

  renamePath(oldPath: string, newPath: string) {
    const update = (item: NavigationLocation): NavigationLocation => {
      if (item.path === oldPath) {
        const name = newPath.split(/[/\\]/).at(-1) ?? newPath;
        return { ...item, path: newPath, name };
      }
      if (item.path.startsWith(oldPath + '/') || item.path.startsWith(oldPath + '\\')) {
        const nextPath = newPath + item.path.slice(oldPath.length);
        const name = nextPath.split(/[/\\]/).at(-1) ?? nextPath;
        return { ...item, path: nextPath, name };
      }
      return item;
    };
    this.entries = this.entries.map(update);
    this.recent = this.recent.map(update);
  }

  clear() {
    this.entries = [];
    this.index = -1;
    this.recent = [];
  }
}
