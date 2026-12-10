import type { ILink, Terminal } from '@xterm/xterm';

type Target = { url: string } | { path: string; line: number; column: number };

const candidates = /https?:\/\/[^\s<>"'`]+|"(?:[^"\r\n]+)"(?::\d+(?::\d+)?)?|'(?:[^'\r\n]+)'(?::\d+(?::\d+)?)?|(?:[A-Za-z]:[\\/]|\\\\|\.{0,2}\/)[^\s<>"'`]+|[^\s<>"'`():]+(?:[\\/][^\s<>"'`():]+)+(?::\d+(?::\d+)?)?|[^\s<>"'`():]+\.[\w-]+:\d+(?::\d+)?/giu;

function parse(text: string): Target | undefined {
  if (/^https?:\/\//i.test(text)) return { url: text };
  const quoted = /^(['"])(.*?)\1(?::(\d+)(?::(\d+))?)?$/.exec(text);
  const pathMatch = quoted ?? /^(.*?)(?::(\d+)(?::(\d+))?)?$/.exec(text);
  const path = quoted?.[2] ?? pathMatch?.[1] ?? '';
  if (quoted && /^https?:\/\//i.test(path)) return { url: path };
  if (!/[\\/]/.test(path) && (!path.includes('.') || !(quoted || pathMatch?.[2]))) return;
  const line = Number(quoted ? quoted[3] ?? 1 : pathMatch?.[2] ?? 1);
  const column = Number(quoted ? quoted[4] ?? 1 : pathMatch?.[3] ?? 1);
  if (!Number.isSafeInteger(line) || line < 1 || !Number.isSafeInteger(column) || column < 1) return;
  return { path, line, column };
}

function trimPunctuation(text: string) {
  let value = text.replace(/[.,;!?]+$/, '');
  for (const [open, close] of [['(', ')'], ['[', ']'], ['{', '}']]) {
    while (value.endsWith(close) && value.split(close).length > value.split(open).length) {
      value = value.slice(0, -1);
    }
  }
  return value;
}

export function terminalLinkProvider(terminal: Terminal, open: (target: Target) => void) {
  return terminal.registerLinkProvider({
    provideLinks(lineNumber, callback) {
      const buffer = terminal.buffer.active;
      const row = lineNumber - 1;
      let first = row;
      let end = row;
      while (first > 0 && row - first < 8 && buffer.getLine(first)?.isWrapped) first -= 1;
      while (end - row < 8 && buffer.getLine(end + 1)?.isWrapped) end += 1;

      let content = '';
      const cells: { start: { x: number; y: number }; end: { x: number; y: number } }[] = [];
      for (let y = first; y <= end; y += 1) {
        const line = buffer.getLine(y);
        if (!line) continue;
        const last = Math.min(line.length, terminal.cols);
        for (let x = 0; x < last; x += 1) {
          const cell = line.getCell(x);
          if (!cell?.getWidth()) continue;
          const chars = cell.getChars() || ' ';
          const range = { start: { x: x + 1, y: y + 1 }, end: { x: x + cell.getWidth(), y: y + 1 } };
          content += chars;
          for (let unit = 0; unit < chars.length; unit += 1) cells.push(range);
        }
      }

      const links: ILink[] = [];
      for (const candidate of content.matchAll(candidates)) {
        const text = trimPunctuation(candidate[0]);
        const target = parse(text);
        const start = cells[candidate.index]?.start;
        const end = cells[candidate.index + text.length - 1]?.end;
        if (!target || !start || !end || start.y > lineNumber || end.y < lineNumber) continue;
        links.push({
          text, range: { start, end },
          activate(event) { if (event.metaKey || event.ctrlKey) open(target); },
        });
      }
      callback(links.length ? links : undefined);
    },
  });
}
