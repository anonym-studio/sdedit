import { isGeneratedPath } from './workspaceChanges';
import type { EditorDocument } from './editorDocument';
import type {
  CompletionEntry, LanguageAction, LanguageActions, LanguageEdit, LanguageResult, ProjectProblem, RenamePlan, SignatureHelpInfo, SourceLocation,
  TypeDiagnostic,
} from './languageProtocol';
import type { EditorLanguageService } from './languageService';
import { invoke, listen } from './tauriBridge';

export const serverLanguages = ['rust', 'python'] as const;
export type ServerLanguage = (typeof serverLanguages)[number];
export const serverLanguageNames: Record<ServerLanguage, string> = { rust: 'Rust', python: 'Python' };

export type ServerState = 'stopped' | 'disabled' | 'unavailable' | 'untrusted' | 'starting' | 'preparing' | 'ready' | 'failed';
export type ServerStatus = {
  state: ServerState;
  program: string | null;
  message: string | null;
  features: string[];
  triggers: string[];
};

type Position = { line: number; character: number };
type Range = { start: Position; end: Position };
type TextEdit = { range: Range; newText: string };
type ServerDiagnostic = { range: Range; severity?: number; message: string; source?: string };
type CompletionItem = {
  label: string;
  labelDetails?: { detail?: string; description?: string };
  kind?: number;
  detail?: string;
  sortText?: string;
  insertText?: string;
  textEdit?: { newText: string; range?: Range; replace?: Range };
  additionalTextEdits?: TextEdit[];
};
type Markup = string | { value: string; language?: string; kind?: string };

const stopped: ServerStatus = { state: 'stopped', program: null, message: null, features: [], triggers: [] };
const SYNC_DELAY = 150;

export function serverLanguage(path: string): ServerLanguage | undefined {
  if (/\.rs$/i.test(path)) return 'rust';
  if (/\.pyi?$/i.test(path)) return 'python';
  return undefined;
}

/** LSP の位置（行と UTF-16 の桁）と、エディタの位置の変換。エディタの改行は LF に揃っている */
export class TextPositions {
  private starts = [0];
  private content: string;

  constructor(content: string) {
    this.content = content;
    for (let index = content.indexOf('\n'); index >= 0; index = content.indexOf('\n', index + 1)) {
      this.starts.push(index + 1);
    }
  }

  offset({ line, character }: Position) {
    if (line >= this.starts.length) return this.content.length;
    const end = line + 1 < this.starts.length ? this.starts[line + 1] - 1 : this.content.length;
    return Math.min(this.starts[line] + character, end);
  }

  position(offset: number): Position {
    let low = 0;
    let high = this.starts.length - 1;
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      if (this.starts[middle] <= offset) low = middle;
      else high = middle - 1;
    }
    return { line: low, character: offset - this.starts[low] };
  }

  edits(edits: TextEdit[]): LanguageEdit[] {
    return edits
      .map(({ range, newText }) => ({ from: this.offset(range.start), to: this.offset(range.end), insert: newText }))
      .sort((a, b) => a.from - b.from || a.to - b.to);
  }
}

/** Markdown の説明を、コードの部分と文章に分ける */
export function hoverText(contents: Markup | Markup[]) {
  const code: string[] = [];
  const prose: string[] = [];
  for (const part of Array.isArray(contents) ? contents : [contents]) {
    if (typeof part !== 'string' && part.language) {
      code.push(part.value);
      continue;
    }
    const value = typeof part === 'string' ? part : part.value;
    let last = 0;
    for (const match of value.matchAll(/^```[^\n]*\n([\s\S]*?)\n?^```[ \t]*$/gm)) {
      prose.push(value.slice(last, match.index));
      code.push(match[1]);
      last = match.index + match[0].length;
    }
    prose.push(value.slice(last));
  }
  const documentation = prose.map(text => text.replace(/^-{3,}\s*$/gm, '').trim()).filter(Boolean).join('\n\n');
  return code.length ? { text: code.join('\n\n'), documentation } : { text: documentation, documentation: '' };
}

const completionKinds: Record<number, string> = {
  2: 'method', 3: 'function', 4: 'function', 5: 'property', 6: 'variable', 7: 'class', 8: 'interface', 9: 'namespace',
  10: 'property', 13: 'enum', 14: 'keyword', 20: 'property', 21: 'const', 22: 'class', 25: 'type',
};

function signatureInfo(help: {
  signatures?: { label: string; documentation?: Markup; parameters?: { label: string | [number, number]; documentation?: Markup }[]; activeParameter?: number }[];
  activeSignature?: number;
  activeParameter?: number;
} | null): SignatureHelpInfo | null {
  const signature = help?.signatures?.[help.activeSignature ?? 0] ?? help?.signatures?.[0];
  if (!signature) return null;
  let searchFrom = 0;
  const ranges = (signature.parameters ?? []).map(({ label }) => {
    const from = typeof label === 'string' ? Math.max(0, signature.label.indexOf(label, searchFrom)) : label[0];
    const to = typeof label === 'string' ? from + label.length : label[1];
    searchFrom = to;
    return { from, to };
  });
  const text = (markup?: Markup) => typeof markup === 'string' ? markup : markup?.value ?? '';
  return {
    prefix: ranges.length ? signature.label.slice(0, ranges[0].from) : signature.label,
    suffix: ranges.length ? signature.label.slice(ranges.at(-1)!.to) : '',
    separator: ranges.length > 1 ? signature.label.slice(ranges[0].to, ranges[1].from) : ', ',
    parameters: ranges.map(({ from, to }, index) => ({
      label: signature.label.slice(from, to), documentation: text(signature.parameters?.[index].documentation),
    })),
    activeParameter: signature.activeParameter ?? help?.activeParameter ?? 0,
    documentation: text(signature.documentation),
  };
}

type Tracked = { document: EditorDocument; sent?: string; dirty: boolean; timer?: ReturnType<typeof setTimeout>; unsubscribe(): void };

/** 1つの言語のサーバー。`WorkspaceLanguageService`（TS／JS）と同じ形で、エディタから使う */
export class ServerLanguageService implements EditorLanguageService {
  private revision = 0;
  private analysisRevision = 0;
  private listeners = new Set<() => void>();
  private completions = new Map<string, CompletionItem>();
  readonly tracked = new Map<string, Tracked>();
  readonly diagnostics = new Map<string, ServerDiagnostic[]>();
  status = stopped;
  readonly language: ServerLanguage;
  private root: string;

  constructor(root: string, language: ServerLanguage) {
    this.root = root;
    this.language = language;
  }

  getRevision = () => this.revision;
  getAnalysisRevision = () => this.analysisRevision;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  changed() {
    this.revision += 1;
  }

  get live() {
    return this.status.state === 'ready' || this.status.state === 'preparing';
  }

  supports(action: LanguageAction) {
    if (!this.live) return false;
    if (action === 'analyze' || action === 'problems') return true;
    return this.status.features.includes(action === 'completionDetails' ? 'completion' : action);
  }

  completesAfter(text: string) {
    return text.endsWith('.') || (this.language === 'rust' && text.endsWith('::'));
  }

  private notify() {
    this.analysisRevision += 1;
    for (const listener of this.listeners) listener();
  }

  setStatus(status: ServerStatus) {
    this.status = status;
    if (!this.live) this.diagnostics.clear();
    this.changed();
    this.notify();
  }

  setDiagnostics(path: string, diagnostics: ServerDiagnostic[]) {
    if (diagnostics.length) this.diagnostics.set(path, diagnostics);
    else if (!this.diagnostics.delete(path)) return;
    this.notify();
  }

  absolutePath(relative: string) {
    if (/^(?:\/|[A-Za-z]:|\\\\)/.test(relative)) return relative;
    const windows = /^(?:[A-Za-z]:|\\\\)/.test(this.root);
    return this.root.replace(/[/\\]$/, '') + (windows ? '\\' + relative.replaceAll('/', '\\') : '/' + relative);
  }

  relativePath(path: string) {
    const prefix = this.root.replace(/[/\\]$/, '');
    return path.startsWith(prefix) && /[/\\]/.test(path[prefix.length] ?? '')
      ? path.slice(prefix.length + 1).replaceAll('\\', '/')
      : undefined;
  }

  track(document: EditorDocument) {
    const path = document.path;
    const entry: Tracked = { document, dirty: document.getSnapshot().dirty, unsubscribe: () => undefined };
    entry.unsubscribe = document.subscribe(() => {
      const { dirty, content } = document.getSnapshot();
      const saved = entry.dirty && !dirty;
      entry.dirty = dirty;
      if (saved) {
        this.sync(path, content);
        void invoke('lsp_save', { path }).catch(() => undefined);
      } else if (content !== entry.sent) {
        clearTimeout(entry.timer);
        entry.timer = setTimeout(() => this.sync(path, document.getSnapshot().content), SYNC_DELAY);
      }
    });
    this.tracked.set(path, entry);
    this.sync(path, document.getSnapshot().content);
  }

  untrack(path: string) {
    const entry = this.tracked.get(path);
    if (!entry) return;
    clearTimeout(entry.timer);
    entry.unsubscribe();
    this.tracked.delete(path);
    void invoke('lsp_close', { path }).catch(() => undefined);
  }

  /** 内容を送る。バックエンドは呼び出した順に処理するため、後の要求はこの内容で答えられる */
  private sync(path: string, content: string) {
    const entry = this.tracked.get(path);
    if (!entry) return;
    clearTimeout(entry.timer);
    if (entry.sent === content) return;
    entry.sent = content;
    void invoke('lsp_sync', { path, content }).catch(() => { entry.sent = undefined; });
  }

  /** 表示中の内容に合わせた診断。ヒント（4。使われないコードなど）は、警告と紛れるため示さない */
  diagnosticsFor(path: string, content: string): TypeDiagnostic[] {
    const positions = new TextPositions(content);
    return (this.diagnostics.get(path) ?? []).filter(({ severity }) => severity !== 4).map(({ range, severity, message }) => {
      const from = positions.offset(range.start);
      return {
        from, to: Math.max(from, positions.offset(range.end)), severity: severity === 1 || severity === undefined ? 'error' : severity === 2 ? 'warning' : 'info', message,
      };
    });
  }

  async analyze(document: EditorDocument, content: string): Promise<LanguageResult> {
    return { diagnostics: this.diagnosticsFor(document.path, content), symbols: [], limited: false };
  }

  /** エラーと警告だけを一覧にする */
  problems(): ProjectProblem[] {
    return [...this.diagnostics].flatMap(([path, diagnostics]) => {
      const relativePath = this.relativePath(path);
      if (relativePath === undefined) return [];
      return diagnostics.filter(({ severity }) => (severity ?? 1) <= 2).map(({ range, severity, message }): ProjectProblem => ({
        relativePath, line: range.start.line + 1, column: range.start.character + 1,
        severity: severity === 1 || severity === undefined ? 'error' : 'warning', message, language: serverLanguageNames[this.language],
      }));
    }).sort((a, b) => a.relativePath.localeCompare(b.relativePath) || a.line - b.line || a.column - b.column);
  }

  private locations(items: { path: string; start: Position }[]): SourceLocation[] {
    return items.map(({ path, start }) => {
      const relativePath = this.relativePath(path);
      return { relativePath: relativePath ?? path, line: start.line + 1, column: start.character + 1, external: relativePath === undefined };
    });
  }

  /** `sent` は、要求した時にサーバーが持っていた内容。編集の位置は、その内容に対するもの */
  private async renamePlan(files: { path: string; edits: TextEdit[] }[], sent: Map<string, string | undefined>): Promise<RenamePlan> {
    return { files: await Promise.all(files.map(async ({ path, edits }) => {
      const relativePath = this.relativePath(path);
      if (relativePath === undefined) throw new Error('An edit targets a file outside the workspace.');
      const open = this.tracked.get(path)?.document.getSnapshot().content;
      if (open !== sent.get(path)) throw new Error('The project changed. Preview the edits again.');
      let expected = open;
      if (expected === undefined) {
        const file = await invoke<{ content: string; readOnly?: boolean }>('fs_read_file', { path });
        // 先頭だけを読み込んだファイルは編集できず、変更が抜けてしまう
        if (file.readOnly) throw new Error(`${relativePath} is larger than 1 MiB and cannot be edited. Nothing was renamed.`);
        expected = file.content.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n');
      }
      return { relativePath, expected, edits: new TextPositions(expected).edits(edits) };
    })) };
  }

  async request<Action extends LanguageAction>(
    document: EditorDocument | undefined, content: string, action: Action, input: LanguageActions[Action]['input'],
  ): Promise<LanguageActions[Action]['output']> {
    if (!document) throw new Error('Select a file.');
    return await this.run(document, content, action, input) as LanguageActions[Action]['output'];
  }

  private async run(document: EditorDocument, content: string, action: LanguageAction, input: unknown): Promise<unknown> {
    if (!this.supports(action)) throw new Error('The language server does not support this action.');
    const path = document.path;
    this.sync(path, content);
    const positions = new TextPositions(content);
    const send = <T>(query: string, params: object) => invoke<T>('lsp_request', { path, query, params });
    const at = (offset: number) => ({ position: positions.position(offset) });
    switch (action) {
      case 'hover': {
        const offset = input as number;
        const hover = await send<{ contents: Markup | Markup[]; range?: Range } | null>('hover', at(offset));
        const text = hover && hoverText(hover.contents);
        if (!hover || !text?.text) return null;
        return {
          from: hover.range ? positions.offset(hover.range.start) : offset,
          to: hover.range ? positions.offset(hover.range.end) : offset, ...text,
        };
      }
      case 'completion': {
        const result = await send<CompletionItem[] | { items: CompletionItem[] } | null>('completion', at(input as number));
        const items = (Array.isArray(result) ? result : result?.items ?? [])
          .sort((a, b) => (a.sortText ?? a.label).localeCompare(b.sortText ?? b.label));
        this.completions.clear();
        return items.map((item): CompletionEntry => {
          const range = item.textEdit?.range ?? item.textEdit?.replace;
          const detail = [item.labelDetails?.detail, item.labelDetails?.description].filter(Boolean).join(' ').trim();
          const source = detail || item.detail || undefined;
          this.completions.set(`${item.label}\n${source ?? ''}`, item);
          return {
            name: item.label, kind: completionKinds[item.kind ?? 0] ?? 'variable', detail: source, source,
            from: range ? positions.offset(range.start) : undefined,
            to: range ? positions.offset(range.end) : undefined,
            insert: item.textEdit?.newText ?? item.insertText ?? item.label,
            hasAction: true,
            mayHaveAction: !item.additionalTextEdits?.length,
          };
        });
      }
      case 'completionDetails': {
        const { name, source } = input as LanguageActions['completionDetails']['input'];
        const item = this.completions.get(`${name}\n${source ?? ''}`);
        if (!item) return null;
        const edits = item.additionalTextEdits ?? (await send<CompletionItem>('resolve', item)).additionalTextEdits ?? [];
        return { edits: positions.edits(edits) };
      }
      case 'signature':
        return signatureInfo(await send('signature', at(input as number)));
      case 'definition':
        return this.locations(await send('definition', at(input as number)));
      case 'references':
        return this.locations(await send('references', { ...at(input as number), context: { includeDeclaration: true } }));
      case 'format': {
        const indent = /^(\t| +)\S/m.exec(content)?.[1] ?? '    ';
        const edits = await send<TextEdit[] | null>('format', {
          options: { tabSize: indent === '\t' ? 4 : indent.length, insertSpaces: indent !== '\t' },
        });
        return positions.edits(edits ?? []);
      }
      case 'rename': {
        const { position, name } = input as LanguageActions['rename']['input'];
        for (const [other, { document }] of this.tracked) this.sync(other, document.getSnapshot().content);
        const sent = new Map([...this.tracked].map(([other, entry]) => [other, entry.sent]));
        return await this.renamePlan(await send('rename', { ...at(position), newName: name }), sent);
      }
      default:
        throw new Error('The language server does not support this action.');
    }
  }
}

/** ウィンドウで開いているフォルダーの、すべての言語のサーバー */
export class LanguageServerHub {
  readonly services: Record<ServerLanguage, ServerLanguageService>;

  private root: string;

  constructor(root: string) {
    this.root = root;
    this.services = { rust: new ServerLanguageService(root, 'rust'), python: new ServerLanguageService(root, 'python') };
  }

  forFile(path: string) {
    const language = serverLanguage(path);
    return language && this.services[language];
  }

  /** 開いているファイルに合わせて、サーバーに開閉を伝える */
  setDocuments(documents: Iterable<EditorDocument>) {
    const open = new Map<string, EditorDocument>();
    for (const document of documents) {
      const { loaded, readOnly } = document.getSnapshot();
      if (loaded && !readOnly && !document.external && !document.isUntitled) open.set(document.path, document);
    }
    for (const language of serverLanguages) {
      const service = this.services[language];
      for (const [path, entry] of [...service.tracked]) {
        if (open.get(path) !== entry.document) service.untrack(path);
      }
    }
    for (const [path, document] of open) {
      const service = this.forFile(path);
      if (service && !service.tracked.has(path)) service.track(document);
    }
  }

  /** ディスクの変更。閉じているファイルの編集の位置が合わなくなるため、作成済みの名前の変更などを無効にする */
  filesChanged(paths: Iterable<string>) {
    const languages = new Set<ServerLanguage>();
    for (const path of paths) {
      if (isGeneratedPath(this.root, path)) continue;
      const language = serverLanguage(path);
      if (language) languages.add(language);
      // フォルダーの移動や、まとめて通知された場合は、中のファイルが分からない
      else if (path === this.root || !/\.[^/\\]+$/.test(path)) for (const each of serverLanguages) languages.add(each);
    }
    for (const language of languages) this.services[language].changed();
  }

  problems() {
    return serverLanguages.flatMap(language => this.services[language].problems());
  }

  subscribe = (listener: () => void) => {
    const stops = serverLanguages.map(language => this.services[language].subscribe(listener));
    return () => { for (const stop of stops) stop(); };
  };

  getAnalysisRevision = () => serverLanguages.reduce((sum, language) => sum + this.services[language].getAnalysisRevision(), 0);

  /** バックエンドからの通知を受け取る。戻り値で終了する */
  connect(root: string, log: (language: ServerLanguage, text: string) => void) {
    let disposed = false;
    type Payload<T> = { root: string; language: ServerLanguage } & T;
    const on = <T>(event: string, handle: (payload: Payload<T>) => void) =>
      listen<Payload<T>>(event, ({ payload }) => { if (!disposed && payload.root === root) handle(payload); });
    const subscriptions = [
      on<{ status: ServerStatus }>('lsp:status', ({ language, status }) => {
        this.services[language].setStatus(status);
        publishServers(this);
      }),
      on<{ path: string; diagnostics: ServerDiagnostic[] }>('lsp:diagnostics', ({ language, path, diagnostics }) =>
        this.services[language].setDiagnostics(path, diagnostics)),
      on<{ text: string }>('lsp:log', ({ language, text }) => log(language, text)),
    ];
    // 通知を受け取れるようになる前の状態を取り込む
    void Promise.all(subscriptions)
      .then(() => invoke<{ language: ServerLanguage; status: ServerStatus }[]>('lsp_statuses'))
      .then(statuses => {
        if (disposed) return;
        for (const { language, status } of statuses) this.services[language].setStatus(status);
        publishServers(this);
      }).catch(() => undefined);
    publishServers(this);
    return () => {
      disposed = true;
      for (const subscription of subscriptions) void subscription.then(stop => stop()).catch(() => undefined);
      this.setDocuments([]);
      if (activeServers === this) publishServers(undefined);
    };
  }
}

// ステータスバーに表示する、このウィンドウのサーバー
let activeServers: LanguageServerHub | undefined;
let serverVersion = 0;
const serverListeners = new Set<() => void>();

function publishServers(hub: LanguageServerHub | undefined) {
  activeServers = hub;
  serverVersion += 1;
  for (const listener of serverListeners) listener();
}

export const getServerVersion = () => serverVersion;
export const activeServerStatus = (path: string) => activeServers?.forFile(path)?.status;
export function subscribeServers(listener: () => void) {
  serverListeners.add(listener);
  return () => { serverListeners.delete(listener); };
}
