import { StreamLanguage } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { detectShebangExtension, isJsoncFile } from './editorMeta';

// LG-01: ファイル名・拡張子・shebang ごとの言語定義登録表（必要時のみ遅延読み込み）
export async function editorLanguage(name: string, content?: string): Promise<Extension | undefined> {
  const base = (name.toLowerCase().split(/[/\\]/).at(-1) ?? '').trim();
  if (isJsoncFile(base)) {
    // コメント・末尾カンマを含む JSONC は JavaScript トークナイザでハイライトする（B5）
    const { javascript } = await import('@codemirror/lang-javascript');
    return javascript();
  }
  if (base === 'dockerfile' || base.startsWith('dockerfile.')) {
    return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/dockerfile')).dockerFile);
  }
  if (base === 'makefile' || base === 'gnumakefile') {
    return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/shell')).shell);
  }
  if (base === '.env' || base.startsWith('.env.') || base === '.editorconfig') {
    return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/properties')).properties);
  }

  const extension = (base.includes('.') ? base.split('.').at(-1) : '') || detectShebangExtension(content) || '';
  switch (extension) {
    case 'js':
    case 'mjs':
    case 'cjs':
    case 'jsx':
    case 'ts':
    case 'mts':
    case 'cts':
    case 'tsx': {
      const { javascript } = await import('@codemirror/lang-javascript');
      return javascript({
        typescript: extension === 'ts' || extension === 'mts' || extension === 'cts' || extension === 'tsx',
        jsx: extension === 'jsx' || extension === 'tsx',
      });
    }
    case 'html':
    case 'htm':
      return (await import('@codemirror/lang-html')).html();
    case 'css':
      return (await import('@codemirror/lang-css')).css();
    case 'json':
      return (await import('@codemirror/lang-json')).json();
    case 'yaml':
    case 'yml':
      return (await import('@codemirror/lang-yaml')).yaml();
    case 'toml':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/toml')).toml);
    case 'md':
    case 'markdown':
      return (await import('@codemirror/lang-markdown')).markdown();
    case 'py':
    case 'pyw':
      return (await import('@codemirror/lang-python')).python();
    case 'rs':
      return (await import('@codemirror/lang-rust')).rust();
    case 'go':
      return (await import('@codemirror/lang-go')).go();
    case 'sh':
    case 'bash':
    case 'zsh':
    case 'bashrc':
    case 'zshrc':
    case 'mk':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/shell')).shell);
    case 'dockerfile':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/dockerfile')).dockerFile);
    case 'c':
    case 'h':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).c);
    case 'cc':
    case 'cpp':
    case 'cxx':
    case 'hpp':
    case 'hh':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).cpp);
    case 'java':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).java);
    case 'sql':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/sql')).standardSQL);
    case 'xml':
    case 'svg':
    case 'plist':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/xml')).xml);
    case 'diff':
    case 'patch':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/diff')).diff);
    case 'ini':
    case 'cfg':
    case 'conf':
    case 'properties':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/properties')).properties);
    case 'ps1':
    case 'psm1':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/powershell')).powerShell);
    case 'rb':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/ruby')).ruby);
    case 'lua':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/lua')).lua);
    default:
      return undefined;
  }
}
