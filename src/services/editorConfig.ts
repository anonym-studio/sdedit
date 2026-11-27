// .editorconfig の解析とワークスペース内ファイルへのルール適用（ED-03）
import { invoke } from './tauriBridge';

export type EditorConfigProps = {
  indentStyle?: 'space' | 'tab';
  indentSize?: number;
  tabWidth?: number;
  endOfLine?: 'lf' | 'crlf' | 'cr';
  trimTrailingWhitespace?: boolean;
  insertFinalNewline?: boolean;
};

type ParsedSection = {
  pattern: string;
  props: EditorConfigProps;
};

export type ParsedEditorConfig = {
  root: boolean;
  sections: ParsedSection[];
};

function parseBool(value: string): boolean | undefined {
  const normalized = value.toLowerCase();
  if (normalized === 'true') return true;
  if (normalized === 'false') return false;
  return undefined;
}

function parsePositiveInt(value: string): number | undefined {
  const parsed = Number.parseInt(value, 10);
  if (!Number.isInteger(parsed) || parsed < 1 || parsed > 16) return undefined;
  return parsed;
}

export function parseEditorConfig(source: string): ParsedEditorConfig {
  let root = false;
  const sections: ParsedSection[] = [];
  let current: ParsedSection | undefined;

  for (const rawLine of source.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith(';')) continue;
    if (line.startsWith('[') && line.endsWith(']') && line.length > 2) {
      current = { pattern: line.slice(1, -1).trim(), props: {} };
      sections.push(current);
      continue;
    }
    const separator = line.indexOf('=');
    if (separator <= 0) continue;
    const key = line.slice(0, separator).trim().toLowerCase();
    const value = line.slice(separator + 1).trim();
    if (!current) {
      if (key === 'root' && value.toLowerCase() === 'true') root = true;
      continue;
    }
    switch (key) {
      case 'indent_style':
        if (value.toLowerCase() === 'space' || value.toLowerCase() === 'tab') {
          current.props.indentStyle = value.toLowerCase() as 'space' | 'tab';
        }
        break;
      case 'indent_size':
        if (value.toLowerCase() === 'tab') {
          current.props.indentSize = current.props.tabWidth;
        } else {
          const size = parsePositiveInt(value);
          if (size !== undefined) current.props.indentSize = size;
        }
        break;
      case 'tab_width': {
        const width = parsePositiveInt(value);
        if (width !== undefined) current.props.tabWidth = width;
        break;
      }
      case 'end_of_line': {
        const eol = value.toLowerCase();
        if (eol === 'lf' || eol === 'crlf' || eol === 'cr') {
          current.props.endOfLine = eol;
        }
        break;
      }
      case 'trim_trailing_whitespace': {
        const trim = parseBool(value);
        if (trim !== undefined) current.props.trimTrailingWhitespace = trim;
        break;
      }
      case 'insert_final_newline': {
        const insert = parseBool(value);
        if (insert !== undefined) current.props.insertFinalNewline = insert;
        break;
      }
      default:
        break;
    }
  }

  return { root, sections };
}

function globToRegExp(pattern: string): RegExp {
  const hasSlash = pattern.includes('/');
  const normalized = pattern.startsWith('/') ? pattern.slice(1) : pattern;
  let regex = '^';
  if (!hasSlash) regex += '(?:.+/)?';

  let index = 0;
  while (index < normalized.length) {
    const char = normalized[index];
    if (char === '\\' && index + 1 < normalized.length) {
      regex += '\\' + normalized[index + 1];
      index += 2;
    } else if (char === '*') {
      if (normalized[index + 1] === '*') {
        regex += '.*';
        index += 2;
      } else {
        regex += '[^/]*';
        index += 1;
      }
    } else if (char === '?') {
      regex += '[^/]';
      index += 1;
    } else if (char === '{') {
      const close = normalized.indexOf('}', index + 1);
      if (close > index) {
        const body = normalized.slice(index + 1, close);
        const parts = body.split(',').map(part => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
        regex += `(?:${parts.join('|')})`;
        index = close + 1;
      } else {
        regex += '\\{';
        index += 1;
      }
    } else if (char === '[') {
      const close = normalized.indexOf(']', index + 1);
      if (close > index) {
        let body = normalized.slice(index + 1, close);
        if (body.startsWith('!')) body = '^' + body.slice(1);
        regex += `[${body}]`;
        index = close + 1;
      } else {
        regex += '\\[';
        index += 1;
      }
    } else {
      regex += char.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      index += 1;
    }
  }

  regex += '$';
  return new RegExp(regex);
}

export function matchEditorConfigPattern(pattern: string, relativePath: string): boolean {
  const normalizedPath = relativePath.replaceAll('\\', '/').replace(/^\/+/, '');
  try {
    return globToRegExp(pattern).test(normalizedPath);
  } catch {
    return false;
  }
}

export function applyEditorConfig(parsed: ParsedEditorConfig, relativePath: string, target: EditorConfigProps = {}): EditorConfigProps {
  const result: EditorConfigProps = { ...target };
  for (const section of parsed.sections) {
    if (matchEditorConfigPattern(section.pattern, relativePath)) {
      Object.assign(result, section.props);
    }
  }
  return result;
}

const configCache = new Map<string, ParsedEditorConfig | null>();

export function clearEditorConfigCache() {
  configCache.clear();
}

function normalizePath(path: string): string {
  return path.replaceAll('\\', '/').replace(/\/+$/, '');
}

function joinPath(dir: string, name: string): string {
  const separator = dir.includes('\\') && !dir.includes('/') ? '\\' : '/';
  return dir.endsWith(separator) ? `${dir}${name}` : `${dir}${separator}${name}`;
}

function parentDir(path: string): string | undefined {
  const trimmed = path.replace(/[/\\]+$/, '');
  const index = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  if (index <= 0) return undefined;
  return trimmed.slice(0, index);
}

// ワークスペースルートを超えない範囲で親ディレクトリの .editorconfig を順に読み込みマージする
export async function resolveEditorConfig(
  filePath: string,
  workspaceRoot: string,
  reader?: (path: string) => Promise<string | null>,
): Promise<EditorConfigProps> {
  const normRoot = normalizePath(workspaceRoot);
  const normFile = normalizePath(filePath);
  if (normFile !== normRoot && !normFile.startsWith(normRoot + '/')) return {};

  const readConfig = reader ?? (async (configPath: string) => {
    if (configCache.has(configPath)) return null;
    try {
      const { content } = await invoke<{ content: string; revision: string }>('fs_read_file', { path: configPath });
      return content;
    } catch {
      return null;
    }
  });

  const dirs: string[] = [];
  let dir = parentDir(filePath);
  while (dir) {
    const normDir = normalizePath(dir);
    if (normDir !== normRoot && !normDir.startsWith(normRoot + '/')) break;
    dirs.push(dir);
    if (normDir === normRoot) break;
    dir = parentDir(dir);
  }

  const chain: Array<{ dir: string; parsed: ParsedEditorConfig }> = [];
  for (const currentDir of dirs) {
    const configPath = joinPath(currentDir, '.editorconfig');
    let parsed: ParsedEditorConfig | null | undefined = reader ? undefined : configCache.get(configPath);
    if (parsed === undefined) {
      const source = await readConfig(configPath);
      parsed = source === null ? null : parseEditorConfig(source);
      if (!reader) configCache.set(configPath, parsed);
    }
    if (parsed) {
      chain.push({ dir: currentDir, parsed });
      if (parsed.root) break;
    }
  }

  // ルートに近い .editorconfig からファイルに近い順に上書き適用する
  let merged: EditorConfigProps = {};
  for (const { dir: configDir, parsed } of chain.reverse()) {
    const normDir = normalizePath(configDir);
    const relative = normFile.slice(normDir.length + 1);
    merged = applyEditorConfig(parsed, relative, merged);
  }
  return merged;
}
