import { isTypeScriptOrJavaScript } from './languageProtocol';

const ignoredDirectories = new Set([
  '.git',
  'node_modules',
  'dist',
  'build',
  'target',
  'out',
  '.next',
  '.nuxt',
  '.vite',
  '.turbo',
  'coverage',
]);

function normalizePath(path: string) {
  return path.replaceAll('\\', '/').replace(/\/+$/, '');
}

function isLanguageConfigFile(name: string) {
  const lower = name.toLowerCase();
  return lower === 'package.json' ||
    lower === 'tsconfig.json' ||
    lower === 'jsconfig.json' ||
    /^tsconfig\.[^/]+\.json$/.test(lower) ||
    /^jsconfig\.[^/]+\.json$/.test(lower);
}

/** ビルドの生成物や依存フォルダーの中のパス */
export function isGeneratedPath(root: string, path: string) {
  const prefix = normalizePath(root) + '/';
  const normalized = normalizePath(path);
  return normalized.startsWith(prefix) && normalized.slice(prefix.length).split('/').some(segment => ignoredDirectories.has(segment));
}

// TypeScript / JavaScript の型解析に影響する変更だけを抽出し、ビルド生成物や無関係なログによる無効化を防ぐ
export function affectsLanguageProject(root: string, paths: Iterable<string>): boolean {
  const normalizedRoot = normalizePath(root);
  const prefix = normalizedRoot + '/';
  for (const rawPath of paths) {
    const normalized = normalizePath(rawPath);
    if (normalized === normalizedRoot) return true;
    if (!normalized.startsWith(prefix)) continue;
    const relative = normalized.slice(prefix.length);
    const segments = relative.split('/').filter(Boolean);
    if (!segments.length) return true;
    if (segments.some(segment => ignoredDirectories.has(segment))) continue;
    const fileName = segments.at(-1)!;
    if (isTypeScriptOrJavaScript(relative) || isLanguageConfigFile(fileName)) return true;
  }
  return false;
}
