import { StreamLanguage } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { detectShebangExtension, isJsoncFile } from './editorMeta';

export type LanguageOption = {
  id: string;
  label: string;
};

export const languageOptions: readonly LanguageOption[] = [
  { id: 'auto', label: 'Auto' },
  { id: 'plaintext', label: 'Plain Text' },
  { id: 'ts', label: 'TypeScript' },
  { id: 'tsx', label: 'TypeScript JSX' },
  { id: 'js', label: 'JavaScript' },
  { id: 'jsx', label: 'JavaScript JSX' },
  { id: 'json', label: 'JSON' },
  { id: 'jsonc', label: 'JSON with Comments' },
  { id: 'html', label: 'HTML' },
  { id: 'css', label: 'CSS' },
  { id: 'scss', label: 'SCSS' },
  { id: 'sass', label: 'Sass' },
  { id: 'vue', label: 'Vue' },
  { id: 'svelte', label: 'Svelte' },
  { id: 'md', label: 'Markdown' },
  { id: 'yaml', label: 'YAML' },
  { id: 'toml', label: 'TOML' },
  { id: 'py', label: 'Python' },
  { id: 'rs', label: 'Rust' },
  { id: 'go', label: 'Go' },
  { id: 'php', label: 'PHP' },
  { id: 'cs', label: 'C#' },
  { id: 'swift', label: 'Swift' },
  { id: 'kt', label: 'Kotlin' },
  { id: 'java', label: 'Java' },
  { id: 'c', label: 'C' },
  { id: 'cpp', label: 'C++' },
  { id: 'sh', label: 'Shell' },
  { id: 'sql', label: 'SQL' },
  { id: 'xml', label: 'XML' },
  { id: 'rb', label: 'Ruby' },
  { id: 'lua', label: 'Lua' },
  { id: 'ps1', label: 'PowerShell' },
  { id: 'dockerfile', label: 'Dockerfile' },
  { id: 'diff', label: 'Diff' },
  { id: 'ini', label: 'INI / Env' },
];

export async function editorLanguageById(id: string): Promise<Extension | undefined> {
  switch (id) {
    case 'plaintext':
      return undefined;
    case 'jsonc':
      return (await import('@codemirror/lang-javascript')).javascript();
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
        typescript: id === 'ts' || id === 'mts' || id === 'cts' || id === 'tsx',
        jsx: id === 'jsx' || id === 'tsx',
      });
    }
    case 'html':
    case 'htm':
    case 'vue':
    case 'svelte':
      return (await import('@codemirror/lang-html')).html();
    case 'css':
      return (await import('@codemirror/lang-css')).css();
    case 'scss':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/css')).sCSS);
    case 'sass':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/sass')).sass);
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
    case 'php':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).java);
    case 'cs':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).csharp);
    case 'kt':
    case 'kts':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/clike')).kotlin);
    case 'swift':
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/swift')).swift);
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

// LG-01 / LG-02: ファイル名・拡張子・shebang ごとの言語定義登録表（必要時のみ遅延読み込み）
export async function editorLanguage(name: string, content?: string, overrideId?: string): Promise<Extension | undefined> {
  if (overrideId && overrideId !== 'auto') {
    return editorLanguageById(overrideId);
  }
  const base = (name.toLowerCase().split(/[/\\]/).at(-1) ?? '').trim();
  if (isJsoncFile(base)) return editorLanguageById('jsonc');
  if (base === 'dockerfile' || base.startsWith('dockerfile.')) return editorLanguageById('dockerfile');
  if (base === 'makefile' || base === 'gnumakefile') return editorLanguageById('sh');
  if (base === '.env' || base.startsWith('.env.') || base === '.editorconfig') return editorLanguageById('ini');

  const extension = (base.includes('.') ? base.split('.').at(-1) : '') || detectShebangExtension(content) || '';
  return editorLanguageById(extension);
}
