import { invoke } from './tauriBridge';
import {
  isTypeScriptOrJavaScript,
  type LanguageProject, type LanguageRequest, type LanguageResponse, type LanguageResult, type ProjectFile,
} from './languageProtocol';
import type { EditorDocument } from './editorDocument';

export class WorkspaceLanguageService {
  private worker?: Worker;
  private project?: Promise<LanguageProject>;
  private sent?: LanguageProject;
  private sequence = 0;
  private pending = new Map<number, { resolve(result: LanguageResult): void; reject(error: Error): void }>();
  private revision = 0;
  private listeners = new Set<() => void>();
  private disposed = false;

  constructor(private root: string, private documents: () => Iterable<EditorDocument>) {}

  getRevision = () => this.revision;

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

  private startWorker() {
    if (this.worker) return this.worker;
    const worker = new Worker(new URL('../workers/languageWorker.ts', import.meta.url), { type: 'module' });
    worker.onmessage = ({ data }: MessageEvent<LanguageResponse>) => {
      const pending = this.pending.get(data.id);
      if (!pending) return;
      this.pending.delete(data.id);
      if (data.result) pending.resolve(data.result);
      else pending.reject(new Error(data.error ?? 'TypeScript analysis failed.'));
    };
    worker.onerror = () => {
      for (const pending of this.pending.values()) pending.reject(new Error('Could not load the TypeScript worker.'));
      this.pending.clear();
      worker.terminate();
      this.worker = undefined;
      this.sent = undefined;
    };
    this.worker = worker;
    return worker;
  }

  async analyze(document: EditorDocument, content: string): Promise<LanguageResult> {
    const path = this.relativePath(document.path);
    if (!path) throw new Error('File is outside the current language project.');
    const project = this.project ??= invoke<LanguageProject>('language_project');
    const snapshot = await project.catch(error => {
      if (this.project === project) this.project = undefined;
      throw error;
    });
    if (this.disposed) throw new Error('Language project was closed.');
    if (this.project !== project) return this.analyze(document, content);
    const overlays: ProjectFile[] = [];
    for (const other of this.documents()) {
      if (other === document || !other.getSnapshot().loaded) continue;
      const relative = this.relativePath(other.path);
      if (relative && isTypeScriptOrJavaScript(relative)) {
        overlays.push({ path: relative, content: other.getSnapshot().content });
      }
    }
    overlays.push({ path, content });
    const worker = this.startWorker();
    const id = ++this.sequence;
    const request: LanguageRequest = { id, project: this.sent === snapshot ? undefined : snapshot, overlays, path };
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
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
    this.worker?.terminate();
    for (const pending of this.pending.values()) pending.reject(new Error('Language project was closed.'));
    this.pending.clear();
  }
}
