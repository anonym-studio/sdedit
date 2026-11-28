// AG-03: 主要な CLI エージェント向けの wsctl notify フック設定と差分プレビューを生成する（既存ファイルは勝手に変更しない）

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

export const agentHookTemplates: readonly AgentHookTemplate[] = [
  {
    id: 'claude-code',
    name: 'Claude Code',
    targetPath: '.claude/settings.local.json',
    format: 'json',
    descriptionEn: 'Sends waiting / completed notifications to sdedit when Claude Code stops or needs input.',
    descriptionJa: 'Claude Code が入力待ちまたは完了したときに sdedit へ通知を送ります。',
    snippet: JSON.stringify(
      {
        hooks: {
          Notification: [
            {
              matcher: '',
              hooks: [{ type: 'command', command: 'wsctl notify notice "Claude Code needs input"' }],
            },
          ],
          Stop: [
            {
              matcher: '',
              hooks: [{ type: 'command', command: 'wsctl notify completed "Claude Code finished"' }],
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
    descriptionEn: 'Sends notifications to sdedit on Gemini CLI AfterAgent / Notification hooks.',
    descriptionJa: 'Gemini CLI の AfterAgent / Notification フックで sdedit へ通知を送ります。',
    snippet: JSON.stringify(
      {
        hooks: {
          Notification: [
            {
              hooks: [{ type: 'command', command: 'wsctl notify notice "Gemini CLI needs input"' }],
            },
          ],
          AfterAgent: [
            {
              hooks: [{ type: 'command', command: 'wsctl notify completed "Gemini CLI finished"' }],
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
    descriptionEn: 'Calls wsctl notify when Codex CLI completes a turn.',
    descriptionJa: 'Codex CLI のターン完了時に wsctl notify を呼び出します。',
    snippet: 'notify = ["wsctl", "notify", "completed", "Codex CLI finished"]',
  },
];

/** 既存の JSON 設定とフック設定をマージしたプレビューを生成する（無効な JSON の場合は新規スニペットを返す） */
export function mergeJsonHookPreview(existingText: string, templateSnippet: string): string {
  if (!existingText.trim()) return `${templateSnippet}\n`;
  try {
    const existing = JSON.parse(existingText) as Record<string, unknown>;
    const incoming = JSON.parse(templateSnippet) as Record<string, unknown>;
    if (!existing || typeof existing !== 'object' || Array.isArray(existing)) {
      return `${templateSnippet}\n`;
    }
    const existingHooks = (existing.hooks && typeof existing.hooks === 'object' && !Array.isArray(existing.hooks))
      ? existing.hooks as Record<string, unknown>
      : {};
    const incomingHooks = (incoming.hooks && typeof incoming.hooks === 'object' && !Array.isArray(incoming.hooks))
      ? incoming.hooks as Record<string, unknown>
      : {};
    const merged = {
      ...existing,
      hooks: {
        ...existingHooks,
        ...incomingHooks,
      },
    };
    return `${JSON.stringify(merged, null, 2)}\n`;
  } catch {
    return `${templateSnippet}\n`;
  }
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
