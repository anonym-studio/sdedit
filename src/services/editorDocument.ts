import { ChangeSet, Text } from '@codemirror/state';
import type { EditorConfigProps } from './editorConfig';
import { clearHotExitDraft, readHotExitDraft, renameHotExitDraft, saveHotExitDraft } from './hotExit';
import { getSettings } from './settings';
import { errorMessage, invoke } from './tauriBridge';
import { computeTextChanges } from './textDiff';

export function formatContentOnSave(
  content: string,
  options: { trimTrailingWhitespace: boolean; insertFinalNewline: boolean },
) {
  let next = content;
  if (options.trimTrailingWhitespace) {
    next = next.replace(/[ \t]+(?=\n|$)/g, '');
  }
  if (options.insertFinalNewline && next.length > 0 && !next.endsWith('\n')) {
    next += '\n';
  }
  return next;
}

type FileContent = {
  content: string;
  revision: string;
  readOnly?: boolean;
  totalBytes?: number;
  truncated?: boolean;
};
type Snapshot = {
  content: string;
  dirty: boolean;
  loading: boolean;
  loaded: boolean;
  saving: boolean;
  readOnly: boolean;
  truncated: boolean;
  totalBytes: number;
  mixedLineEndings: boolean;
  error?: string;
  hotExitSkipped?: boolean;
  diskChanged?: boolean;
  diskMissing?: boolean;
};

export class EditorDocument {
  private snapshot: Snapshot = {
    content: '', dirty: false, loading: true, loaded: false, saving: false,
    readOnly: false, truncated: false, totalBytes: 0, mixedLineEndings: false,
  };
  private listeners = new Set<() => void>();
  private viewListeners = new Set<(changes: ChangeSet, source: object | undefined) => void>();
  private revision = '';
  private savedContent = '';
  private bom = '';
  private newline = '\n';
  private manualNewline = false;
  private pendingSave?: Promise<boolean>;
  private refreshVersion = 0;
  private reading?: Promise<void>;
  private readAgain = false;
  private editorConfig: EditorConfigProps = {};

  private currentPath: string;
  private untitled: boolean;
  readonly ready: Promise<void>;
  /** 開いているフォルダーの外のファイル（CL3） */
  readonly external: boolean;
  private notCreated: boolean;

  constructor(path: string, untitled = false, options: { external?: boolean; create?: boolean } = {}) {
    this.external = options.external === true;
    this.notCreated = options.create === true;
    this.currentPath = path;
    this.untitled = untitled;
    if (untitled) {
      // B1: 強制終了等で退避された無題バッファの内容があれば復元する
      const draft = readHotExitDraft(path);
      this.snapshot = {
        ...this.snapshot,
        content: draft?.content ?? '',
        loading: false,
        loaded: true,
        dirty: true,
      };
      this.ready = Promise.resolve();
    } else {
      this.ready = this.load();
    }
  }

  /** コマンドラインで指定され、まだ保存していないファイル（CL5） */
  get isNew() {
    return this.notCreated;
  }

  get isUntitled() {
    return this.untitled;
  }

  /** 読み込みまたは保存をした、ディスクの内容の版 */
  get diskRevision() {
    return this.revision;
  }

  get path() {
    return this.currentPath;
  }

  get encoding(): 'UTF-8' | 'UTF-8 with BOM' {
    return this.bom ? 'UTF-8 with BOM' : 'UTF-8';
  }

  get lineEnding(): 'LF' | 'CRLF' | 'CR' {
    if (this.newline === '\r\n') return 'CRLF';
    if (this.newline === '\r') return 'CR';
    return 'LF';
  }

  // E2: ユーザーがステータスバーから明示的に改行コードを変更した場合、セッション中は .editorconfig より優先する
  setLineEnding(ending: 'LF' | 'CRLF' | 'CR') {
    if (this.snapshot.readOnly) return;
    const next = ending === 'CRLF' ? '\r\n' : ending === 'CR' ? '\r' : '\n';
    this.manualNewline = true;
    if (this.newline === next && !this.snapshot.mixedLineEndings) return;
    this.newline = next;
    this.update({ dirty: true, mixedLineEndings: false });
  }

  setEditorConfig(config: EditorConfigProps) {
    this.editorConfig = config;
    if (!this.manualNewline) {
      if (config.endOfLine === 'crlf') this.newline = '\r\n';
      else if (config.endOfLine === 'cr') this.newline = '\r';
      else if (config.endOfLine === 'lf') this.newline = '\n';
    }
  }

  // 名前変更時に未保存内容と編集状態を保ったまま新パスへ追従する（N14）
  rename(nextPath: string) {
    if (this.currentPath === nextPath) return;
    renameHotExitDraft(this.currentPath, nextPath);
    this.currentPath = nextPath;
    if (this.snapshot.diskMissing || this.snapshot.diskChanged) {
      this.update({ diskChanged: false, diskMissing: false, error: undefined });
    }
  }

  canApply(expected: string) {
    const status = this.snapshot;
    return status.loaded && !status.readOnly && !status.saving && !status.diskChanged && status.content === expected;
  }

  async matchesDisk() {
    const expectedRevision = this.revision;
    const { revision } = await invoke<FileContent>('fs_read_file', { path: this.path });
    return expectedRevision === revision && this.revision === revision;
  }

  applyChanges(changes: ChangeSet) {
    this.edit(changes, changes.apply(Text.of(this.snapshot.content.split('\n'))).toString(), undefined);
  }

  getSnapshot = () => this.snapshot;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  subscribeView(listener: (changes: ChangeSet, source: object | undefined) => void) {
    this.viewListeners.add(listener);
    return () => { this.viewListeners.delete(listener); };
  }

  private update(patch: Partial<Snapshot>) {
    this.snapshot = { ...this.snapshot, ...patch };
    for (const listener of this.listeners) listener();
  }

  private async load() {
    try {
      const file = await invoke<FileContent>('fs_read_file', { path: this.path });
      this.notCreated = false;
      this.applyDiskContent(file.content, file.revision, file.readOnly, file.truncated, file.totalBytes);
      // ED-06: 未保存の退避内容があれば復元し、ディスクが変わっていれば競合として示す
      if (!file.readOnly) {
        const draft = readHotExitDraft(this.path);
        if (draft && draft.content !== this.savedContent) {
          const diskChanged = draft.baseRevision !== this.revision;
          this.update({
            content: draft.content,
            dirty: true,
            diskChanged,
            error: diskChanged ? 'Restored unsaved edits, but the file changed on disk.' : undefined,
          });
        } else if (draft) {
          clearHotExitDraft(this.path);
        }
      }
    } catch (error) {
      if (this.notCreated && errorMessage(error) === 'not_found') {
        const draft = readHotExitDraft(this.path);
        this.update({ content: draft?.content ?? '', dirty: Boolean(draft?.content), loading: false, loaded: true });
        return;
      }
      this.update({ loading: false, error: errorMessage(error) });
    }
  }

  private applyDiskContent(
    content: string,
    revision: string,
    readOnly = false,
    truncated = false,
    totalBytes = content.length,
  ) {
    this.bom = content.startsWith('\uFEFF') ? '\uFEFF' : '';
    if (!this.manualNewline) {
      this.newline = content.match(/\r\n|\n|\r/)?.[0] ?? '\n';
      // R3-9: 外部変更の再読み込み後も .editorconfig の改行指定を保持する
      if (this.editorConfig.endOfLine === 'crlf') this.newline = '\r\n';
      else if (this.editorConfig.endOfLine === 'cr') this.newline = '\r';
      else if (this.editorConfig.endOfLine === 'lf') this.newline = '\n';
    }
    const mixedLineEndings = Array.from(content.matchAll(/\r\n|\n|\r/g))
      .some(([ending]) => ending !== this.newline);
    this.savedContent = content.slice(this.bom.length).replace(/\r\n?/g, '\n');
    this.revision = revision;
    const before = this.snapshot.content;
    this.update({
      content: this.savedContent, dirty: false, loaded: true, loading: false,
      readOnly, truncated, totalBytes,
      mixedLineEndings, error: undefined, diskChanged: false, diskMissing: false,
    });
    if (before !== this.savedContent) {
      const specs = computeTextChanges(before, this.savedContent);
      if (specs.length) {
        const changes = ChangeSet.of(specs, before.length);
        for (const listener of this.viewListeners) listener(changes, this);
      }
    }
  }

  async reload() {
    if (this.untitled) return;
    if (this.snapshot.dirty) {
      try {
        const confirmed = await invoke<boolean>('confirm_document_reload', {
          name: this.path.slice(this.path.lastIndexOf('/') + 1).split('\\').at(-1),
        });
        if (!confirmed) return;
      } catch (error) {
        this.update({ error: errorMessage(error) });
        return;
      }
    }
    await this.refresh(true);
  }

  async refresh(discard = false): Promise<void> {
    if (this.untitled) return;
    // FR1: 読み込み中に届いた変更は、読み込みの後に取り直す。
    if (this.snapshot.loading) await this.ready;
    if (discard) return this.readDisk(true);
    // FR1: 読み込み中の要求はまとめ、終わってからもう一度読む。途中の結果を捨てると、
    // 書き込みが続く間ずっと表示が更新されないため。
    this.readAgain = true;
    this.reading ??= (async () => {
      try {
        while (this.readAgain) {
          this.readAgain = false;
          await this.readDisk(false);
        }
      } finally {
        this.reading = undefined;
      }
    })();
    return this.reading;
  }

  private async readDisk(discard: boolean) {
    if (this.pendingSave) await this.pendingSave;
    const version = ++this.refreshVersion;
    const previousRevision = this.revision;
    const previousContent = this.snapshot.content;
    try {
      const file = await invoke<FileContent>('fs_read_file', { path: this.path });
      if (version !== this.refreshVersion || this.revision !== previousRevision || this.pendingSave) return;
      this.notCreated = false;
      if (file.revision === this.revision && !discard) {
        if (this.snapshot.diskChanged || this.snapshot.diskMissing) {
          this.update({ diskChanged: false, diskMissing: false, error: undefined });
        }
        return;
      }
      if (this.snapshot.dirty && (!discard || previousContent !== this.snapshot.content)) {
        this.update({ diskChanged: true, diskMissing: false, error: 'The file changed on disk. Your edits are still in this tab.' });
      } else {
        clearHotExitDraft(this.path);
        this.applyDiskContent(file.content, file.revision, file.readOnly, file.truncated, file.totalBytes);
      }
    } catch (error) {
      if (version !== this.refreshVersion || this.revision !== previousRevision || this.pendingSave) return;
      const message = errorMessage(error);
      const missing = message === 'not_found';
      if (missing && this.notCreated) return;
      this.update({
        diskChanged: true,
        diskMissing: missing,
        error: missing ? 'The file was removed from disk.' : message,
      });
    }
  }

  edit(changes: ChangeSet, content: string, source: object | undefined) {
    if (this.snapshot.readOnly) return;
    const dirty = this.untitled ? true : content !== this.savedContent;
    let hotExitSkipped = false;
    if (dirty) {
      const result = saveHotExitDraft(this.path, content, this.untitled ? '' : this.revision, this.untitled);
      hotExitSkipped = result === 'too_large' || result === 'storage_error';
    } else {
      clearHotExitDraft(this.path);
    }
    this.update({ content, dirty, hotExitSkipped });
    for (const listener of this.viewListeners) listener(changes, source);
  }

  async saveAs(): Promise<string | null> {
    if (!this.snapshot.loaded) return null;
    try {
      const baseName = this.path.split(/[/\\]/).at(-1);
      const target = await invoke<string | null>('pick_document_copy', {
        path: this.path,
        defaultName: this.untitled ? baseName : undefined,
      });
      if (!target) return null;
      const content = this.snapshot.content;
      const { revision } = await invoke<{ revision: string }>('fs_write_file', {
        path: target,
        content: this.bom + content.replaceAll('\n', this.newline),
        expectedRevision: null,
      });
      if (this.untitled) {
        clearHotExitDraft(this.currentPath);
        this.untitled = false;
        this.currentPath = target;
        this.revision = revision;
        this.savedContent = content;
        this.update({ dirty: false, hotExitSkipped: false, error: undefined });
      }
      return target;
    } catch (error) {
      const message = errorMessage(error);
      this.update({
        error: message === 'conflict'
          ? 'That destination file already exists. Choose a new file name.'
          : message,
      });
      return null;
    }
  }

  save(): Promise<boolean> {
    if (this.snapshot.readOnly) return Promise.resolve(false);
    if (this.pendingSave) return this.pendingSave;
    if (this.untitled) {
      this.update({ saving: true, error: undefined });
      this.pendingSave = this.finishSave(this.saveAs().then(savedPath => savedPath !== null));
      return this.pendingSave;
    }
    if (!this.snapshot.dirty && !this.notCreated) return Promise.resolve(true);
    const settings = getSettings();
    const formatted = formatContentOnSave(this.snapshot.content, {
      trimTrailingWhitespace: this.editorConfig.trimTrailingWhitespace ?? settings.editorTrimTrailingWhitespace,
      insertFinalNewline: this.editorConfig.insertFinalNewline ?? settings.editorInsertFinalNewline,
    });
    if (formatted !== this.snapshot.content) {
      const specs = computeTextChanges(this.snapshot.content, formatted);
      if (specs.length) {
        this.edit(ChangeSet.of(specs, this.snapshot.content.length), formatted, undefined);
      }
    }
    const content = this.snapshot.content;
    this.update({ saving: true, error: undefined });
    this.pendingSave = this.finishSave(this.write(content));
    return this.pendingSave;
  }

  async diskVersion() {
    try {
      return await invoke<FileContent>('fs_read_file', { path: this.path });
    } catch (error) {
      if (errorMessage(error) === 'not_found') return null;
      throw error;
    }
  }

  resolveConflict(saveCopy: boolean) {
    if (this.pendingSave) return this.pendingSave;
    this.update({ saving: true });
    this.pendingSave = this.finishSave(this.writeConflict(saveCopy));
    return this.pendingSave;
  }

  private async writeConflict(saveCopy: boolean) {
    try {
      if (saveCopy) {
        const path = await invoke<string | null>('pick_document_copy', { path: this.path });
        if (!path) return false;
        await invoke('fs_write_file', {
          path, content: this.bom + this.snapshot.content.replaceAll('\n', this.newline), expectedRevision: null,
        });
        this.update({
          error: this.snapshot.diskMissing
            ? 'The file was removed from disk.'
            : 'The file changed on disk. Your edits are still in this tab.',
        });
        return true;
      }
      const disk = await this.diskVersion();
      const confirmed = await invoke<boolean>('confirm_document_replace', { path: this.path, recreate: disk === null });
      if (!confirmed) return false;
      return await this.write(this.snapshot.content, disk?.revision ?? null);
    } catch (error) {
      const message = errorMessage(error);
      this.update({
        error: saveCopy && message === 'conflict'
          ? 'That destination file already exists. Choose a new file name.'
          : message,
      });
      return false;
    }
  }

  private async write(content: string, expectedRevision: string | null = this.notCreated ? null : this.revision) {
    try {
      const { revision } = await invoke<{ revision: string }>('fs_write_file', {
        path: this.path, content: this.bom + content.replaceAll('\n', this.newline),
        expectedRevision,
      });
      this.notCreated = false;
      this.revision = revision;
      this.savedContent = content;
      const stillDirty = this.snapshot.content !== content;
      if (stillDirty) saveHotExitDraft(this.path, this.snapshot.content, revision);
      else clearHotExitDraft(this.path);
      this.update({
        dirty: stillDirty,
        mixedLineEndings: false,
        diskChanged: false,
        diskMissing: false,
        error: undefined,
      });
      return true;
    } catch (error) {
      const message = errorMessage(error);
      this.update({ diskChanged: this.snapshot.diskChanged || message === 'conflict', error: message === 'conflict'
        ? 'The file changed on disk or was removed. Your edits are still in this tab.'
        : message });
      return false;
    }
  }

  private async finishSave(operation: Promise<boolean>) {
    try {
      return await operation;
    } finally {
      this.pendingSave = undefined;
      this.update({ saving: false });
    }
  }

  async confirmClose() {
    if (this.pendingSave && !await this.pendingSave) return false;
    if (!this.snapshot.dirty) return true;
    const name = this.path.split(/[/\\]/).at(-1);
    try {
      const choice = await invoke<'save' | 'discard' | 'cancel'>('confirm_document_close', { name });
      if (choice === 'save') return await this.save() && !this.snapshot.dirty;
      if (choice === 'discard') {
        clearHotExitDraft(this.path);
        return true;
      }
      return false;
    } catch (error) {
      this.update({ error: errorMessage(error) });
      return false;
    }
  }
}
