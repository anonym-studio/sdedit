import { GitBranch, WrapText } from 'lucide-react';
import { useSyncExternalStore } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { languageOptions } from '../../services/editorLanguage';
import { getSettings, subscribeSettings, updateSettings } from '../../services/settings';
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
}: {
  root?: string;
  gitBranch?: string | null;
  gitTrusted?: boolean;
  onOpenGit(): void;
  onTrustGit(): void;
  onOpenGoToLine(): void;
}) {
  const labels = useDisplayLanguage();
  const settings = useSyncExternalStore(subscribeSettings, getSettings);
  const { editor } = useSyncExternalStore(subscribeStatusBar, getStatusBarSnapshot);

  if (!settings.showStatusBar) return null;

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
          <button type="button" className="status-item" onClick={onOpenGit} title={labels.diff}>
            <GitBranch aria-hidden="true" />
            <span>{gitBranch ?? 'Git'}</span>
          </button>
        ))}
      </div>
      <div className="status-bar-right">
        {editor && <>
          <button type="button" className="status-item" onClick={onOpenGoToLine} title={labels['go-to-line']}>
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
            title={labels['toggle-word-wrap']}
          >
            <WrapText aria-hidden="true" />
            <span>{settings.editorWordWrap ? labels.wrapOn : labels.wrapOff}</span>
          </button>
        </>}
      </div>
    </footer>
  );
}
