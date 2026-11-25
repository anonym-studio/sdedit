export type ProjectFile = { path: string; content: string };
export type LanguageProject = { files: ProjectFile[]; truncated: boolean };
export type SymbolLocation = { name: string; line: number; column: number };
export type TypeDiagnostic = { from: number; to: number; severity: 'error' | 'warning'; message: string };
export type LanguageResult = { diagnostics: TypeDiagnostic[]; symbols: SymbolLocation[]; limited: boolean };
export type SourceLocation = { relativePath: string; line: number; column: number };
export type LanguageActions = {
  analyze: { input: undefined; output: LanguageResult };
  hover: { input: number; output: { from: number; to: number; text: string; documentation: string } | null };
  completion: { input: number; output: { name: string; kind: string; from?: number; to?: number; insert?: string }[] };
  definition: { input: number; output: SourceLocation[] };
  references: { input: number; output: SourceLocation[] };
  format: { input: undefined; output: { from: number; to: number; insert: string }[] };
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
