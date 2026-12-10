type Channel = { id: string; title: string; text: string };

const maxChannels = 24;
const maxCharacters = 128 * 1024;

export class WorkspaceOutput {
  private channels = new Map<string, Channel>();
  private snapshot: Channel[] = [];
  private listeners = new Set<() => void>();
  private frame?: number;
  private captureViews = 0;
  private captureToken?: object;

  terminalCapture() {
    return this.captureToken;
  }

  captureTerminalOutput() {
    if (this.captureViews++ === 0) this.captureToken = {};
    return () => {
      if (--this.captureViews === 0) this.captureToken = undefined;
    };
  }

  getSnapshot = () => this.snapshot;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  append(id: string, title: string, text: string) {
    if (!text) return;
    const previous = this.channels.get(id)?.text ?? '';
    this.channels.delete(id);
    this.channels.set(id, { id, title, text: (previous + text).slice(-maxCharacters) });
    if (this.channels.size > maxChannels) {
      const oldest = [...this.channels.keys()].find(key => key !== 'system');
      if (oldest) this.channels.delete(oldest);
    }
    if (this.frame === undefined) this.frame = requestAnimationFrame(() => {
      this.frame = undefined;
      this.snapshot = [...this.channels.values()].sort((a, b) => a.title.localeCompare(b.title));
      for (const listener of this.listeners) listener();
    });
  }

  dispose() {
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.frame = undefined;
    this.channels.clear();
    this.snapshot = [];
  }
}

type EscapeState = 'text' | 'escape' | 'sequence' | 'csi' | 'string' | 'stringEscape';

export class TerminalOutputDecoder {
  private decoder = new TextDecoder();
  private state: EscapeState = 'text';
  private carriage = false;

  decode(bytes?: Uint8Array) {
    const source = this.decoder.decode(bytes, { stream: bytes !== undefined });
    let result = '';
    for (const char of source) {
      const code = char.charCodeAt(0);
      switch (this.state) {
        case 'text':
          if (this.carriage) {
            this.carriage = false;
            if (char !== '\n') result += '\n';
          }
          if (char === '\x1b') this.state = 'escape';
          else if (char === '\x9b') this.state = 'csi';
          else if (/^[\x90\x98\x9d\x9e\x9f]$/.test(char)) this.state = 'string';
          else if (char === '\r') this.carriage = true;
          else if (char === '\n' || char === '\t' || (code >= 32 && (code < 127 || code >= 160))) result += char;
          break;
        case 'escape':
          if (char === '[') this.state = 'csi';
          else if (']PX^_'.includes(char)) this.state = 'string';
          else if (code >= 32 && code <= 47) this.state = 'sequence';
          else this.state = 'text';
          break;
        case 'sequence':
          if (code >= 48 && code <= 126) this.state = 'text';
          break;
        case 'csi':
          if (code >= 64 && code <= 126) this.state = 'text';
          else if (char === '\x1b') this.state = 'escape';
          break;
        case 'string':
          if (char === '\x07' || char === '\x9c') this.state = 'text';
          else if (char === '\x1b') this.state = 'stringEscape';
          break;
        case 'stringEscape':
          this.state = char === '\\' ? 'text' : 'string';
          break;
      }
    }
    if (!bytes && this.carriage) {
      result += '\n';
      this.carriage = false;
    }
    return result;
  }
}
