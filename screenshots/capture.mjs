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
  { name: 'welcome', query: '?welcome', ready: '.empty', actions: [], required: ['.empty'] },
  { name: 'workspace', actions: [], required: ['.cm-editor'] },
  { name: 'split', actions: ['split-right', 'terminal'], required: ['.cm-editor', '.xterm-screen'] },
  { name: 'problems-output', actions: ['problems', 'output'], required: ['text=Problems', 'text=Output'] },
  { name: 'tab-groups', actions: ['workset-new', 'terminal', 'workset-prev'], required: ['text=Group 1', 'text=Group 2'] },
  { name: 'settings', actions: ['settings'], required: ['text=Settings'] },
];

async function capture(browser, baseUrl, scenario) {
  const context = await browser.newContext({ viewport: { width: 1152, height: 760 }, deviceScaleFactor: 1, locale: 'en-US', colorScheme: 'dark' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.addInitScript({ path: join(project, 'screenshots/mock.js') });
  await page.goto(baseUrl + (scenario.query ?? ''));
  try {
    await page.waitForSelector(scenario.ready ?? '.cm-editor', { timeout: 5000 });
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
  await page.addStyleTag({ content: '* { animation: none !important; transition: none !important; caret-color: transparent !important; }' });
  await page.waitForTimeout(1250);
  for (const selector of scenario.required) assert.ok(await page.locator(selector).count(), `${scenario.name}: missing ${selector}`);
  const unknown = await page.evaluate(() => window.__screenshotMock.unknown);
  if (unknown.length || errors.length) throw new Error(`${scenario.name}: unknown IPC ${unknown.join(', ')}; page errors ${errors.join('; ')}`);
  const png = join(output, `${scenario.name}.png`);
  const webp = join(output, `${scenario.name}.webp`);
  await page.screenshot({ path: png, animations: 'disabled' });
  await run('cwebp', ['-lossless', '-quiet', png, '-o', webp]);
  console.log(`${scenario.name}: ${png} (${(await stat(png)).size} bytes), ${webp} (${(await stat(webp)).size} bytes)`);
  await context.close();
}

await mkdir(output, { recursive: true });
const server = await createServer({ root: project, server: { host: '127.0.0.1', port: 0 } });
let browser;
try {
  await server.listen();
  const address = server.httpServer.address();
  browser = await webkit.launch({ headless: true });
  for (const scenario of scenarios) await capture(browser, `http://127.0.0.1:${address.port}/`, scenario);
} finally {
  await browser?.close();
  await server.close();
}
