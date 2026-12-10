// 画面例外で白画面にならず復帰・エラーログ保存を行う ErrorBoundary（RL-11）
import { Component, type ErrorInfo, type ReactNode } from 'react';
import { getDisplayLanguage } from '../services/displayLanguage';
import { invoke } from '../services/tauriBridge';

type Props = { children: ReactNode };
type State = { error?: Error; logPath?: string };

export function reportClientError(source: string, error: unknown) {
  if (!window.__TAURI__) return;
  const message = error instanceof Error
    ? `${error.name}: ${error.message}\n${error.stack ?? ''}`
    : String(error);
  void invoke<string>('log_client_error', { source, message }).catch(() => undefined);
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = {};

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    if (!window.__TAURI__) return;
    const message = `${error.name}: ${error.message}\n${error.stack ?? ''}\nComponent stack:${info.componentStack ?? ''}`;
    void invoke<string>('log_client_error', { source: 'react', message })
      .then(logPath => this.setState({ logPath }))
      .catch(() => undefined);
  }

  render() {
    if (!this.state.error) return this.props.children;
    const labels = getDisplayLanguage();
    return (
      <section className="error-boundary" role="alert">
        <h1>{labels.errorBoundaryTitle}</h1>
        <p>{this.state.error.message || labels.errorBoundaryFallback}</p>
        {this.state.logPath && <p className="empty-hint">{labels.aboutLogPath}: <code>{this.state.logPath}</code></p>}
        <div className="dialog-actions">
          <button className="button-secondary" type="button" onClick={() => this.setState({ error: undefined })}>
            {labels.errorBoundaryContinue}
          </button>
          <button className="button-primary" type="button" onClick={() => window.location.reload()}>
            {labels.errorBoundaryReload}
          </button>
        </div>
      </section>
    );
  }
}
