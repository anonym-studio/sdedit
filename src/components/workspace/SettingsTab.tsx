import { useState } from 'react';
import { getSettings, saveSettings, terminalSettingLimits, type Settings } from '../../services/settings';
import { errorMessage } from '../../services/tauriBridge';

export function SettingsTab() {
  const initial = getSettings();
  const [fontSize, setFontSize] = useState(String(initial.fontSize));
  const [scrollback, setScrollback] = useState(String(initial.scrollback));
  const [theme, setTheme] = useState(initial.theme);
  const [shellPath, setShellPath] = useState(initial.shellPath);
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
    setJson(JSON.stringify(current, null, 2));
    setMode(next);
  }

  return <section className="search-panel" aria-label="Settings">
    <form className="settings-form" onChange={() => { setSaved(false); setError(undefined); }} onSubmit={event => {
      event.preventDefault();
      setError(undefined);
      setSaved(false);
      try {
        saveSettings(mode === 'json' ? JSON.parse(json) : { fontSize: Number(fontSize), scrollback: Number(scrollback), theme, shellPath });
        setSaved(true);
      } catch (error) {
        setError(errorMessage(error));
      }
    }}>
      <div role="group" aria-label="Settings format">
        <button type="button" aria-pressed={mode === 'form'} onClick={() => changeMode('form')}>Form</button>
        <button type="button" aria-pressed={mode === 'json'} onClick={() => changeMode('json')}>JSON</button>
      </div>
      {mode === 'form' ? <>
        <label>Terminal font size
          <input type="number" required min={terminalSettingLimits.fontSize[0]} max={terminalSettingLimits.fontSize[1]}
            value={fontSize} onChange={event => setFontSize(event.target.value)} />
        </label>
        <label>Terminal scrollback lines
          <input type="number" required min={terminalSettingLimits.scrollback[0]} max={terminalSettingLimits.scrollback[1]}
            value={scrollback} onChange={event => setScrollback(event.target.value)} />
        </label>
        <label>Terminal theme
          <select value={theme} onChange={event => setTheme(event.target.value as Settings['theme'])}>
            <option value="dark">Dark</option>
            <option value="light">Light</option>
          </select>
        </label>
        <label>Shell executable for new terminals
          <input value={shellPath} placeholder="System default" onChange={event => setShellPath(event.target.value)} />
        </label>
      </> : <label>Settings JSON
        <textarea rows={8} spellCheck={false} value={json} onChange={event => setJson(event.target.value)} />
      </label>}
      <button className="button-primary" type="submit">Save Settings</button>
      {error && <p role="alert">{error}</p>}
      {saved && <p role="status">Settings saved.</p>}
    </form>
  </section>;
}
