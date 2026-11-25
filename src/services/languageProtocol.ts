export type ProjectFile = { path: string; content: string };
export type LanguageProject = { files: ProjectFile[]; truncated: boolean };
export type SymbolLocation = { name: string; line: number; column: number };
export type TypeDiagnostic = { from: number; to: number; severity: 'error' | 'warning'; message: string };
export type LanguageResult = { diagnostics: TypeDiagnostic[]; symbols: SymbolLocation[]; limited: boolean };
export type LanguageRequest = {
  id: number;
  project?: LanguageProject;
  overlays: ProjectFile[];
  path: string;
};
export type LanguageResponse = { id: number; result?: LanguageResult; error?: string };

export function isTypeScriptOrJavaScript(path: string) {
  return /\.(?:[cm]?[jt]s|[jt]sx)$/i.test(path);
}
