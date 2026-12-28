import { useEffect, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import {
  agentHookTemplates,
  buildHookPreview,
  type AgentHookPresetId,
} from '../../services/agentHooks';
import { matchThemePreset, schemeNames, themePresets } from '../../services/themePresets';
import {
  getSettings,
  saveSettings,
  subscribeSettings,
  terminalSettingLimits,
  type AutoSaveMode,
  type CodeTheme,
  type Settings,
  type TerminalThemeName,
  type UiTheme,
} from '../../services/settings';
import {
  captureShortcutBinding,
  exportShortcutOverrides,
  findShortcutConflicts,
  formatShortcut,
  getAllShortcutCommands,
  getEffectiveShortcut,
  getReservedShortcutReason,
  getReservedShortcuts,
  importShortcutOverrides,
  isShortcutCustomized,
  reassignAppShortcut,
  resetAllAppShortcuts,
  resetAppShortcut,
  setAppShortcut,
  subscribeShortcuts,
  type AppCommandId,
  type CommandCategory,
} from '../../services/keybindingService';
import { serverLanguageNames, serverLanguages, type ServerLanguage } from '../../services/languageServer';
import { errorMessage, invoke } from '../../services/tauriBridge';
import { usageSectionEvent } from '../../services/usage';
import { InstallSkillDialog } from './InstallSkillDialog';
import { UsageSettings } from './UsageSettings';

type TrustedServer = { path: string; language: ServerLanguage; program: string };

export function SettingsTab() {
  const labels = useDisplayLanguage();
  const initial = getSettings();
  const [uiTheme, setUiTheme] = useState<UiTheme>(initial.uiTheme);
  const [showStatusBar, setShowStatusBar] = useState(initial.showStatusBar);
  const [editorTheme, setEditorTheme] = useState<CodeTheme>(initial.editorTheme);
  const [editorFontSize, setEditorFontSize] = useState(String(initial.editorFontSize));
  const [editorFontFamily, setEditorFontFamily] = useState(initial.editorFontFamily);
  const [editorWordWrap, setEditorWordWrap] = useState(initial.editorWordWrap);
  const [editorRenderWhitespace, setEditorRenderWhitespace] = useState(initial.editorRenderWhitespace);
  const [editorIndentGuides, setEditorIndentGuides] = useState(initial.editorIndentGuides);
  const [editorShowToolbar, setEditorShowToolbar] = useState(initial.editorShowToolbar);
  const [editorTrimTrailingWhitespace, setEditorTrimTrailingWhitespace] = useState(initial.editorTrimTrailingWhitespace);
  const [editorInsertFinalNewline, setEditorInsertFinalNewline] = useState(initial.editorInsertFinalNewline);
  const [editorFormatOnSave, setEditorFormatOnSave] = useState(initial.editorFormatOnSave);
  const [editorAutoSave, setEditorAutoSave] = useState<AutoSaveMode>(initial.editorAutoSave);
  const [fontSize, setFontSize] = useState(String(initial.fontSize));
  const [terminalFontFamily, setTerminalFontFamily] = useState(initial.terminalFontFamily);
  const [scrollback, setScrollback] = useState(String(initial.scrollback));
  const [theme, setTheme] = useState<TerminalThemeName>(initial.theme);
  const [shellPath, setShellPath] = useState(initial.shellPath);
  const [language, setLanguage] = useState(initial.language);
  const [terminalPaneShortcuts, setTerminalPaneShortcuts] = useState(initial.terminalPaneShortcuts);
  const [terminalControlEnabled, setTerminalControlEnabled] = useState(initial.terminalControlEnabled);
  const [restoreWindows, setRestoreWindows] = useState(initial.restoreWindows);
  const [languageServers, setLanguageServers] = useState(initial.languageServers);
  const [usage, setUsage] = useState(initial.usage);
  const [json, setJson] = useState(() => JSON.stringify({
    ...initial,
    shortcuts: exportShortcutOverrides(/Mac/.test(navigator.platform)),
  }, null, 2));
  const [mode, setMode] = useState<'form' | 'json'>('form');
  const [filter, setFilter] = useState('');
  const [error, setError] = useState<string>();
  const [saved, setSaved] = useState(false);
  const [trustedFolders, setTrustedFolders] = useState<string[]>([]);
  const [trustedServers, setTrustedServers] = useState<TrustedServer[]>([]);
  const [capturingShortcut, setCapturingShortcut] = useState<AppCommandId>();
  const [shortcutFilter, setShortcutFilter] = useState('');
  const [shortcutCategory, setShortcutCategory] = useState<'all' | CommandCategory>('all');
  const [shortcutError, setShortcutError] = useState<string>();
  const [pendingConflict, setPendingConflict] = useState<{
    id: AppCommandId;
    binding: string;
    conflicts: AppCommandId[];
  }>();
  const [, setShortcutVersion] = useState(0);
  const [hookPreset, setHookPreset] = useState<AgentHookPresetId>('claude-code');
  const [existingHookText, setExistingHookText] = useState('');
  const [hookCopied, setHookCopied] = useState(false);
  const [skillDialogOpen, setSkillDialogOpen] = useState(false);

  // 「使用量」タブの「有効にする」と、ほかのウィンドウでの保存を反映する
  useEffect(() => {
    let previous = JSON.stringify(getSettings().usage);
    return subscribeSettings(() => {
      const next = getSettings().usage;
      if (JSON.stringify(next) === previous) return;
      previous = JSON.stringify(next);
      setUsage(next);
    });
  }, []);
  // 使用量の区画を開く場合は、絞り込みと JSON の表示を解く
  useEffect(() => {
    const show = () => { setFilter(''); setMode('form'); };
    window.addEventListener(usageSectionEvent, show);
    return () => window.removeEventListener(usageSectionEvent, show);
  }, []);
  useEffect(() => subscribeShortcuts(() => setShortcutVersion(v => v + 1)), []);
  useEffect(() => {
    if (!window.__TAURI__) return;
    void invoke<string[]>('git_list_trusted').then(setTrustedFolders).catch(() => undefined);
    void invoke<TrustedServer[]>('lsp_list_trusted').then(setTrustedServers).catch(() => undefined);
  }, []);

  const query = filter.trim().toLowerCase();
  const matches = (...terms: string[]) => !query || terms.some(term => term.toLowerCase().includes(query));
  const showAppearance = matches(labels.appearanceSection, labels.language, labels.uiTheme, labels.showStatusBar, labels.restoreWindows, 'language', 'theme', 'status', 'window');
  const showEditor = matches(
    labels.editorSection, labels.editorTheme, labels.editorFontSize, labels.editorFontFamily,
    labels.editorAutoSave, labels.editorWordWrap, labels.editorRenderWhitespace,
    labels.editorTrimTrailingWhitespace, labels.editorInsertFinalNewline, labels.editorFormatOnSave,
    labels.editorShowToolbar, 'toolbar', 'editor', 'font', 'wrap', 'whitespace', 'save', 'newline', 'format', 'theme',
  );
  const showTerminal = matches(
    labels.terminalSection, labels.theme, labels.fontSize, labels.scrollback,
    labels.terminalFontFamily, labels.shell, labels.terminalPaneShortcuts, labels.terminalControlEnabled,
    'terminal', 'font', 'scrollback', 'shell', 'shortcut', 'theme', 'wsctl', 'control',
  );

  const showLanguageServers = matches(labels.languageServersSection, 'language server', 'lsp', 'rust', 'python', 'rust-analyzer', 'pyright');

  const showUsage = matches(labels.usageSection, labels.usage, labels.usageInStatusBar, labels.usageInTerminal, labels.usageStatusLine, 'usage', 'limit', 'quota', 'claude', 'codex', 'agy', 'antigravity', 'statusline', '使用量');

  function syncFromCurrent() {
    const current = getSettings();
    setUiTheme(current.uiTheme);
    setShowStatusBar(current.showStatusBar);
    setEditorTheme(current.editorTheme);
    setEditorFontSize(String(current.editorFontSize));
    setEditorFontFamily(current.editorFontFamily);
    setEditorWordWrap(current.editorWordWrap);
    setEditorRenderWhitespace(current.editorRenderWhitespace);
    setEditorIndentGuides(current.editorIndentGuides);
    setEditorShowToolbar(current.editorShowToolbar);
    setEditorTrimTrailingWhitespace(current.editorTrimTrailingWhitespace);
    setEditorInsertFinalNewline(current.editorInsertFinalNewline);
    setEditorFormatOnSave(current.editorFormatOnSave);
    setEditorAutoSave(current.editorAutoSave);
    setFontSize(String(current.fontSize));
    setTerminalFontFamily(current.terminalFontFamily);
    setScrollback(String(current.scrollback));
    setTheme(current.theme);
    setShellPath(current.shellPath);
    setLanguage(current.language);
    setTerminalPaneShortcuts(current.terminalPaneShortcuts);
    setTerminalControlEnabled(current.terminalControlEnabled);
    setRestoreWindows(current.restoreWindows);
    setLanguageServers(current.languageServers);
    setUsage(current.usage);
    const mac = /Mac/.test(navigator.platform);
    setJson(JSON.stringify({ ...current, shortcuts: exportShortcutOverrides(mac) }, null, 2));
  }

  function changeMode(next: typeof mode) {
    if (next === mode) return;
    setError(undefined);
    setSaved(false);
    syncFromCurrent();
    setMode(next);
  }

  const schemeOptions = <>
    <option value="nord">{labels.nord}</option>
    <option value="monokai">{labels.monokai}</option>
    <option value="solarized-dark">{labels.solarizedDark}</option>
    {Object.entries(schemeNames).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
  </>;

  return (
    <section className="settings-panel" aria-label={labels.settings}>
      <div className="settings-container">
        <form
          className="settings-form"
          onChange={() => { setSaved(false); setError(undefined); }}
          onSubmit={event => {
            event.preventDefault();
            setError(undefined);
            setSaved(false);
            try {
              const mac = /Mac/.test(navigator.platform);
              if (mode === 'json') {
                const parsed = JSON.parse(json) as Record<string, unknown>;
                const { shortcuts: parsedShortcuts, ...settingsRest } = parsed;
                saveSettings(settingsRest);
                if (parsedShortcuts !== undefined) {
                  importShortcutOverrides(parsedShortcuts, mac);
                }
              } else {
                saveSettings({
                  uiTheme,
                  showStatusBar,
                  editorTheme,
                  editorFontSize: Number(editorFontSize),
                  editorFontFamily,
                  editorWordWrap,
                  editorRenderWhitespace,
                  editorIndentGuides,
                  editorShowToolbar,
                  editorTrimTrailingWhitespace,
                  editorInsertFinalNewline,
                  editorFormatOnSave,
                  editorAutoSave,
                  fontSize: Number(fontSize),
                  terminalFontFamily,
                  scrollback: Number(scrollback),
                  theme,
                  shellPath,
                  language,
                  terminalPaneShortcuts,
                  terminalControlEnabled,
                  restoreWindows,
                  languageServers,
                  usage,
                } satisfies Settings);
              }
              syncFromCurrent();
              setSaved(true);
            } catch (error) {
              setError(errorMessage(error));
            }
          }}
        >
          <div className="settings-header">
            <div className="settings-mode-switch" role="group" aria-label={labels.settingsFormat}>
              <button type="button" aria-pressed={mode === 'form'} onClick={() => changeMode('form')}>{labels.form}</button>
              <button type="button" aria-pressed={mode === 'json'} onClick={() => changeMode('json')}>JSON</button>
            </div>
            <button className="button-primary" type="submit">{labels.saveSettings}</button>
          </div>
          {error && <p className="settings-status" role="alert">{error}</p>}
          {saved && <p className="settings-status" role="status">{labels.saved}</p>}

          {mode === 'form' ? (
            <>
              <input
                type="search"
                className="settings-search"
                aria-label={labels.searchSettings}
                placeholder={labels.searchSettings}
                value={filter}
                onChange={event => setFilter(event.target.value)}
              />
              {!showAppearance && !showEditor && !showTerminal && !showLanguageServers && !showUsage && (
                <p className="settings-status">{labels.noMatchingSettings}</p>
              )}
              {showAppearance && <fieldset className="settings-group">
                <legend>{labels.appearanceSection}</legend>
                <label>
                  <span>{labels.themePreset}</span>
                  <select value={matchThemePreset({ uiTheme, editorTheme, theme })} onChange={event => {
                    const preset = themePresets.find(item => item.id === event.target.value);
                    if (!preset) return;
                    setUiTheme(preset.uiTheme);
                    setEditorTheme(preset.editorTheme);
                    setTheme(preset.theme);
                  }}>
                    <option value="custom" disabled>{labels.customTheme}</option>
                    <option value="dark">{labels.dark}</option>
                    <option value="light">{labels.light}</option>
                    <option value="midnight">{labels.midnight}</option>
                    {schemeOptions}
                  </select>
                </label>
                <div className="settings-grid">
                  <label>
                    <span>{labels.language}</span>
                    <select value={language} onChange={event => setLanguage(event.target.value as Settings['language'])}>
                      <option value="en">English</option>
                      <option value="ja">日本語</option>
                    </select>
                  </label>
                  <label>
                    <span>{labels.uiTheme}</span>
                    <select value={uiTheme} onChange={event => setUiTheme(event.target.value as UiTheme)}>
                      <option value="system">{labels.systemTheme}</option>
                      <option value="dark">{labels.dark}</option>
                      <option value="light">{labels.light}</option>
                      <option value="midnight">{labels.midnight}</option>
                      {schemeOptions}
                    </select>
                  </label>
                </div>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={showStatusBar} onChange={event => setShowStatusBar(event.target.checked)} />
                  <span>{labels.showStatusBar}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={restoreWindows} onChange={event => setRestoreWindows(event.target.checked)} />
                  <span>{labels.restoreWindows}</span>
                </label>
              </fieldset>}

              {showEditor && <fieldset className="settings-group">
                <legend>{labels.editorSection}</legend>
                <div className="settings-grid">
                  <label>
                    <span>{labels.editorTheme}</span>
                    <select value={editorTheme} onChange={event => setEditorTheme(event.target.value as CodeTheme)}>
                      <option value="abyss">{labels.abyss}</option>
                      <option value="light">{labels.light}</option>
                      {schemeOptions}
                    </select>
                  </label>
                  <label>
                    <span>{labels.editorFontSize}</span>
                    <input
                      type="number"
                      required
                      min={terminalSettingLimits.editorFontSize[0]}
                      max={terminalSettingLimits.editorFontSize[1]}
                      value={editorFontSize}
                      onChange={event => setEditorFontSize(event.target.value)}
                    />
                  </label>
                </div>
                <label>
                  <span>{labels.editorFontFamily}</span>
                  <input
                    value={editorFontFamily}
                    placeholder={labels.fontFamilyPlaceholder}
                    onChange={event => setEditorFontFamily(event.target.value)}
                  />
                </label>
                <label>
                  <span>{labels.editorAutoSave}</span>
                  <select value={editorAutoSave} onChange={event => setEditorAutoSave(event.target.value as AutoSaveMode)}>
                    <option value="off">{labels.autoSaveOff}</option>
                    <option value="onFocusChange">{labels.autoSaveOnFocusChange}</option>
                    <option value="afterDelay">{labels.autoSaveAfterDelay}</option>
                  </select>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorWordWrap} onChange={event => setEditorWordWrap(event.target.checked)} />
                  <span>{labels.editorWordWrap}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorRenderWhitespace} onChange={event => setEditorRenderWhitespace(event.target.checked)} />
                  <span>{labels.editorRenderWhitespace}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorShowToolbar} onChange={event => setEditorShowToolbar(event.target.checked)} />
                  <span>{labels.editorShowToolbar}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorIndentGuides} onChange={event => setEditorIndentGuides(event.target.checked)} />
                  <span>{labels.editorIndentGuides}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorTrimTrailingWhitespace} onChange={event => setEditorTrimTrailingWhitespace(event.target.checked)} />
                  <span>{labels.editorTrimTrailingWhitespace}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorInsertFinalNewline} onChange={event => setEditorInsertFinalNewline(event.target.checked)} />
                  <span>{labels.editorInsertFinalNewline}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={editorFormatOnSave} onChange={event => setEditorFormatOnSave(event.target.checked)} />
                  <span>{labels.editorFormatOnSave}</span>
                </label>
              </fieldset>}

              {showTerminal && <fieldset className="settings-group">
                <legend>{labels.terminalSection}</legend>
                <div className="settings-grid">
                  <label>
                    <span>{labels.theme}</span>
                    <select value={theme} onChange={event => setTheme(event.target.value as TerminalThemeName)}>
                      <option value="dark">{labels.dark}</option>
                      <option value="light">{labels.light}</option>
                      {schemeOptions}
                    </select>
                  </label>
                  <label>
                    <span>{labels.fontSize}</span>
                    <input
                      type="number"
                      required
                      min={terminalSettingLimits.fontSize[0]}
                      max={terminalSettingLimits.fontSize[1]}
                      value={fontSize}
                      onChange={event => setFontSize(event.target.value)}
                    />
                  </label>
                  <label>
                    <span>{labels.scrollback}</span>
                    <input
                      type="number"
                      required
                      min={terminalSettingLimits.scrollback[0]}
                      max={terminalSettingLimits.scrollback[1]}
                      value={scrollback}
                      onChange={event => setScrollback(event.target.value)}
                    />
                  </label>
                </div>
                <label>
                  <span>{labels.terminalFontFamily}</span>
                  <input
                    value={terminalFontFamily}
                    placeholder={labels.fontFamilyPlaceholder}
                    onChange={event => setTerminalFontFamily(event.target.value)}
                  />
                </label>
                <label>
                  <span>{labels.shell}</span>
                  <input value={shellPath} placeholder={labels.systemDefault} onChange={event => setShellPath(event.target.value)} />
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={terminalPaneShortcuts} onChange={event => setTerminalPaneShortcuts(event.target.checked)} />
                  <span>{labels.terminalPaneShortcuts}</span>
                </label>
                <label className="settings-checkbox">
                  <input type="checkbox" checked={terminalControlEnabled} onChange={event => setTerminalControlEnabled(event.target.checked)} />
                  <span>{labels.terminalControlEnabled}</span>
                </label>
              </fieldset>}

              {showLanguageServers && <fieldset className="settings-group">
                <legend>{labels.languageServersSection}</legend>
                <p className="settings-status">{labels.languageServersNotice}</p>
                {serverLanguages.map(id => {
                  const update = (patch: Partial<typeof languageServers.rust>) =>
                    setLanguageServers(current => ({ ...current, [id]: { ...current[id], ...patch } }));
                  return <div key={id} className="settings-language-server">
                    <label className="settings-checkbox">
                      <input type="checkbox" checked={languageServers[id].enabled} onChange={event => update({ enabled: event.target.checked })} />
                      <span>{serverLanguageNames[id]}</span>
                    </label>
                    <label>
                      <span>{serverLanguageNames[id]}: {labels.languageServerPath}</span>
                      <input value={languageServers[id].path} placeholder={labels.languageServerDetect} onChange={event => update({ path: event.target.value })} />
                    </label>
                  </div>;
                })}
              </fieldset>}

              {showUsage && <UsageSettings value={usage} language={language} onChange={setUsage} />}
            </>
          ) : (
            <label className="settings-json-field">
              <span>{labels.settingsJson}</span>
              <textarea rows={14} spellCheck={false} value={json} onChange={event => setJson(event.target.value)} />
            </label>
          )}
        </form>

        {window.__TAURI__ && (
          <section className="settings-group" aria-label={labels.trustedFoldersSection}>
            <h3>{labels.trustedFoldersSection}</h3>
            <h4>Git</h4>
            {trustedFolders.length === 0 ? (
              <p className="settings-status">{labels.noTrustedFolders}</p>
            ) : (
              <ul className="settings-trusted-list">
                {trustedFolders.map(folder => (
                  <li key={folder}>
                    <code title={folder}>{folder}</code>
                    <button
                      type="button"
                      className="button-secondary"
                      onClick={() => void invoke<string[]>('git_revoke_trust', { path: folder })
                        .then(setTrustedFolders, err => setError(errorMessage(err)))}
                    >
                      {labels.revokeTrust}
                    </button>
                  </li>
                ))}
              </ul>
            )}
            <h4>{labels.languageServersSection}</h4>
            {trustedServers.length === 0 ? (
              <p className="settings-status">{labels.noTrustedFolders}</p>
            ) : (
              <ul className="settings-trusted-list">
                {trustedServers.map(({ path, language: id, program }) => (
                  <li key={`${id}:${path}`}>
                    <code title={`${path}\n${program}`}>{serverLanguageNames[id]}: {path}</code>
                    <button
                      type="button"
                      className="button-secondary"
                      onClick={() => void invoke<TrustedServer[]>('lsp_revoke_trust', { path, language: id })
                        .then(setTrustedServers, err => setError(errorMessage(err)))}
                    >
                      {labels.revokeTrust}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        <section className="settings-group" aria-label={labels.agentHooksSection}>
          <div className="settings-header">
            <h3>{labels.agentHooksSection}</h3>
            {window.__TAURI__ && (
              <button
                type="button"
                className="button-secondary"
                onClick={() => setSkillDialogOpen(true)}
              >
                {labels['install-agent-skill']}
              </button>
            )}
          </div>
          <p className="settings-status">{labels.agentHooksNotice}</p>
          {(() => {
            const template = agentHookTemplates.find(item => item.id === hookPreset) ?? agentHookTemplates[0];
            const preview = buildHookPreview(template, existingHookText);
            return (
              <div className="agent-hooks-box">
                <div className="settings-grid">
                  <label>
                    <span>Agent</span>
                    <select
                      value={hookPreset}
                      onChange={event => {
                        setHookPreset(event.target.value as AgentHookPresetId);
                        setHookCopied(false);
                      }}
                    >
                      {agentHookTemplates.map(item => (
                        <option key={item.id} value={item.id}>{item.name}</option>
                      ))}
                    </select>
                  </label>
                  <label>
                    <span>{labels.agentHooksTarget}</span>
                    <input readOnly value={template.targetPath} />
                  </label>
                </div>
                <p className="settings-status">
                  {language === 'ja' ? template.descriptionJa : template.descriptionEn}
                </p>
                <textarea
                  rows={4}
                  spellCheck={false}
                  placeholder={labels.agentHooksExistingPlaceholder}
                  value={existingHookText}
                  onChange={event => {
                    setExistingHookText(event.target.value);
                    setHookCopied(false);
                  }}
                />
                {preview.ok ? (
                  <>
                    <label className="settings-json-field">
                      <span>{labels.agentHooksDiffPreview}</span>
                      <pre className="agent-hooks-diff">{preview.diff}</pre>
                    </label>
                    <div className="dialog-actions">
                      {hookCopied && <span className="settings-status" role="status">{labels.agentHooksCopied}</span>}
                      <button
                        type="button"
                        className="button-secondary"
                        onClick={() => {
                          void navigator.clipboard?.writeText(preview.merged).then(() => setHookCopied(true)).catch(() => undefined);
                        }}
                      >
                        {labels.agentHooksCopySnippet}
                      </button>
                    </div>
                  </>
                ) : (
                  <p className="settings-status" role="alert">{preview.error}</p>
                )}
              </div>
            );
          })()}
        </section>

        <section className="settings-group" aria-label={labels.shortcuts}>
          <h3>{labels.shortcuts}</h3>
          {(() => {
            const mac = /Mac/.test(navigator.platform);
            const allCommands = getAllShortcutCommands();
            const commandLabel = (cmdId: AppCommandId) => {
              const info = allCommands.find(c => c.id === cmdId);
              if (!info) return cmdId;
              const match = /^workset-select-(\d+)$/.exec(cmdId);
              if (match) return `${labels[info.labelKey]} #${match[1]}`;
              return labels[info.labelKey];
            };
            const q = shortcutFilter.trim().toLowerCase();
            const filtered = allCommands.filter(cmd => {
              if (shortcutCategory !== 'all' && cmd.category !== shortcutCategory) return false;
              if (!q) return true;
              const title = commandLabel(cmd.id).toLowerCase();
              const formatted = (formatShortcut(getEffectiveShortcut(cmd.id, mac), mac) ?? '').toLowerCase();
              return title.includes(q) || cmd.id.toLowerCase().includes(q) || formatted.includes(q);
            });
            const reservedList = getReservedShortcuts(mac);
            return (
              <>
                <div className="shortcut-controls">
                  <input
                    type="search"
                    aria-label={labels.shortcutSearchPlaceholder}
                    placeholder={labels.shortcutSearchPlaceholder}
                    value={shortcutFilter}
                    onChange={event => setShortcutFilter(event.target.value)}
                  />
                  <select
                    aria-label={labels.shortcuts}
                    value={shortcutCategory}
                    onChange={event => setShortcutCategory(event.target.value as 'all' | CommandCategory)}
                  >
                    <option value="all">{labels.shortcutCategoryAll}</option>
                    <option value="file">{labels.shortcutCategoryFile}</option>
                    <option value="edit">{labels.shortcutCategoryEdit}</option>
                    <option value="view">{labels.shortcutCategoryView}</option>
                    <option value="navigate">{labels.shortcutCategoryNavigate}</option>
                    <option value="terminal">{labels.shortcutCategoryTerminal}</option>
                    <option value="help">{labels.shortcutCategoryHelp}</option>
                  </select>
                  <button
                    type="button"
                    className="button-secondary"
                    onClick={() => {
                      resetAllAppShortcuts();
                      setCapturingShortcut(undefined);
                      setPendingConflict(undefined);
                      setShortcutError(undefined);
                    }}
                  >
                    {labels.resetAllShortcuts}
                  </button>
                </div>
                {shortcutError && <p className="shortcut-conflict" role="alert">{shortcutError}</p>}
                {pendingConflict && (
                  <div className="shortcut-conflict-banner" role="alert">
                    <span>
                      <kbd>{formatShortcut(pendingConflict.binding, mac)}</kbd>{' '}
                      {labels.shortcutConflictPrompt}:{' '}
                      {pendingConflict.conflicts.map(cid => commandLabel(cid)).join(', ')}
                    </span>
                    <div className="shortcut-row-actions">
                      <button
                        type="button"
                        className="button-primary"
                        onClick={() => {
                          reassignAppShortcut(pendingConflict.id, pendingConflict.binding, pendingConflict.conflicts, mac);
                          setPendingConflict(undefined);
                          setShortcutError(undefined);
                        }}
                      >
                        {labels.shortcutReassign}
                      </button>
                      <button
                        type="button"
                        className="button-secondary"
                        onClick={() => setPendingConflict(undefined)}
                      >
                        {labels.shortcutCancel}
                      </button>
                    </div>
                  </div>
                )}
                <dl className="settings-shortcuts">
                  {filtered.map(cmd => {
                    const isCapturing = capturingShortcut === cmd.id;
                    const effective = getEffectiveShortcut(cmd.id, mac);
                    const formatted = formatShortcut(effective, mac);
                    const customized = isShortcutCustomized(cmd.id, mac);
                    return (
                      <div key={cmd.id}>
                        <dt>
                          <span>{commandLabel(cmd.id)}</span>
                        </dt>
                        <dd className="shortcut-row-actions">
                          <button
                            type="button"
                            className="button-secondary"
                            aria-pressed={isCapturing}
                            onClick={() => {
                              setPendingConflict(undefined);
                              setShortcutError(undefined);
                              setCapturingShortcut(isCapturing ? undefined : cmd.id);
                            }}
                            onKeyDown={event => {
                              if (!isCapturing) return;
                              if (event.nativeEvent.isComposing) return;
                              event.preventDefault();
                              event.stopPropagation();
                              if (event.key === 'Escape') {
                                setCapturingShortcut(undefined);
                                return;
                              }
                              const captured = captureShortcutBinding(event.nativeEvent);
                              if (!captured) return;
                              const reservedReason = getReservedShortcutReason(captured, mac);
                              if (reservedReason) {
                                setShortcutError(`${labels.shortcutReservedError} (${formatShortcut(captured, mac)}: ${reservedReason})`);
                                setCapturingShortcut(undefined);
                                return;
                              }
                              const conflicts = findShortcutConflicts(cmd.id, captured, mac);
                              setCapturingShortcut(undefined);
                              if (conflicts.length > 0) {
                                setPendingConflict({ id: cmd.id, binding: captured, conflicts });
                                return;
                              }
                              setAppShortcut(cmd.id, captured, mac);
                              setShortcutError(undefined);
                            }}
                          >
                            {isCapturing
                              ? labels.pressShortcut
                              : formatted
                                ? <kbd>{formatted}</kbd>
                                : <span className="settings-muted">{labels.shortcutUnassigned}</span>}
                          </button>
                          {effective && (
                            <button
                              type="button"
                              onClick={() => {
                                setAppShortcut(cmd.id, null, mac);
                                setPendingConflict(undefined);
                                setShortcutError(undefined);
                              }}
                            >
                              {labels.clearShortcut}
                            </button>
                          )}
                          {customized && (
                            <button
                              type="button"
                              onClick={() => {
                                resetAppShortcut(cmd.id, mac);
                                setPendingConflict(undefined);
                                setShortcutError(undefined);
                              }}
                            >
                              {labels.resetShortcut}
                            </button>
                          )}
                        </dd>
                      </div>
                    );
                  })}
                </dl>
                <details className="shortcut-reserved-details">
                  <summary>{labels.reservedShortcutsHeading}</summary>
                  <dl className="settings-shortcuts">
                    {reservedList.map(entry => (
                      <div key={entry.binding}>
                        <dt>{entry.reason}</dt>
                        <dd><kbd>{formatShortcut(entry.binding, mac)}</kbd></dd>
                      </div>
                    ))}
                  </dl>
                </details>
              </>
            );
          })()}
        </section>
      </div>
      {skillDialogOpen && <InstallSkillDialog onClose={() => setSkillDialogOpen(false)} />}
    </section>
  );
}
