import { listen as listenAnyTarget, type EventCallback } from '@tauri-apps/api/event';

declare global {
  interface Window {
    __TAURI__?: { core: { invoke<T>(command: string, args?: object): Promise<T> } };
  }
}

export async function invoke<T>(command: string, args?: object): Promise<T> {
  if (!window.__TAURI__) {
    throw new Error('Open the desktop app to access local files.');
  }
  return window.__TAURI__.core.invoke<T>(command, args);
}

export function errorMessage(error: unknown) {
  if (error && typeof error === 'object' && 'params' in error && typeof error.params === 'string') {
    return error.params;
  }
  if (error && typeof error === 'object' && 'code' in error) return String(error.code);
  return error instanceof Error ? error.message : String(error);
}


export { Channel } from '@tauri-apps/api/core';
export { getCurrentWebview } from '@tauri-apps/api/webview';
// listen は初期状態ですべての送り先のイベントを受け取るため、このウィンドウ宛てに絞る
export function listen<T>(event: string, handler: EventCallback<T>) {
  const label = (window as { __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } } })
    .__TAURI_INTERNALS__?.metadata?.currentWindow?.label;
  return listenAnyTarget<T>(event, handler, label ? { target: label } : undefined);
}
