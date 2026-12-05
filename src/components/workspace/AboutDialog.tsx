// アプリのバージョン・実行環境・エラーログ保存先を表示するダイアログ（RL-08, RL-11）
import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { errorMessage, invoke } from '../../services/tauriBridge';

type AppInfo = {
  version: string;
  os: string;
  arch: string;
  logPath: string;
};

export function AboutDialog({ onClose }: { onClose(): void }) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [info, setInfo] = useState<AppInfo>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    dialog.current?.showModal();
    if (!window.__TAURI__) {
      setInfo({ version: 'dev (browser)', os: navigator.platform, arch: '-', logPath: '-' });
      return;
    }
    void invoke<AppInfo>('get_app_info').then(setInfo, err => setError(errorMessage(err)));
  }, []);

  return (
    <dialog
      className="workspace-dialog"
      ref={dialog}
      aria-label={labels.about}
      onCancel={event => { event.preventDefault(); onClose(); }}
    >
      <h2 style={{ margin: '0 0 10px', fontSize: '15px' }}>sdedit</h2>
      {error && <p role="alert">{error}</p>}
      {info && (
        <>
          <dl className="about-info">
            <div><dt>{labels.aboutVersion}</dt><dd>{info.version}</dd></div>
            <div><dt>{labels.aboutLicense}</dt><dd>MIT License</dd></div>
            <div><dt>{labels.aboutPlatform}</dt><dd>{info.os} ({info.arch})</dd></div>
            <div><dt>{labels.aboutLogPath}</dt><dd><code>{info.logPath}</code></dd></div>
          </dl>
          <details className="about-licenses">
            <summary>{labels.thirdPartyLicenses}</summary>
            <ul>
              <li>Tauri v2 (MIT / Apache-2.0)</li>
              <li>React &amp; React DOM (MIT)</li>
              <li>CodeMirror 6 &amp; Lezer (MIT)</li>
              <li>xterm.js (MIT)</li>
              <li>Dockview (MIT)</li>
              <li>react-markdown, remark-gfm, rehype-raw, rehype-sanitize, rehype-slug (MIT)</li>
              <li>Lucide Icons (ISC)</li>
              <li>portable-pty / ignore / notify / trash (MIT / Apache-2.0)</li>
            </ul>
          </details>
        </>
      )}
      <div className="dialog-actions">
        <button className="button-primary" type="button" onClick={onClose}>{labels.close}</button>
      </div>
    </dialog>
  );
}
