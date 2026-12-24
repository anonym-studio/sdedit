export type ProjectFile = { path: string; content: string };
export type LanguageProject = { files: ProjectFile[]; truncated: boolean };
export type SymbolLocation = { name: string; line: number; column: number };
export type TypeDiagnostic = { from: number; to: number; severity: 'error' | 'warning' | 'info'; message: string };
export type LanguageResult = { diagnostics: TypeDiagnostic[]; symbols: SymbolLocation[]; limited: boolean };
/** `external` は開いているフォルダーの外の場所で、`relativePath` は絶対パスになる */
export type SourceLocation = { relativePath: string; line: number; column: number; external?: boolean };
export type LanguageEdit = { from: number; to: number; insert: string };
export type WorkspaceEditFile = { relativePath: string; expected: string; edits: LanguageEdit[] };
export type RenamePlan = { files: WorkspaceEditFile[]; error?: string };
export type ProjectProblem = SourceLocation & { severity: 'error' | 'warning'; message: string } & { language?: string };
export type ProjectProblems = { problems: ProjectProblem[]; limited: boolean };
export type CompletionEntry = {
  name: string;
  kind: string;
  detail?: string;
  from?: number;
  to?: number;
  insert?: string;
  source?: string;
  hasAction?: boolean;
  /** 追加の編集があるかどうかを、問い合わせるまで分からない（言語サーバー） */
  mayHaveAction?: boolean;
};
export type SignatureHelpInfo = {
  prefix: string;
  suffix: string;
  separator: string;
  parameters: { label: string; documentation: string }[];
  activeParameter: number;
  documentation: string;
};
export type QuickFixAction = {
  description: string;
  edits: LanguageEdit[];
};
export type LanguageActions = {
  problems: { input: undefined; output: ProjectProblems };
  analyze: { input: undefined; output: LanguageResult };
  hover: { input: number; output: { from: number; to: number; text: string; documentation: string } | null };
  completion: { input: number; output: CompletionEntry[] };
  completionDetails: { input: { position: number; name: string; source?: string }; output: { edits: LanguageEdit[] } | null };
  signature: { input: number; output: SignatureHelpInfo | null };
  codeFixes: { input: { from: number; to: number }; output: QuickFixAction[] };
  definition: { input: number; output: SourceLocation[] };
  references: { input: number; output: SourceLocation[] };
  format: { input: undefined; output: LanguageEdit[] };
  rename: { input: { position: number; name: string }; output: RenamePlan };
};
export type LanguageAction = keyof LanguageActions;
export type LanguageRequest = {
  id: number;
  project?: LanguageProject;
  overlays: ProjectFile[];
  path: string;
} & { [Key in LanguageAction]: { action: Key; input: LanguageActions[Key]['input'] } }[LanguageAction];
export type LanguageResponse = { id: number; result?: LanguageActions[LanguageAction]['output']; error?: string };

export function isTypeScriptOrJavaScript(path: string) {
  return /\.(?:[cm]?[jt]s|[jt]sx)$/i.test(path);
}
