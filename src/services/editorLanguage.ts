import { StreamLanguage } from '@codemirror/language';
import type { Extension } from '@codemirror/state';

export async function editorLanguage(name: string): Promise<Extension | undefined> {
  const extension = name.toLowerCase().split('.').at(-1);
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
      return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/shell')).shell);
    default:
      return undefined;
  }
}
