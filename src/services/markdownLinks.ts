import { workspacePathContains } from './workspaceState';

export type MarkdownTarget = { path: string; anchor?: string };

function decode(value: string) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

/**
 * プレビューの相対パス（MD2、MD3）を解決する。基準は Markdown のファイルの場所で、`/` で始まる場合はワークスペースの最上位。
 * 相対パスでなければ undefined、ワークスペースの外は `outside`。Rust 側でも範囲を検証する
 */
export function resolveMarkdownTarget(href: string, filePath: string, root: string | undefined): MarkdownTarget | 'outside' | undefined {
  if (!href || href.startsWith('#') || href.startsWith('//') || /^[a-z][a-z0-9+.-]*:/i.test(href)) return undefined;
  if (!root) return 'outside';
  const [location, ...fragment] = href.split('#');
  const relative = decode(location.split('?')[0]);
  const separator = filePath.includes('\\') && !filePath.includes('/') ? '\\' : '/';
  const base = relative.startsWith('/') ? root : filePath.slice(0, filePath.lastIndexOf(separator));
  const segments = base.split(separator);
  for (const segment of relative.split('/')) {
    if (segment === '..') {
      if (segments.length <= 1) return 'outside';
      segments.pop();
    } else if (segment && segment !== '.') segments.push(segment);
  }
  const path = segments.join(separator) || separator;
  if (!workspacePathContains(root, path)) return 'outside';
  return { path, anchor: fragment.length ? decode(fragment.join('#')) : undefined };
}
