import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { registerHooks } from 'node:module';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

registerHooks({
  resolve(specifier, context, nextResolve) {
    if ((specifier.startsWith('./') || specifier.startsWith('../')) && !/\.[a-z]+$/i.test(specifier) && context.parentURL) {
      const candidate = new URL(`${specifier}.ts`, context.parentURL);
      if (existsSync(fileURLToPath(candidate))) {
        return nextResolve(pathToFileURL(fileURLToPath(candidate)).href, context);
      }
    }
    return nextResolve(specifier, context);
  },
});

const { WorkspaceLanguageService } = await import('../src/services/languageService.ts');

function withMockInvoke(handler) {
  const previous = globalThis.window;
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: handler,
      },
    },
  };
  return () => {
    globalThis.window = previous;
  };
}

class FakeWorker {
  constructor() {
    this.messages = [];
    this.terminated = false;
    this.onmessage = null;
    this.onerror = null;
  }

  postMessage(message) {
    this.messages.push(message);
    queueMicrotask(() => {
      if (this.terminated) return;
      this.onmessage?.({
        data: {
          id: message.id,
          result: { problems: [], limited: false },
        },
      });
    });
  }

  terminate() {
    this.terminated = true;
  }
}

test('WorkspaceLanguageService terminates idle worker and restarts transparently on next request (L2)', async () => {
  const workers = [];
  const restore = withMockInvoke(async command => {
    if (command === 'language_project') return { files: [], truncated: false };
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const service = new WorkspaceLanguageService('/workspace/app', () => [], {
      idleTimeoutMs: 25,
      createWorker: () => {
        const worker = new FakeWorker();
        workers.push(worker);
        return worker;
      },
    });

    await service.problems();
    assert.equal(workers.length, 1);
    assert.equal(workers[0].terminated, false);
    assert.ok(workers[0].messages[0].project);

    await new Promise(resolve => setTimeout(resolve, 60));
    assert.equal(workers[0].terminated, true);

    await service.problems();
    assert.equal(workers.length, 2);
    assert.equal(workers[1].terminated, false);
    assert.ok(workers[1].messages[0].project);

    service.dispose();
    assert.equal(workers[1].terminated, true);
  } finally {
    restore();
  }
});

test('WorkspaceLanguageService retries loading when project is invalidated in flight (N8)', async () => {
  let calls = 0;
  let service;
  const restore = withMockInvoke(async command => {
    if (command === 'language_project') {
      calls += 1;
      if (calls === 1) {
        // 非同期の読み込み中に無効化が割り込むケースを再現する
        await Promise.resolve();
        service.invalidate();
      }
      return { files: [{ path: `src/v${calls}.ts`, content: '' }], truncated: false };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  try {
    const workers = [];
    service = new WorkspaceLanguageService('/workspace/app', () => [], {
      idleTimeoutMs: 0,
      createWorker: () => {
        const worker = new FakeWorker();
        workers.push(worker);
        return worker;
      },
    });

    const result = await service.problems();
    assert.deepEqual(result, { problems: [], limited: false });
    assert.equal(calls, 2);
    assert.equal(workers[0].messages[0].project.files[0].path, 'src/v2.ts');
    service.dispose();
  } finally {
    restore();
  }
});
