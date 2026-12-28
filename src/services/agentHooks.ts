// AG-03 / B2: 主要な CLI エージェント向けの wsctl hook 設定と差分プレビューを生成する（既存ファイルは勝手に変更しない）

export type AgentHookPresetId = 'claude-code' | 'gemini-cli' | 'codex-cli';

export type AgentHookTemplate = {
  id: AgentHookPresetId;
  name: string;
  targetPath: string;
  format: 'json' | 'toml';
  descriptionEn: string;
  descriptionJa: string;
  snippet: string;
};

export type HookPreviewResult =
  | { ok: true; merged: string; diff: string }
  | { ok: false; error: string };

export const agentHookTemplates: readonly AgentHookTemplate[] = [
  {
    id: 'claude-code',
    name: 'Claude Code',
    targetPath: '.claude/settings.local.json',
    format: 'json',
    descriptionEn: 'Claude Code hook behavior is not verified. Outside sdedit, wsctl must be on PATH; otherwise the hook command fails. When found, wsctl hook exits 0 without notifying.',
    descriptionJa: 'Claude Code のフック動作は未確認です。sdedit の外では wsctl に PATH が通っていないとフックが失敗します。見つかれば通知せず終了 0 になります。',
    snippet: JSON.stringify(
      {
        hooks: {
          Notification: [
            {
              matcher: '',
              hooks: [{ type: 'command', command: 'wsctl hook claude waiting' }],
            },
          ],
          Stop: [
            {
              matcher: '',
              hooks: [{ type: 'command', command: 'wsctl hook claude completed' }],
            },
          ],
        },
      },
      null,
      2,
    ),
  },
  {
    id: 'gemini-cli',
    name: 'Gemini CLI',
    targetPath: '.gemini/settings.json',
    format: 'json',
    descriptionEn: 'Gemini CLI hook behavior is not verified. Outside sdedit, wsctl must be on PATH; otherwise the hook command fails. When found, wsctl hook emits {} and exits 0.',
    descriptionJa: 'Gemini CLI のフック動作は未確認です。sdedit の外では wsctl に PATH が通っていないとフックが失敗します。見つかれば {} を出力して終了 0 になります。',
    snippet: JSON.stringify(
      {
        hooks: {
          Notification: [
            {
              hooks: [{ type: 'command', command: 'wsctl hook gemini waiting' }],
            },
          ],
          AfterAgent: [
            {
              hooks: [{ type: 'command', command: 'wsctl hook gemini completed' }],
            },
          ],
        },
      },
      null,
      2,
    ),
  },
  {
    id: 'codex-cli',
    name: 'Codex CLI',
    targetPath: '~/.codex/config.toml',
    format: 'toml',
    descriptionEn: 'Codex CLI hook behavior is not verified. The template only covers turn completion. Outside sdedit, wsctl must be on PATH; otherwise the notify command fails.',
    descriptionJa: 'Codex CLI のフック動作は未確認です。テンプレートはターン完了のみです。sdedit の外では wsctl に PATH が通っていないと通知コマンドが失敗します。',
    snippet: 'notify = ["wsctl", "hook", "codex", "completed"]',
  },
];

function extractCommands(entry: unknown): string[] {
  if (!entry || typeof entry !== 'object') return [];
  const record = entry as Record<string, unknown>;
  const commands: string[] = [];
  if (typeof record.command === 'string') commands.push(record.command);
  if (Array.isArray(record.hooks)) {
    for (const child of record.hooks) {
      commands.push(...extractCommands(child));
    }
  }
  return commands;
}

/** 既存の JSON 設定とフック設定をマージしたプレビューを生成する（既存フックは保持し、不正 JSON はエラーを返す） */
export function mergeJsonHookPreview(existingText: string, templateSnippet: string): HookPreviewResult {
  if (!existingText.trim()) {
    const merged = `${templateSnippet}\n`;
    return { ok: true, merged, diff: formatLineDiffPreview(existingText, merged) };
  }
  let existing: unknown;
  let incoming: unknown;
  try {
    existing = JSON.parse(existingText);
  } catch {
    return { ok: false, error: 'Existing configuration is not valid JSON. Fix the JSON syntax before previewing.' };
  }
  try {
    incoming = JSON.parse(templateSnippet);
  } catch {
    return { ok: false, error: 'Internal hook template is invalid JSON.' };
  }
  if (!existing || typeof existing !== 'object' || Array.isArray(existing)) {
    return { ok: false, error: 'Existing JSON root must be an object.' };
  }
  const existingRecord = existing as Record<string, unknown>;
  const incomingRecord = incoming as Record<string, unknown>;
  if ('hooks' in existingRecord && (typeof existingRecord.hooks !== 'object' || existingRecord.hooks === null || Array.isArray(existingRecord.hooks))) {
    return { ok: false, error: 'Existing "hooks" field must be a JSON object.' };
  }
  const existingHooks = (existingRecord.hooks as Record<string, unknown> | undefined) ?? {};
  const incomingHooks = (incomingRecord.hooks as Record<string, unknown> | undefined) ?? {};
  const mergedHooks: Record<string, unknown> = { ...existingHooks };

  for (const [eventName, incomingList] of Object.entries(incomingHooks)) {
    if (!Array.isArray(incomingList)) continue;
    const currentList = mergedHooks[eventName];
    if (currentList === undefined) {
      mergedHooks[eventName] = incomingList;
      continue;
    }
    if (!Array.isArray(currentList)) {
      return { ok: false, error: `Existing hooks.${eventName} must be an array.` };
    }
    const existingCommands = new Set(currentList.flatMap(extractCommands));
    const nextList = [...currentList];
    for (const item of incomingList) {
      const itemCommands = extractCommands(item);
      if (itemCommands.length > 0 && itemCommands.every(cmd => existingCommands.has(cmd))) {
        continue;
      }
      nextList.push(item);
    }
    mergedHooks[eventName] = nextList;
  }

  const merged = `${JSON.stringify({ ...existingRecord, hooks: mergedHooks }, null, 2)}\n`;
  return { ok: true, merged, diff: formatLineDiffPreview(existingText, merged) };
}

/** 既存の TOML 設定の先頭テーブルより前にトップレベル notify を挿入する（既存 notify があれば競合エラー） */
export function mergeTomlHookPreview(existingText: string, snippet: string): HookPreviewResult {
  if (!existingText.trim()) {
    const merged = `${snippet}\n`;
    return { ok: true, merged, diff: formatLineDiffPreview(existingText, merged) };
  }
  const lines = existingText.replace(/\r\n/g, '\n').split('\n');
  const firstTableIndex = lines.findIndex(line => /^\s*\[/.test(line));
  const topLevelLines = firstTableIndex === -1 ? lines : lines.slice(0, firstTableIndex);
  if (topLevelLines.some(line => /^\s*notify\s*=/.test(line))) {
    return {
      ok: false,
      error: 'A top-level "notify" setting already exists in this TOML file. Merge it manually to avoid overwriting.',
    };
  }
  let mergedLines: string[];
  if (firstTableIndex === -1) {
    const trimmed = [...lines];
    while (trimmed.length > 0 && trimmed[trimmed.length - 1] === '') trimmed.pop();
    mergedLines = [...trimmed, snippet];
  } else {
    const before = lines.slice(0, firstTableIndex);
    while (before.length > 0 && before[before.length - 1] === '') before.pop();
    const after = lines.slice(firstTableIndex);
    mergedLines = before.length ? [...before, snippet, '', ...after] : [snippet, '', ...after];
  }
  const merged = `${mergedLines.join('\n').replace(/\n*$/, '\n')}`;
  return { ok: true, merged, diff: formatLineDiffPreview(existingText, merged) };
}

export function buildHookPreview(template: AgentHookTemplate, existingText: string): HookPreviewResult {
  return template.format === 'json'
    ? mergeJsonHookPreview(existingText, template.snippet)
    : mergeTomlHookPreview(existingText, template.snippet);
}

/** 行単位の簡易ユニファイド差分プレビューを生成する */
export function formatLineDiffPreview(beforeText: string, afterText: string): string {
  const before = beforeText ? beforeText.replace(/\r\n/g, '\n').split('\n') : [];
  const after = afterText ? afterText.replace(/\r\n/g, '\n').split('\n') : [];
  const lines: string[] = [];
  const max = Math.max(before.length, after.length);
  for (let i = 0; i < max; i += 1) {
    const a = before[i];
    const b = after[i];
    if (a === b) {
      if (a !== undefined) lines.push(`  ${a}`);
    } else {
      if (a !== undefined) lines.push(`- ${a}`);
      if (b !== undefined) lines.push(`+ ${b}`);
    }
  }
  return lines.join('\n');
}

const statusLineMark = 'wsctl statusline claude';

/**
 * US1: Claude Code の設定に、使用量を送る `statusLine` を加えた内容。
 * 設定は sdedit の外の端末にも効くため、外では元のコマンドを直接実行する
 */
export function buildStatusLinePreview(existingText: string, windows: boolean): HookPreviewResult {
  let existing: unknown = {};
  try {
    if (existingText.trim()) existing = JSON.parse(existingText);
  } catch (error) {
    return { ok: false, error: `Invalid JSON: ${error instanceof Error ? error.message : String(error)}` };
  }
  if (!existing || typeof existing !== 'object' || Array.isArray(existing)) {
    return { ok: false, error: 'Existing settings must be a JSON object.' };
  }
  const { statusLine } = existing as { statusLine?: unknown };
  if (statusLine !== undefined && (!statusLine || typeof statusLine !== 'object' || Array.isArray(statusLine))) {
    return { ok: false, error: 'Existing "statusLine" must be a JSON object.' };
  }
  const { command } = (statusLine ?? {}) as { command?: unknown };
  if (command !== undefined && typeof command !== 'string') {
    return { ok: false, error: 'Existing statusLine.command must be a string.' };
  }
  if (command?.includes(statusLineMark)) return { ok: true, merged: existingText, diff: '' };
  if (command?.trim() && windows) {
    return { ok: false, error: 'On Windows, an existing status line command cannot be combined with usage reporting.' };
  }
  const inside = '[ -n "$APP_PANE_ID" ] && command -v wsctl >/dev/null 2>&1';
  const next = windows ? statusLineMark
    : command?.trim()
      ? `c='${command.replaceAll("'", "'\\''")}'; if ${inside}; then ${statusLineMark} "$c"; else sh -c "$c"; fi`
      : `if ${inside}; then ${statusLineMark}; fi`;
  const merged = `${JSON.stringify({ ...existing, statusLine: { ...statusLine, type: 'command', command: next } }, null, 2)}\n`;
  return { ok: true, merged, diff: formatLineDiffPreview(existingText, merged) };
}
