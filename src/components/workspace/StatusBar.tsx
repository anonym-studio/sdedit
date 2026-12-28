import { Braces, Gauge, GitBranch, WrapText } from 'lucide-react';
import { useEffect, useState, useSyncExternalStore } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { ariaShortcut, getShortcutRevision, shortcutTooltip, subscribeShortcuts } from '../../services/keybindingService';
import { languageOptions } from '../../services/editorLanguage';
import { activeServerStatus, getServerVersion, serverLanguage, serverLanguageNames, subscribeServers } from '../../services/languageServer';
import { invoke } from '../../services/tauriBridge';
import { getSettings, subscribeSettings, updateSettings } from '../../services/settings';
import {
  formatPercent, formatTime, getUsage, highestWindow, subscribeUsage, usageAgentNames, usageAgentShortNames, usageLevel, usageStateLabel, windowName,
} from '../../services/usage';
import {
  cycleActiveEditorIndent,
  getStatusBarSnapshot,
  setActiveEditorLanguage,
  setActiveEditorLineEnding,
  subscribeStatusBar,
} from '../../services/statusBarStore';

export function StatusBar({
  root,
  gitBranch,
  gitTrusted,
  onOpenGit,
  onTrustGit,
  onOpenGoToLine,
  onOpenUsage,
}: {
  root?: string;
  gitBranch?: string | null;
  gitTrusted?: boolean;
  onOpenGit(): void;
  onTrustGit(): void;
  onOpenGoToLine(): void;
  onOpenUsage(): void;
}) {
  const labels = useDisplayLanguage();
  const mac = /Mac/.test(navigator.platform);
  useSyncExternalStore(subscribeShortcuts, getShortcutRevision);
  const settings = useSyncExternalStore(subscribeSettings, getSettings);
  const { editor } = useSyncExternalStore(subscribeStatusBar, getStatusBarSnapshot);

  useSyncExternalStore(subscribeServers, getServerVersion);

  if (!settings.showStatusBar) return null;

  const language = editor && serverLanguage(editor.path);
  const server = editor && activeServerStatus(editor.path);
  const serverLabel = language && server && `${serverLanguageNames[language]}: ${labels[`server-${server.state}`]}`;
  const serverTitle = language && server && [
    server.state === 'untrusted' ? labels.languageServerAllow
      : server.state === 'unavailable' ? labels[`server-install-${language}`]
        : server.state === 'disabled' ? undefined : labels.languageServerRestart,
    server.program && `${labels.languageServerProgram}: ${server.program}`,
    server.message,
  ].filter(Boolean).join('\n');

  const indentLabel = editor
    ? editor.indent.kind === 'tabs'
      ? `Tab Size: ${editor.indent.size}`
      : `Spaces: ${editor.indent.size}`
    : undefined;

  const cursorLabel = editor
    ? [
      `Ln ${editor.line}, Col ${editor.column}`,
      editor.cursorCount > 1 ? `(${editor.cursorCount} cursors)` : editor.selectedChars > 0 ? `(${editor.selectedChars} selected)` : '',
    ].filter(Boolean).join(' ')
    : undefined;

  return (
    <footer className="status-bar" role="contentinfo" aria-label={labels.statusBar}>
      <div className="status-bar-left">
        {root && (gitTrusted === false ? (
          <button type="button" className="status-item" onClick={onTrustGit} title={labels.gitDisabledUntilTrusted}>
            <GitBranch aria-hidden="true" />
            <span>{labels.gitUntrusted}</span>
          </button>
        ) : (
          <button type="button" className="status-item" onClick={onOpenGit} title={shortcutTooltip(labels['git-branches'], 'git-branches', mac)} aria-keyshortcuts={ariaShortcut('git-branches', mac)}>
            <GitBranch aria-hidden="true" />
            <span>{gitBranch ?? 'Git'}</span>
          </button>
        ))}
      </div>
      <div className="status-bar-right">
        {root && <UsageItem onOpen={onOpenUsage} />}
        {serverLabel && server.state !== 'stopped' && <button type="button" className="status-item" title={serverTitle}
          disabled={server.state === 'disabled'}
          onClick={() => void invoke(server.state === 'untrusted' ? 'lsp_enable' : 'lsp_restart', { language }).catch(() => undefined)}>
          <Braces aria-hidden="true" />
          <span>{serverLabel}</span>
        </button>}
        {editor && <>
          <button type="button" className="status-item" onClick={onOpenGoToLine} title={shortcutTooltip(labels['go-to-line'], 'go-to-line', mac)} aria-keyshortcuts={ariaShortcut('go-to-line', mac)}>
            {cursorLabel}
          </button>
          <button type="button" className="status-item" onClick={cycleActiveEditorIndent} title={labels.changeIndentation}>
            {indentLabel}
          </button>
          <span className="status-item status-text">{editor.encoding}</span>
          <select
            className="status-item status-select"
            aria-label={labels.lineEnding}
            title={labels.lineEnding}
            value={editor.lineEnding}
            onChange={event => setActiveEditorLineEnding(event.target.value as 'LF' | 'CRLF' | 'CR')}
          >
            <option value="LF">LF</option>
            <option value="CRLF">CRLF</option>
            <option value="CR">CR</option>
          </select>
          <select
            className="status-item status-select"
            aria-label={labels.languageMode}
            title={labels.languageMode}
            value={editor.languageId}
            onChange={event => setActiveEditorLanguage(event.target.value)}
          >
            {languageOptions.map(opt => (
              <option key={opt.id} value={opt.id}>
                {opt.id === 'auto' ? `${editor.language}` : opt.label}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="status-item"
            onClick={() => updateSettings({ editorWordWrap: !settings.editorWordWrap })}
            title={shortcutTooltip(labels['toggle-word-wrap'], 'toggle-word-wrap', mac)}
            aria-keyshortcuts={ariaShortcut('toggle-word-wrap', mac)}
          >
            <WrapText aria-hidden="true" />
            <span>{settings.editorWordWrap ? labels.wrapOn : labels.wrapOff}</span>
          </button>
        </>}
      </div>
    </footer>
  );
}

/** US5: エージェントごとに、最も使用率の高い枠を示す */
function UsageItem({ onOpen }: { onOpen(): void }) {
  const labels = useDisplayLanguage();
  const { usage: settings, language } = useSyncExternalStore(subscribeSettings, getSettings);
  const usage = useSyncExternalStore(subscribeUsage, getUsage);
  const [now, setNow] = useState(() => Date.now());
  const shown = usage.filter(({ agent }) => settings[agent].enabled && settings[agent].statusBar);
  const active = shown.length > 0;

  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, [active]);

  if (!active) return null;
  const items = shown.map(value => {
    const highest = highestWindow(value, now);
    const percent = highest ? formatPercent(highest.window.usedPercent) : '—';
    const detail = highest ? [
      highest.group, windowName(highest.window, labels), percent,
      highest.window.resetsAt !== null && labels.usageResetsAt.replace('{time}', formatTime(highest.window.resetsAt, language)),
    ].filter(Boolean).join(' · ') : usageStateLabel(value, labels);
    return { agent: value.agent, percent, level: highest ? usageLevel(highest.window.usedPercent) : 'normal', title: `${usageAgentNames[value.agent]}: ${detail}` };
  });
  const title = items.map(item => item.title).join('\n');
  return <button type="button" className="status-item usage-status" onClick={onOpen} title={title} aria-label={`${labels.usage}. ${title}`}>
    <Gauge aria-hidden="true" />
    {items.map(({ agent, percent, level }) => <span key={agent} data-level={level}>{usageAgentShortNames[agent]} {percent}</span>)}
  </button>;
}
