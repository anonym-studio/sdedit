import ts from 'typescript';
import {
  isTypeScriptOrJavaScript,
  type LanguageProject, type LanguageRequest, type LanguageResponse, type LanguageEdit,
  type SymbolLocation, type TypeDiagnostic, type ProjectProblems, type WorkspaceEditFile, type RenamePlan,
} from '../services/languageProtocol';

const workspace = '/workspace';
const libraries = '/typescript';
const bundled = import.meta.glob('/node_modules/typescript/lib/lib.*.d.ts', {
  query: '?raw', import: 'default', eager: true,
}) as Record<string, string>;

const libraryFiles = new Map(Object.entries(bundled).map(([path, content]) => [
  libraries + '/' + path.slice(path.lastIndexOf('/') + 1), content,
]));
let project = new Map<string, string>();
let overlays = new Map<string, string>();
let truncated = false;

function filePath(path: string) { return workspace + '/' + path; }
function readFile(path: string) { return overlays.get(path) ?? project.get(path) ?? libraryFiles.get(path); }

function filesUnder(directory: string) {
  const prefix = directory.replace(/\/$/, '') + '/';
  return [...new Set([...project.keys(), ...overlays.keys()])].filter(path => path.startsWith(prefix));
}

function parent(path: string) { return path.slice(0, path.lastIndexOf('/')); }

function nearestConfig(path: string) {
  for (let directory = parent(path); directory.startsWith(workspace); directory = parent(directory)) {
    for (const name of ['tsconfig.json', 'jsconfig.json']) {
      if (readFile(directory + '/' + name) !== undefined) return directory + '/' + name;
    }
  }
}

const defaults: ts.CompilerOptions = {
  target: ts.ScriptTarget.ES2022,
  module: ts.ModuleKind.ESNext,
  moduleResolution: ts.ModuleResolutionKind.Bundler,
  allowJs: true,
  checkJs: true,
  jsx: ts.JsxEmit.Preserve,
  noEmit: true,
};

// The bundled compiler uses this matcher for tsconfig include and exclude rules.
type MatchFiles = (path: string, extensions: readonly string[] | undefined,
  excludes: readonly string[] | undefined, includes: readonly string[] | undefined,
  caseSensitive: boolean, currentDirectory: string, depth: number | undefined,
  entries: (path: string) => { files: string[]; directories: string[] },
  realpath: (path: string) => string) => string[];
const matchFiles = (ts as typeof ts & { matchFiles: MatchFiles }).matchFiles;

type DirectoryEntries = { files: string[]; directories: string[] };
let projectDirectories = new Map<string, DirectoryEntries>();

function indexDirectories(paths: Iterable<string>) {
  const directories = new Map<string, { files: string[]; directories: Set<string> }>();
  function get(directory: string) {
    let entry = directories.get(directory);
    if (!entry) {
      entry = { files: [], directories: new Set() };
      directories.set(directory, entry);
    }
    return entry;
  }
  for (const path of paths) {
    let directory = parent(path);
    get(directory).files.push(path.slice(directory.length + 1));
    while (directory.startsWith(workspace + '/')) {
      const ancestor = parent(directory);
      get(ancestor).directories.add(directory.slice(ancestor.length + 1));
      directory = ancestor;
    }
  }
  return new Map([...directories].map(([path, entry]) => [
    path, { files: entry.files, directories: [...entry.directories] },
  ]));
}

function entries(directory: string): DirectoryEntries {
  return projectDirectories.get(directory.replace(/\/$/, '')) ?? { files: [], directories: [] };
}

const sessions = new Map<string, ts.LanguageService>();
let generation = 0;
const versions = new Map<string, number>();

function setProject(value: LanguageProject) {
  project = new Map(value.files.map(file => [filePath(file.path), file.content.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n')]));
  truncated = value.truncated;
  for (const service of sessions.values()) service.dispose();
  sessions.clear();
  versions.clear();
  overlays.clear();
  projectDirectories = indexDirectories(project.keys());
}

function languageService(path: string) {
  const configPath = nearestConfig(path);
  const key = configPath ?? workspace;
  const existing = sessions.get(key);
  if (existing) return existing;
  const directory = configPath ? parent(configPath) : workspace;
  const sys = {
    useCaseSensitiveFileNames: true,
    fileExists: (file: string) => readFile(file) !== undefined,
    readFile,
    readDirectory: (root: string, extensions?: readonly string[], excludes?: readonly string[],
      includes?: readonly string[], depth?: number) =>
      matchFiles(root, extensions, excludes, includes, true, directory, depth, entries, path => path),
  };

  const config = configPath && ts.readConfigFile(configPath, readFile);
  const parsed = config && !config.error
    ? ts.parseJsonConfigFileContent(config.config, sys, directory, undefined, configPath)
    : undefined;
  const options = { ...defaults, ...parsed?.options, noEmit: true, plugins: undefined };
  const roots = (parsed?.fileNames ?? filesUnder(directory))
    .filter(file => isTypeScriptOrJavaScript(file) && !file.split('/').includes('node_modules'));
  const service = ts.createLanguageService({
    ...sys,
    useCaseSensitiveFileNames: () => true,
    directoryExists: path => path === libraries || projectDirectories.has(path.replace(/\/$/, '')),
    getDirectories: path => entries(path).directories,
    getCompilationSettings: () => options,
    getScriptFileNames: () => [...new Set([...roots, ...overlays.keys()].filter(file => isTypeScriptOrJavaScript(file)))],
    getScriptVersion: file => String(versions.get(file) ?? 0),
    getProjectVersion: () => String(generation),
    getScriptSnapshot: file => {
      const content = readFile(file);
      return content === undefined ? undefined : ts.ScriptSnapshot.fromString(content);
    },
    getCurrentDirectory: () => directory,
    getDefaultLibFileName: opts => libraries + '/' + ts.getDefaultLibFileName(opts),
  });
  sessions.set(key, service);
  return service;
}

function symbolsIn(tree: ts.NavigationTree, source: ts.SourceFile) {
  const symbols: SymbolLocation[] = [];
  function visit(item: ts.NavigationTree, name: string) {
    for (const child of item.childItems ?? []) {
      const start = child.nameSpan?.start ?? child.spans[0]?.start;
      if (start === undefined) continue;
      const location = source.getLineAndCharacterOfPosition(start);
      const title = name ? name + '.' + child.text : child.text;
      symbols.push({ name: title, line: location.line + 1, column: location.character + 1 });
      visit(child, title);
    }
  }
  visit(tree, '');
  return symbols.sort((a, b) => a.line - b.line || a.column - b.column);
}

function projectProblems(): ProjectProblems {
  const problems: ProjectProblems['problems'] = [];
  const prefix = workspace + '/';
  const paths = [...new Set([...project.keys(), ...overlays.keys()])]
    .filter(path => isTypeScriptOrJavaScript(path) && !path.split('/').includes('node_modules'))
    .sort();
  for (const path of paths) {
    const service = languageService(path);
    const source = service.getProgram()?.getSourceFile(path);
    if (!source) continue;
    const diagnostics = [...service.getSyntacticDiagnostics(path), ...service.getSemanticDiagnostics(path)];
    for (const diagnostic of diagnostics) {
      if (diagnostic.start === undefined || (diagnostic.category !== ts.DiagnosticCategory.Error
        && diagnostic.category !== ts.DiagnosticCategory.Warning)) continue;
      if (problems.length === 500) return { problems, limited: true };
      const { line, character } = source.getLineAndCharacterOfPosition(diagnostic.start);
      problems.push({
        relativePath: path.slice(prefix.length),
        line: line + 1,
        column: character + 1,
        message: ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n') + ` (TS${diagnostic.code})`,
        severity: diagnostic.category === ts.DiagnosticCategory.Error ? 'error' : 'warning',
      });
    }
  }
  return { problems, limited: truncated };
}

function runAction(service: ts.LanguageService, path: string, request: Exclude<LanguageRequest, { action: 'problems' }>) {
  const program = service.getProgram();
  switch (request.action) {
    case 'hover': {
      const info = service.getQuickInfoAtPosition(path, request.input);
      return info ? {
        from: info.textSpan.start,
        to: info.textSpan.start + info.textSpan.length,
        text: ts.displayPartsToString(info.displayParts),
        documentation: ts.displayPartsToString(info.documentation),
      } : null;
    }
    case 'completion': {
      const completions = service.getCompletionsAtPosition(path, request.input, {
        includeCompletionsForModuleExports: true,
        includeCompletionsWithInsertText: true,
      });
      return completions?.entries.slice(0, 300).map(entry => {
        const span = entry.replacementSpan ?? completions.optionalReplacementSpan;
        return {
          name: entry.name,
          kind: entry.kind,
          insert: entry.insertText,
          from: span?.start,
          to: span && span.start + span.length,
          source: entry.source,
          hasAction: Boolean(entry.hasAction),
        };
      }) ?? [];
    }
    case 'completionDetails': {
      const { position, name, source } = request.input;
      const details = service.getCompletionEntryDetails(
        path,
        position,
        name,
        {},
        source,
        { includeCompletionsForModuleExports: true, includeCompletionsWithInsertText: true },
        undefined,
      );
      if (!details?.codeActions?.length) return null;
      const edits: LanguageEdit[] = [];
      for (const change of details.codeActions[0].changes) {
        if (change.fileName !== path) continue;
        for (const textChange of change.textChanges) {
          edits.push({
            from: textChange.span.start,
            to: textChange.span.start + textChange.span.length,
            insert: textChange.newText,
          });
        }
      }
      edits.sort((a, b) => a.from - b.from);
      return edits.length ? { edits } : null;
    }
    case 'signature': {
      const help = service.getSignatureHelpItems(path, request.input, {});
      if (!help || !help.items.length) return null;
      const item = help.items[help.selectedItemIndex] ?? help.items[0];
      return {
        prefix: ts.displayPartsToString(item.prefixDisplayParts),
        suffix: ts.displayPartsToString(item.suffixDisplayParts),
        separator: ts.displayPartsToString(item.separatorDisplayParts),
        parameters: item.parameters.map(param => ({
          label: ts.displayPartsToString(param.displayParts),
          documentation: ts.displayPartsToString(param.documentation),
        })),
        activeParameter: help.argumentIndex,
        documentation: ts.displayPartsToString(item.documentation),
      };
    }
    case 'codeFixes': {
      const { from, to } = request.input;
      const diagnostics = [...service.getSyntacticDiagnostics(path), ...service.getSemanticDiagnostics(path)];
      const codes = [...new Set(
        diagnostics
          .filter(d => d.start !== undefined && d.start <= to && (d.start + (d.length ?? 0)) >= from)
          .map(d => d.code),
      )];
      if (!codes.length) return [];
      const fixes = service.getCodeFixesAtPosition(path, from, to, codes, {}, {
        includeCompletionsForModuleExports: true,
      });
      const actions: { description: string; edits: LanguageEdit[] }[] = [];
      for (const fix of fixes.slice(0, 10)) {
        // 単一ファイル（現在のエディタ）への安全な編集のみ対象とし、Undo 可能な形で返す
        if (fix.changes.some(change => change.fileName !== path)) continue;
        const edits: LanguageEdit[] = [];
        for (const change of fix.changes) {
          for (const textChange of change.textChanges) {
            edits.push({
              from: textChange.span.start,
              to: textChange.span.start + textChange.span.length,
              insert: textChange.newText,
            });
          }
        }
        if (edits.length) {
          edits.sort((a, b) => a.from - b.from);
          actions.push({ description: fix.description, edits });
        }
      }
      return actions;
    }
    case 'definition':
    case 'references': {
      const definitions = request.action === 'definition'
        ? service.getDefinitionAtPosition(path, request.input)
        : service.getReferencesAtPosition(path, request.input);
      const prefix = workspace + '/';
      return definitions?.flatMap(target => {
        const source = program?.getSourceFile(target.fileName);
        if (!source || !target.fileName.startsWith(prefix)) return [];
        const { line, character } = source.getLineAndCharacterOfPosition(target.textSpan.start);
        return [{ relativePath: target.fileName.slice(prefix.length), line: line + 1, column: character + 1 }];
      }) ?? [];
    }
    case 'rename': {
      const { position, name } = request.input;
      const token = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, name).scan();
      const reserved = (token >= ts.SyntaxKind.FirstReservedWord && token <= ts.SyntaxKind.LastReservedWord)
        || (token >= ts.SyntaxKind.FirstFutureReservedWord && token <= ts.SyntaxKind.LastFutureReservedWord)
        || token === ts.SyntaxKind.AwaitKeyword || token === ts.SyntaxKind.LetKeyword;
      if (!/^[$_\p{ID_Start}][$\p{ID_Continue}\u200c\u200d]*$/u.test(name)
        || reserved) {
        return { files: [], error: 'Enter a valid JavaScript identifier.' } satisfies RenamePlan;
      }
      const info = service.getRenameInfo(path, position, { allowRenameOfImportPath: false });
      if (!info.canRename) return { files: [], error: info.localizedErrorMessage } satisfies RenamePlan;
      if (truncated) return { files: [], error: 'Rename requires a complete workspace snapshot.' } satisfies RenamePlan;
      const targets = service.findRenameLocations(path, position, false, false, { providePrefixAndSuffixTextForRename: true });
      const files = new Map<string, WorkspaceEditFile>();
      for (const target of targets ?? []) {
        const prefix = workspace + '/';
        const expected = readFile(target.fileName);
        if (!target.fileName.startsWith(prefix) || expected === undefined
          || target.fileName.slice(prefix.length).split('/').includes('node_modules')) {
          return { files: [], error: 'This rename includes a file outside the editable workspace.' } satisfies RenamePlan;
        }
        const relativePath = target.fileName.slice(prefix.length);
        let file = files.get(relativePath);
        if (!file) {
          file = { relativePath, expected, edits: [] };
          files.set(relativePath, file);
        }
        file.edits.push({
          from: target.textSpan.start,
          to: target.textSpan.start + target.textSpan.length,
          insert: (target.prefixText ?? '') + name + (target.suffixText ?? ''),
        });
      }
      for (const file of files.values()) file.edits.sort((a, b) => a.from - b.from);
      return { files: [...files.values()] } satisfies RenamePlan;
    }
    case 'format':
      return service.getFormattingEditsForDocument(path, {
        indentSize: 2, tabSize: 2, convertTabsToSpaces: true,
        newLineCharacter: '\n', indentStyle: ts.IndentStyle.Smart,
        insertSpaceAfterCommaDelimiter: true, insertSpaceBeforeAndAfterBinaryOperators: true,
        insertSpaceAfterKeywordsInControlFlowStatements: true,
        insertSpaceAfterOpeningAndBeforeClosingNonemptyBraces: true,
      }).map(edit => ({
        from: edit.span.start, to: edit.span.start + edit.span.length, insert: edit.newText,
      })).sort((a, b) => a.from - b.from);
    case 'analyze': {
      const diagnostics: TypeDiagnostic[] = service.getSemanticDiagnostics(path).flatMap(diagnostic => {
        if (diagnostic.start === undefined || diagnostic.length === undefined) return [];
        return [{
          from: diagnostic.start,
          to: diagnostic.start + diagnostic.length,
          severity: diagnostic.category === ts.DiagnosticCategory.Error ? 'error' : 'warning',
          message: ts.flattenDiagnosticMessageText(diagnostic.messageText, '\n') + ` (TS${diagnostic.code})`,
        }];
      });
      const source = service.getProgram()?.getSourceFile(path);
      return {
        diagnostics,
        symbols: source ? symbolsIn(service.getNavigationTree(path), source) : [],
        limited: truncated,
      };
    }
  }
}

self.addEventListener('message', (event: MessageEvent<LanguageRequest>) => {
  const request = event.data;
  const response: LanguageResponse = { id: request.id };
  try {
    if (request.project) setProject(request.project);
    const next = new Map(request.overlays.map(file => [filePath(file.path), file.content]));
    for (const file of new Set([...overlays.keys(), ...next.keys()])) {
      if (overlays.get(file) !== next.get(file)) versions.set(file, ++generation);
    }
    const pathsChanged = [...new Set([...overlays.keys(), ...next.keys()])].some(file =>
      !project.has(file) && overlays.has(file) !== next.has(file));
    overlays = next;
    if (pathsChanged) projectDirectories = indexDirectories(new Set([...project.keys(), ...overlays.keys()]));

    const path = filePath(request.path);
    response.result = request.action === 'problems' ? projectProblems() : runAction(languageService(path), path, request);
  } catch (error) {
    response.error = error instanceof Error ? error.message : String(error);
  }
  self.postMessage(response);
});
