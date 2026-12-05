// アプリのバージョン・実行環境・エラーログ保存先を表示するダイアログ（RL-08, RL-11）
import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';
import appIcon from '../../assets/app-icon-128.png';
import { copyText } from './ContextMenu';

const repository = 'https://github.com/anonym-studio/sdedit';

type AppInfo = {
  version: string;
  debug: boolean;
  os: string;
  arch: string;
  logPath: string;
};

export function AboutDialog({ onClose }: { onClose(): void }) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<AppInfo>();
  const [error, setError] = useState<string>();
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    dialog.current?.showModal();
    if (!window.__TAURI__) {
      setInfo({ version: 'dev (browser)', debug: true, os: navigator.platform, arch: '-', logPath: '-' });
      return;
    }
    void invoke<AppInfo>('get_app_info').then(setInfo, err => setError(errorMessage(err)));
  }, []);

  function copyInfo(value: AppInfo) {
    const build = value.debug ? ` (${labels.aboutDebugBuild})` : '';
    void copyText(`sdedit ${value.version}${build}\n${value.os} (${value.arch})`)
      .then(() => setCopied(true), err => setError(errorMessage(err)));
  }

  return (
    <dialog
      className="workspace-dialog about-dialog"
      ref={dialog}
      aria-label={labels.about}
      onCancel={event => { event.preventDefault(); onClose(); }}
    >
      <header className="about-header">
        <img src={appIcon} alt="" width={64} height={64} draggable={false} />
        <h2>sdedit</h2>
        {info && (
          <p className="about-version">
            <span>{labels.aboutVersion} {info.version}</span>
            {info.debug && <span className="about-build">{labels.aboutDebugBuild}</span>}
          </p>
        )}
        <p className="about-tagline">{labels.aboutTagline}</p>
      </header>
      {error && <p role="alert">{error}</p>}
      {info && (
        <>
          <dl className="about-info">
            <div><dt>{labels.aboutPlatform}</dt><dd>{info.os} ({info.arch})</dd></div>
            <div><dt>{labels.aboutLicense}</dt><dd>MIT License</dd></div>
            <div><dt>{labels.aboutRepository}</dt><dd className="about-selectable">{repository}</dd></div>
            <div>
              <dt>{labels.aboutLogPath}</dt>
              <dd>
                <code className="about-selectable">{info.logPath}</code>
                {window.__TAURI__ && (
                  <button className="button-secondary" type="button" onClick={() => void invoke('reveal_error_log').catch(err => setError(errorMessage(err)))}>{labels.aboutShowLog}</button>
                )}
              </dd>
            </div>
          </dl>
          <details className="about-licenses">
            <summary>{labels.thirdPartyLicenses}</summary>
            <ul>
              <li>Tauri v2 (MIT / Apache-2.0)</li>
              <li>React &amp; React DOM (MIT)</li>
              <li>CodeMirror 6 &amp; Lezer (MIT)</li>
              <li>xterm.js (MIT)</li>
              <li>Dockview (MIT)</li>
              <li>Color schemes (MIT): Catppuccin © 2021 Catppuccin; One Dark © 2016 GitHub Inc.; Everforest © 2019 and Gruvbox Material © 2020 sainnhe; Solarized © 2011 Ethan Schoonover; Rosé Pine © mvllow; Nord © 2016-present Sven Greb</li>
              <li>react-markdown, remark-gfm, rehype-raw, rehype-sanitize, rehype-slug (MIT)</li>
              <li>Lucide Icons (ISC)</li>
              <li>portable-pty / ignore / notify / trash (MIT / Apache-2.0)</li>
            </ul>
          </details>
        </>
      )}
      <div className="dialog-actions">
        {info && <button className="button-secondary about-copy" type="button" onClick={() => copyInfo(info)}>{copied ? labels.aboutCopied : labels.aboutCopyInfo}</button>}
        <button className="button-primary" type="button" onClick={onClose}>{labels.close}</button>
      </div>
    </dialog>
  );
}
