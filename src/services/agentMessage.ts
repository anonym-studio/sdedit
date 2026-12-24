// AI1〜AI3: 端末へ送る内容の書式と、送ってよいかの判定
import { hasTerminalInputControls } from './terminalPaste';

export type AgentComment = {
  id: string;
  relativePath: string;
  line: number;
  /** コメントを付けた時の行の内容。位置のずれを見つけるために使う */
  text: string;
  body: string;
  sent: boolean;
};

export type SendRequest = { text: string; /** 端末の出力は、秘密情報を含む可能性が高い */ fromTerminal?: boolean; /** 送ったコメント */ comments?: string[] };

/** 内容に含まれるバッククォートより長い囲みを使い、囲みが途中で終わらないようにする */
function fenced(text: string) {
  const longest = Math.max(2, ...Array.from(text.matchAll(/`+/g), match => match[0].length));
  const fence = '`'.repeat(longest + 1);
  return `${fence}\n${text.replace(/\n+$/, '')}\n${fence}`;
}

export function formatSelection(relativePath: string, fromLine: number, toLine: number, text: string) {
  return `${relativePath}:${fromLine}${toLine > fromLine ? `-${toLine}` : ''}\n\n${fenced(text)}\n`;
}

export function formatProblems(problems: { relativePath: string; line: number; column: number; severity: string; message: string }[]) {
  return problems.map(({ relativePath, line, column, severity, message }) =>
    `${relativePath}:${line}:${column} ${severity}: ${message.replaceAll('\n', '\n  ')}`).join('\n') + '\n';
}

/** 端末の選択範囲。画面の幅を埋める行末の空白は除く */
export function formatTerminalOutput(title: string, text: string) {
  return `${title}\n\n${fenced(text.replace(/[ \t\u00a0]+$/gm, ''))}\n`;
}

export function formatComments(comments: Pick<AgentComment, 'relativePath' | 'line' | 'text' | 'body'>[]) {
  return comments.map(({ relativePath, line, text, body }) =>
    `${relativePath}:${line}\n${text.trim() ? `> ${text.trim()}\n` : ''}\n${body.trim()}\n`).join('\n');
}

export type SendProblem = 'empty' | 'control' | 'ended' | 'multiline';

/** 端末が括弧付き貼り付けを受け付けない場合、改行は実行（Enter）として扱われるため送らない */
export function checkSend(text: string, terminal: { bracketedPaste: boolean } | undefined): SendProblem | undefined {
  if (!text.trim()) return 'empty';
  if (hasTerminalInputControls(text)) return 'control';
  if (!terminal) return 'ended';
  if (/[\r\n]/.test(text.trimEnd()) && !terminal.bracketedPaste) return 'multiline';
  return undefined;
}

type TerminalInput = { panelId: string; bracketedPaste(): boolean; paste(text: string): void };

// このウィンドウで動いている端末。ほかのウィンドウの端末は含まれない
const terminals = new Map<string, TerminalInput>();
let lastSent: string | undefined;

export function registerTerminalInput(sessionId: string, input: TerminalInput) {
  terminals.set(sessionId, input);
  return () => { terminals.delete(sessionId); };
}

/** 送り先の候補。最後に送った端末を先頭にする */
export function sendTargets() {
  return [...terminals].map(([sessionId, { panelId }]) => ({ sessionId, panelId }))
    .sort((a, b) => Number(b.sessionId === lastSent) - Number(a.sessionId === lastSent));
}

export function sendProblem(sessionId: string, text: string) {
  const terminal = terminals.get(sessionId);
  return checkSend(text, terminal && { bracketedPaste: terminal.bracketedPaste() });
}

/** 確認の画面からだけ呼ぶ。末尾の改行を除き、Enter は送らない */
export function sendToTerminal(sessionId: string, text: string): SendProblem | undefined {
  const problem = sendProblem(sessionId, text);
  if (problem) return problem;
  terminals.get(sessionId)!.paste(text.trimEnd());
  lastSent = sessionId;
  return undefined;
}

export const sendRequestEvent = 'sdedit:send-to-terminal';
export function requestSend(request: SendRequest) {
  window.dispatchEvent(new CustomEvent<SendRequest>(sendRequestEvent, { detail: request }));
}
