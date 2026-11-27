import { useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { getSettings, saveSettings, terminalSettingLimits, type Settings } from '../../services/settings';
import { platformShortcuts } from '../../services/keybindingService';
import { errorMessage } from '../../services/tauriBridge';

export function SettingsTab() {
  const labels = useDisplayLanguage();
  const initial = getSettings();
  const [fontSize, setFontSize] = useState(String(initial.fontSize));
  const [scrollback, setScrollback] = useState(String(initial.scrollback));
  const [theme, setTheme] = useState(initial.theme);
  const [shellPath, setShellPath] = useState(initial.shellPath);
  const [language, setLanguage] = useState(initial.language);
  const [terminalPaneShortcuts, setTerminalPaneShortcuts] = useState(initial.terminalPaneShortcuts);
  const [json, setJson] = useState(JSON.stringify(initial, null, 2));
  const [mode, setMode] = useState<'form' | 'json'>('form');
  const [error, setError] = useState<string>();
  const [saved, setSaved] = useState(false);

  function changeMode(next: typeof mode) {
    if (next === mode) return;
    setError(undefined);
    setSaved(false);
    const current = getSettings();
    setFontSize(String(current.fontSize));
    setScrollback(String(current.scrollback));
    setTheme(current.theme);
    setShellPath(current.shellPath);
    setLanguage(current.language);
    setTerminalPaneShortcuts(current.terminalPaneShortcuts);
    setJson(JSON.stringify(current, null, 2));
    setMode(next);
  }

  return <section className="search-panel" aria-label={labels.settings}>
    <form className="settings-form" onChange={() => { setSaved(false); setError(undefined); }} onSubmit={event => {
      event.preventDefault();
      setError(undefined);
      setSaved(false);
      try {
        saveSettings(mode === 'json' ? JSON.parse(json) : {
          fontSize: Number(fontSize),
          scrollback: Number(scrollback),
          theme,
          shellPath,
          language,
          terminalPaneShortcuts,
        });
        setSaved(true);
      } catch (error) {
        setError(errorMessage(error));
      }
    }}>
      <div role="group" aria-label={labels.settingsFormat}>
        <button type="button" aria-pressed={mode === 'form'} onClick={() => changeMode('form')}>{labels.form}</button>
        <button type="button" aria-pressed={mode === 'json'} onClick={() => changeMode('json')}>JSON</button>
      </div>
      {mode === 'form' ? <>
        <label>{labels.language}
          <select value={language} onChange={event => setLanguage(event.target.value as Settings['language'])}>
            <option value="en">English</option>
            <option value="ja">日本語</option>
          </select>
        </label>
        <label>{labels.fontSize}
          <input type="number" required min={terminalSettingLimits.fontSize[0]} max={terminalSettingLimits.fontSize[1]}
            value={fontSize} onChange={event => setFontSize(event.target.value)} />
        </label>
        <label>{labels.scrollback}
          <input type="number" required min={terminalSettingLimits.scrollback[0]} max={terminalSettingLimits.scrollback[1]}
            value={scrollback} onChange={event => setScrollback(event.target.value)} />
        </label>
        <label>{labels.theme}
          <select value={theme} onChange={event => setTheme(event.target.value as Settings['theme'])}>
            <option value="dark">{labels.dark}</option>
            <option value="light">{labels.light}</option>
          </select>
        </label>
        <label>{labels.shell}
          <input value={shellPath} placeholder={labels.systemDefault} onChange={event => setShellPath(event.target.value)} />
        </label>
        <label className="settings-checkbox">
          <input type="checkbox" checked={terminalPaneShortcuts} onChange={event => setTerminalPaneShortcuts(event.target.checked)} />
          <span>{labels.terminalPaneShortcuts}</span>
        </label>
      </> : <label>{labels.settingsJson}
        <textarea rows={8} spellCheck={false} value={json} onChange={event => setJson(event.target.value)} />
      </label>}
      <button className="button-primary" type="submit">{labels.saveSettings}</button>
      {error && <p role="alert">{error}</p>}
      {saved && <p role="status">{labels.saved}</p>}
    </form>
    <section className="settings-form" aria-label={labels.shortcuts}>
      <h3>{labels.shortcuts}</h3>
      <dl className="settings-shortcuts">
        {platformShortcuts(/Mac/.test(navigator.platform)).map(({ id, shortcut }) => <div key={id}>
          <dt>{labels[id]}</dt>
          <dd><kbd>{shortcut}</kbd></dd>
        </div>)}
      </dl>
    </section>
  </section>;
}
