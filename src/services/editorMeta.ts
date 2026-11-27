export type IndentSetting = {
  kind: 'spaces' | 'tabs';
  size: number;
};

export function languageDisplayName(fileName: string): string {
  const lower = fileName.toLowerCase();
  const base = lower.split(/[/\\]/).at(-1) ?? lower;
  const extension = base.includes('.') ? base.split('.').at(-1) : '';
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
    default:
      return 'Plain Text';
  }
}

export function defaultIndentForFile(fileName: string): IndentSetting {
  const lang = languageDisplayName(fileName);
  if (lang === 'Go') return { kind: 'tabs', size: 4 };
  if (lang === 'Python' || lang === 'Rust') return { kind: 'spaces', size: 4 };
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
