import { invoke } from './tauriBridge';
import {
  isTypeScriptOrJavaScript,
  type LanguageProject, type LanguageRequest, type LanguageResponse, type LanguageAction, type LanguageActions, type ProjectFile,
} from './languageProtocol';
import type { EditorDocument } from './editorDocument';

/** エディタから使う、言語の機能。同梱の TS／JS の解析と、言語サーバー（LS3、LS4）が実装する */
export interface EditorLanguageService {
  getRevision(): number;
  /** 診断を取り直す必要がある場合に変わる */
  getAnalysisRevision(): number;
  subscribe(listener: () => void): () => void;
  changed(): void;
  supports(action: LanguageAction): boolean;
  /** この文字列の直後で、文字の入力を待たずに補完を出す */
  completesAfter(text: string): boolean;
  analyze(document: EditorDocument, content: string): Promise<LanguageActions['analyze']['output']>;
  absolutePath(relative: string): string;
  request<Action extends LanguageAction>(
    document: EditorDocument | undefined, content: string, action: Action, input: LanguageActions[Action]['input'],
  ): Promise<LanguageActions[Action]['output']>;
}

const DEFAULT_WORKER_IDLE_MS = 60_000;

export class WorkspaceLanguageService implements EditorLanguageService {
  private worker?: Worker;
  private project?: Promise<LanguageProject>;
  private sent?: LanguageProject;
  private sequence = 0;
  private pending = new Map<number, { resolve(result: LanguageActions[LanguageAction]['output']): void; reject(error: Error): void }>();
  private revision = 0;
  private listeners = new Set<() => void>();
  private disposed = false;
  private idleTimer?: ReturnType<typeof setTimeout>;
  private root: string;
  private documents: () => Iterable<EditorDocument>;
  private idleTimeoutMs: number;
  private createWorker: () => Worker;

  constructor(
    root: string,
    documents: () => Iterable<EditorDocument>,
    options?: { idleTimeoutMs?: number; createWorker?: () => Worker },
  ) {
    this.root = root;
    this.documents = documents;
    this.idleTimeoutMs = options?.idleTimeoutMs ?? DEFAULT_WORKER_IDLE_MS;
    this.createWorker = options?.createWorker ?? (() => new Worker(new URL('../workers/languageWorker.ts', import.meta.url), { type: 'module' }));
  }

  getRevision = () => this.revision;
  getAnalysisRevision = () => this.revision;
  supports = () => true;
  completesAfter = (text: string) => text.endsWith('.');

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  changed() {
    this.revision += 1;
    for (const listener of this.listeners) listener();
  }

  invalidate() {
    this.project = undefined;
    this.changed();
  }

  private relativePath(path: string) {
    const windows = /^(?:[A-Za-z]:|\\\\)/.test(this.root);
    const normal = (value: string) => windows ? value.replaceAll('\\', '/') : value;
    const prefix = normal(this.root).replace(/\/$/, '') + '/';
    const candidate = normal(path);
    return candidate.startsWith(prefix) ? candidate.slice(prefix.length) : undefined;
  }

  private clearIdleTimer() {
    if (this.idleTimer !== undefined) {
      clearTimeout(this.idleTimer);
      this.idleTimer = undefined;
    }
  }

  // リクエストが途絶えた状態が続いたら TypeScript ワーカーを終了してメモリを解放する（L2）
  private scheduleIdleShutdown() {
    this.clearIdleTimer();
    if (this.disposed || !this.worker || this.pending.size > 0 || this.idleTimeoutMs <= 0) return;
    this.idleTimer = setTimeout(() => {
      this.idleTimer = undefined;
      if (this.pending.size === 0 && this.worker) {
        this.worker.terminate();
        this.worker = undefined;
        this.sent = undefined;
      }
    }, this.idleTimeoutMs);
  }

  private startWorker() {
    this.clearIdleTimer();
    if (this.worker) return this.worker;
    const worker = this.createWorker();
    worker.onmessage = ({ data }: MessageEvent<LanguageResponse>) => {
      const pending = this.pending.get(data.id);
      if (!pending) return;
      this.pending.delete(data.id);
      if (data.result !== undefined) pending.resolve(data.result);
      else pending.reject(new Error(data.error ?? 'TypeScript analysis failed.'));
      if (this.pending.size === 0) this.scheduleIdleShutdown();
    };
    worker.onerror = () => {
      this.clearIdleTimer();
      for (const pending of this.pending.values()) pending.reject(new Error('Could not load the TypeScript worker.'));
      this.pending.clear();
      worker.terminate();
      this.worker = undefined;
      this.sent = undefined;
    };
    this.worker = worker;
    return worker;
  }

  analyze(document: EditorDocument, content: string) {
    return this.request(document, content, 'analyze', undefined);
  }

  absolutePath(relative: string) {
    const windows = /^(?:[A-Za-z]:|\\\\)/.test(this.root);
    return windows
      ? this.root.replace(/[/\\]$/, '') + '\\' + relative.replaceAll('/', '\\')
      : this.root.replace(/\/$/, '') + '/' + relative;
  }

  problems() {
    return this.request(undefined, '', 'problems', undefined);
  }

  async request<Action extends LanguageAction>(
    document: EditorDocument | undefined, content: string, action: Action, input: LanguageActions[Action]['input'],
  ): Promise<LanguageActions[Action]['output']> {
    const path = document ? this.relativePath(document.path) : '';
    if (path === undefined) throw new Error('File is outside the current language project.');
    let snapshot: LanguageProject | undefined;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      const project = this.project ??= invoke<LanguageProject>('language_project');
      const loaded = await project.catch(error => {
        if (this.project === project) this.project = undefined;
        throw error;
      });
      if (this.disposed) throw new Error('Language project was closed.');
      if (this.project === project) {
        snapshot = loaded;
        break;
      }
    }
    if (!snapshot) throw new Error('The language project changed during loading.');
    const overlays: ProjectFile[] = [];
    for (const other of this.documents()) {
      if (other === document || !other.getSnapshot().loaded) continue;
      const relative = this.relativePath(other.path);
      if (relative && isTypeScriptOrJavaScript(relative)) {
        overlays.push({ path: relative, content: other.getSnapshot().content });
      }
    }
    if (document) overlays.push({ path, content });
    const worker = this.startWorker();
    const id = ++this.sequence;
    const request = { id, project: this.sent === snapshot ? undefined : snapshot, overlays, path, action, input } as LanguageRequest;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve: result => resolve(result as LanguageActions[Action]['output']), reject });
      try {
        worker.postMessage(request);
        this.sent = snapshot;
      } catch (error) {
        this.pending.delete(id);
        reject(error);
      }
    });
  }

  dispose() {
    this.disposed = true;
    this.clearIdleTimer();
    this.revision += 1;
    this.worker?.terminate();
    this.worker = undefined;
    this.sent = undefined;
    for (const pending of this.pending.values()) pending.reject(new Error('Language project was closed.'));
    this.pending.clear();
  }
}
