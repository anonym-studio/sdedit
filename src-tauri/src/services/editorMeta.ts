export type IndentSetting = {
  kind: 'spaces' | 'tabs';
  size: number;
};

export function isJsoncFile(fileName: string): boolean {
  const base = (fileName.toLowerCase().split(/[/\\]/).at(-1) ?? '').trim();
  return base.endsWith('.jsonc') ||
    base === 'tsconfig.json' ||
    base === 'jsconfig.json' ||
    /^tsconfig\.[^/]+\.json$/.test(base) ||
    /^jsconfig\.[^/]+\.json$/.test(base);
}

export function isImageFile(fileName: string): boolean {
  const ext = fileName.includes('.') ? fileName.split('.').at(-1)?.toLowerCase() ?? '' : '';
  return ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico', 'avif'].includes(ext);
}

export function detectShebangExtension(content?: string): string | undefined {
  if (!content || !content.startsWith('#!')) return undefined;
  const firstLine = content.slice(0, 120).split(/\r?\n/, 1)[0].toLowerCase();
  if (/\bpython3?\b/.test(firstLine)) return 'py';
  if (/\b(node|deno|bun)\b/.test(firstLine)) return 'js';
  if (/\b(bash|sh|zsh|dash|ksh)\b/.test(firstLine)) return 'sh';
  if (/\bruby\b/.test(firstLine)) return 'rb';
  if (/\blua\b/.test(firstLine)) return 'lua';
  if (/\bpwsh\b/.test(firstLine)) return 'ps1';
  return undefined;
}

export function languageDisplayName(fileName: string, content?: string): string {
  const lower = fileName.toLowerCase();
  const base = lower.split(/[/\\]/).at(-1) ?? lower;
  if (isJsoncFile(base)) return 'JSON with Comments';
  if (base === 'dockerfile' || base.startsWith('dockerfile.')) return 'Dockerfile';
  if (base === 'makefile' || base === 'gnumakefile') return 'Makefile';
  if (base === '.env' || base.startsWith('.env.') || base === '.editorconfig') return 'INI / Env';
  if (base === '.gitignore' || base === '.dockerignore' || base === '.npmignore') return 'Ignore';

  const extension = (base.includes('.') ? base.split('.').at(-1) : '') || detectShebangExtension(content) || '';
  switch (extension) {
    case 'ts':
    case 'mts':
    case 'cts':
      return 'TypeScript';
    case 'tsx':
      return 'TypeScript JSX';
    case 'js':
    case 'mjs':
    case 'cjs':
      return 'JavaScript';
    case 'jsx':
      return 'JavaScript JSX';
    case 'html':
    case 'htm':
      return 'HTML';
    case 'css':
      return 'CSS';
    case 'scss':
      return 'SCSS';
    case 'sass':
      return 'Sass';
    case 'vue':
      return 'Vue';
    case 'svelte':
      return 'Svelte';
    case 'php':
      return 'PHP';
    case 'cs':
      return 'C#';
    case 'swift':
      return 'Swift';
    case 'kt':
    case 'kts':
      return 'Kotlin';
    case 'json':
      return 'JSON';
    case 'yaml':
    case 'yml':
      return 'YAML';
    case 'toml':
      return 'TOML';
    case 'md':
    case 'markdown':
      return 'Markdown';
    case 'py':
    case 'pyw':
      return 'Python';
    case 'rs':
      return 'Rust';
    case 'go':
      return 'Go';
    case 'sh':
    case 'bash':
    case 'zsh':
    case 'bashrc':
    case 'zshrc':
      return 'Shell';
    case 'dockerfile':
      return 'Dockerfile';
    case 'mk':
      return 'Makefile';
    case 'c':
    case 'h':
      return 'C';
    case 'cc':
    case 'cpp':
    case 'cxx':
    case 'hpp':
    case 'hh':
      return 'C++';
    case 'java':
      return 'Java';
    case 'sql':
      return 'SQL';
    case 'xml':
    case 'svg':
    case 'plist':
      return 'XML';
    case 'diff':
    case 'patch':
      return 'Diff';
    case 'ini':
    case 'cfg':
    case 'conf':
    case 'properties':
      return 'INI / Env';
    case 'ps1':
    case 'psm1':
      return 'PowerShell';
    case 'rb':
      return 'Ruby';
    case 'lua':
      return 'Lua';
    default:
      return 'Plain Text';
  }
}

export function defaultIndentForFile(fileName: string): IndentSetting {
  const lang = languageDisplayName(fileName);
  if (lang === 'Go' || lang === 'Makefile') return { kind: 'tabs', size: 4 };
  if (lang === 'Python' || lang === 'Rust' || lang === 'Java' || lang === 'C' || lang === 'C++' || lang === 'C#' || lang === 'Kotlin' || lang === 'PHP' || lang === 'Swift') {
    return { kind: 'spaces', size: 4 };
  }
  return { kind: 'spaces', size: 2 };
}

// ファイルの先頭行からタブ／スペース幅を推定し、判定できない場合は言語別の既定値を返す
export function detectIndentation(content: string, fileName: string): IndentSetting {
  const lines = content.split('\n', 200);
  let tabLines = 0;
  let spaceLines = 0;
  const diffs = new Map<number, number>();
  let previousSpaces = 0;

  for (const line of lines) {
    if (!line.trim()) continue;
    if (line.startsWith('\t')) {
      tabLines += 1;
      previousSpaces = 0;
      continue;
    }
    const match = /^( +)/.exec(line);
    if (!match) {
      previousSpaces = 0;
      continue;
    }
    const spaces = match[1].length;
    spaceLines += 1;
    const diff = Math.abs(spaces - previousSpaces);
    if (diff === 2 || diff === 4 || diff === 8) {
      diffs.set(diff, (diffs.get(diff) ?? 0) + 1);
    } else if (spaces === 2 || spaces === 4) {
      diffs.set(spaces, (diffs.get(spaces) ?? 0) + 1);
    }
    previousSpaces = spaces;
  }

  if (tabLines > 0 && tabLines >= spaceLines) {
    return { kind: 'tabs', size: 4 };
  }
  if (spaceLines > 0) {
    const two = diffs.get(2) ?? 0;
    const four = diffs.get(4) ?? 0;
    if (two > four) return { kind: 'spaces', size: 2 };
    if (four > two) return { kind: 'spaces', size: 4 };
    if (two > 0) return { kind: 'spaces', size: 2 };
  }
  return defaultIndentForFile(fileName);
}

export function nextIndentSetting(current: IndentSetting): IndentSetting {
  if (current.kind === 'spaces' && current.size === 2) return { kind: 'spaces', size: 4 };
  if (current.kind === 'spaces' && current.size === 4) return { kind: 'tabs', size: 4 };
  return { kind: 'spaces', size: 2 };
}

export function parseGoToLineInput(input: string, maxLines: number): { line: number; column: number } | undefined {
  const trimmed = input.trim();
  if (!trimmed) return undefined;
  const match = /^(\d+)(?:[:,](\d+))?$/.exec(trimmed);
  if (!match) return undefined;
  const rawLine = Number(match[1]);
  const rawCol = match[2] ? Number(match[2]) : 1;
  if (!Number.isSafeInteger(rawLine) || rawLine < 1 || !Number.isSafeInteger(rawCol) || rawCol < 1) {
    return undefined;
  }
  const safeMax = Math.max(1, maxLines);
  return {
    line: Math.min(rawLine, safeMax),
    column: rawCol,
  };
}

// クイックオープンの `path:line` / `path:line:col` 入力を分解する（NV-02）
export function parseQuickOpenQuery(raw: string): { fileQuery: string; line?: number; column?: number } {
  const trimmed = raw.trim();
  const match = /^(.*?):(\d+)(?::(\d+))?$/.exec(trimmed);
  if (!match) return { fileQuery: trimmed };
  const line = Number(match[2]);
  const column = match[3] ? Number(match[3]) : 1;
  if (!Number.isSafeInteger(line) || line < 1 || !Number.isSafeInteger(column) || column < 1) {
    return { fileQuery: trimmed };
  }
  return { fileQuery: match[1].trim(), line, column };
}
