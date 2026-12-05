import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';

registerHooks({
  resolve(specifier, context, next) {
    if (specifier.startsWith('.') && context.parentURL) {
      const candidate = new URL(specifier + '.ts', context.parentURL);
      if (existsSync(fileURLToPath(candidate))) return next(pathToFileURL(fileURLToPath(candidate)).href, context);
    }
    return next(specifier, context);
  },
});

const { markdownRehypePlugins } = await import('../src/services/markdownHtml.ts');
const { resolveMarkdownTarget } = await import('../src/services/markdownLinks.ts');

// サーバー描画が画像に自動で付ける先読みの指定は、画面の描画にはないため除く
const render = content => renderToStaticMarkup(createElement(Markdown, { remarkPlugins: [remarkGfm], rehypePlugins: markdownRehypePlugins }, content))
  .replace(/<link rel="preload" as="image"[^>]*>/g, '');

test('Markdown preview keeps the HTML used by the README (MD1)', () => {
  const html = render('<h1 align="center">Title</h1>\n\n<p align="center"><a href="https://example.com"><img src="assets/a.png" alt="A" width="120"></a><br><strong>bold</strong></p>\n\n<details><summary>more</summary>\n\n<kbd>K</kbd> <sub>s</sub> <sup>p</sup>\n\n</details>\n<!-- hidden comment -->');
  assert.match(html, /<h1 align="center" id="md-title">Title<\/h1>/);
  assert.match(html, /<a href="https:\/\/example.com"><img src="assets\/a.png" alt="A" width="120"\/><\/a><br\/>/);
  assert.match(html, /<details>\s*<summary>more<\/summary>/);
  assert.match(html, /<kbd>K<\/kbd> <sub>s<\/sub> <sup>p<\/sup>/);
  assert.doesNotMatch(html, /hidden comment|&lt;/);
});

test('Markdown preview removes active and layout-breaking HTML (MD1)', () => {
  const html = render([
    '<script>alert(1)</script>',
    '<style>body{display:none}</style>',
    '<iframe src="https://example.com">fallback</iframe>',
    '<object data="x"></object><embed src="x">',
    '<form action="https://example.com"><button formaction="x">send</button><input type="text" name="q"></form>',
    '<meta http-equiv="refresh" content="0"><base href="https://example.com"><link rel="stylesheet" href="x">',
    '<svg onload="alert(1)"><circle/></svg>',
    '<p style="position:fixed" class="settings-button" onclick="alert(1)" name="root">text <img src="x" onerror="alert(1)"></p>',
    '<a href="javascript:alert(1)">js</a> <a href="data:text/html,x">data</a> <img src="data:image/png;base64,AAAA" alt="d">',
    '<div id="root">collision</div>',
    '- [x] done',
  ].join('\n\n'));
  assert.doesNotMatch(html, /<(script|style|iframe|object|embed|form|button|meta|base|link|svg|circle)\b/);
  assert.doesNotMatch(html, /alert\(1\)|display:none|onerror|onclick|onload|style=|class="settings-button"|name=|javascript:|data:/);
  assert.match(html, /<div id="md-root">collision<\/div>/);
  // 残る入力欄はタスク一覧の、操作できないチェックだけ
  assert.equal(html.match(/<input\b/g)?.length, 1);
  assert.match(html, /<input(?=[^>]*type="checkbox")(?=[^>]*disabled="")(?=[^>]*checked="")[^>]*>/);
});

test('Markdown preview prefixes heading and footnote targets consistently (MD1)', () => {
  const html = render('## 日本語の見出し\n\n[go](#日本語の見出し) note[^1]\n\n[^1]: text');
  assert.match(html, /<h2 id="md-日本語の見出し">/);
  assert.match(html, /href="#user-content-fn-1"/);
  assert.match(html, /id="md-user-content-fn-1"/);
});

test('relative paths are resolved from the Markdown file and kept inside the workspace (MD2, MD3)', () => {
  const resolve = (href, file = '/work/app/docs/README_JA.md') => resolveMarkdownTarget(href, file, '/work/app');
  assert.deepEqual(resolve('../assets/a%20b.png'), { path: '/work/app/assets/a b.png', anchor: undefined });
  assert.deepEqual(resolve('./status.md#%E8%A6%8B'), { path: '/work/app/docs/status.md', anchor: '見' });
  assert.deepEqual(resolve('/LICENSE?raw=1'), { path: '/work/app/LICENSE', anchor: undefined });
  assert.deepEqual(resolve('spec/'), { path: '/work/app/docs/spec', anchor: undefined });
  assert.equal(resolve('../../other/x.md'), 'outside');
  assert.equal(resolveMarkdownTarget('a.png', '/tmp/x.md', undefined), 'outside');
  for (const href of ['https://example.com', 'mailto:a@example.com', '//example.com/x', '#top', '']) {
    assert.equal(resolve(href), undefined, href);
  }
  assert.deepEqual(resolveMarkdownTarget('../a.md', 'C:\\work\\docs\\x.md', 'C:\\work'), { path: 'C:\\work\\a.md', anchor: undefined });
});

test('both READMEs render without showing tags as text (MD1)', () => {
  for (const file of ['README.md', 'docs/README_JA.md']) {
    const html = render(readFileSync(new URL('../' + file, import.meta.url), 'utf8'));
    assert.doesNotMatch(html.replace(/<code[^>]*>.*?<\/code>/gs, ''), /&lt;\/?(h1|p|img|a|strong|br)\b/, file);
    assert.match(html, /<img src="(\.\.\/)?assets\//, file);
  }
});
