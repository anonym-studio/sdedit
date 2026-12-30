import assert from 'node:assert/strict';
import { createServer } from 'vite';
import { webkit } from 'playwright';
import { execFile } from 'node:child_process';
import { mkdir, stat } from 'node:fs/promises';
import { promisify } from 'node:util';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const run = promisify(execFile);
const project = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const output = join(project, 'screenshots/generated');
const scenarios = [
  { name: 'welcome', query: '?welcome', ready: '.empty', actions: [], required: ['.empty', 'text=sample-project'] },
  { name: 'workspace', actions: [], required: ['.cm-editor'] },
  { name: 'split', actions: ['split-right', 'terminal', 'split-below'], required: ['.cm-editor', '.xterm-screen'] },
  { name: 'problems-output', actions: ['terminal', 'split-below', 'output', 'problems'], required: ['text=Problems', 'text=Output', 'text=counter.ts:13'], requiredJa: ['text=問題', 'text=出力', 'text=counter.ts:13'] },
  { name: 'tab-groups', actions: ['workset-new', 'terminal', 'workset-prev'], required: ['text=Group 1', 'text=Group 2'], requiredJa: ['text=グループ 1', 'text=グループ 2'] },
  { name: 'git-changes', query: '?git', actions: ['diff'], required: ['.diff-file-list', '.diff-lines'] },
  { name: 'markdown-preview', actions: [], clicks: { en: ['.dv-tab:has-text("README.md")', 'button:visible:text-is("Split")'], ja: ['.dv-tab:has-text("README.md")', 'button:visible:text-is("分割")'] }, required: ['table', 'h1'] },
  { name: 'theme-rose-pine-dawn', theme: 'rose-pine-dawn', actions: ['split-right', 'terminal', 'split-below'], required: ['.cm-editor', '.xterm-screen'] },
  { name: 'theme-everforest', theme: 'everforest-dark', actions: ['split-right', 'terminal', 'split-below'], required: ['.cm-editor', '.xterm-screen'] },
  { name: 'usage', query: '?usage', usage: true, actions: ['usage'], required: ['.usage-window progress', '.usage-status', 'text=Reset. Updates'], requiredJa: ['.usage-window progress', '.usage-status', 'text=リセット済み'] },
  { name: 'settings', actions: ['settings'], required: ['text=Settings'], requiredJa: ['text=設定'] },
];
// Japanese screens use the same definitions and get a -ja suffix.
const languages = [{ id: 'en', locale: 'en-US', suffix: '' }, { id: 'ja', locale: 'ja-JP', suffix: '-ja' }];

async function capture(browser, baseUrl, scenario, language) {
  const name = scenario.name + language.suffix;
  const context = await browser.newContext({ viewport: { width: 1152, height: 760 }, deviceScaleFactor: 1, locale: language.locale, colorScheme: 'dark' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const themes = scenario.theme ? { uiTheme: scenario.theme, editorTheme: scenario.theme, theme: scenario.theme } : {};
  const usage = scenario.usage ? { usage: Object.fromEntries(['claude', 'codex', 'antigravity'].map(agent => [agent, { enabled: true }])) } : {};
  await page.addInitScript(settings => localStorage.setItem('sdedit.settings', JSON.stringify(settings)), { fontSize: 14, scrollback: 1000, language: language.id, ...themes, ...usage });
  await page.addInitScript(() => localStorage.setItem('sdedit.recentWorkspaces', JSON.stringify(['/sample-project', '/sample-notes'])));
  await page.addInitScript({ path: join(project, 'screenshots/mock.js') });
  await page.goto(baseUrl + (scenario.query ?? ''));
  try {
    await page.waitForSelector(scenario.ready ?? '.cm-editor >> visible=true', { timeout: 5000 });
  } catch (error) {
    console.error('Screenshot setup:', await page.locator('body').innerText(), await page.evaluate(() => window.__screenshotMock?.unknown), errors);
    await page.screenshot({ path: join(output, 'debug.png') });
    throw error;
  }
  await page.waitForTimeout(1250);
  for (const action of scenario.actions) {
    await page.evaluate(id => window.__screenshotMock.emit('desktop:menu-action', id), action);
    await page.waitForTimeout(250);
  }
  for (const selector of scenario.clicks?.[language.id] ?? []) {
    await page.locator(selector).first().click();
    await page.waitForTimeout(500);
  }
  await page.addStyleTag({ content: '* { animation: none !important; transition: none !important; caret-color: transparent !important; }' });
  await page.waitForTimeout(1250);
  const required = (language.id === 'ja' && scenario.requiredJa) || scenario.required;
  for (const selector of required) assert.ok(await page.locator(selector).count(), `${name}: missing ${selector}`);
  const unknown = await page.evaluate(() => window.__screenshotMock.unknown);
  if (unknown.length || errors.length) throw new Error(`${name}: unknown IPC ${unknown.join(', ')}; page errors ${errors.join('; ')}`);
  const png = join(output, `${name}.png`);
  const webp = join(output, `${name}.webp`);
  await page.screenshot({ path: png, animations: 'disabled' });
  await run('cwebp', ['-lossless', '-quiet', png, '-o', webp]);
  console.log(`${name}: ${png} (${(await stat(png)).size} bytes), ${webp} (${(await stat(webp)).size} bytes)`);
  await context.close();
}

await mkdir(output, { recursive: true });
// Pre-bundle the language worker's compiler so that Vite does not reload the page during a capture.
const server = await createServer({ root: project, optimizeDeps: { include: ['typescript'] }, server: { host: '127.0.0.1', port: 0 } });
let browser;
try {
  await server.listen();
  const address = server.httpServer.address();
  browser = await webkit.launch({ headless: true });
  for (const language of languages) {
    for (const scenario of scenarios) await capture(browser, `http://127.0.0.1:${address.port}/`, scenario, language);
  }
} finally {
  await browser?.close();
  await server.close();
}
