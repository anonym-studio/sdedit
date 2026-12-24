// 言語サーバーの単体テスト用。届いたものを、ログのファイルに1行ずつ書く。
// ファイルの内容に含まれる指示（SLOW、CRASH）で、応答の仕方を変える
import { appendFileSync } from 'node:fs';

const log = value => appendFileSync(process.env.MOCK_LOG, JSON.stringify(value) + '\n');
const send = message => {
  const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...message }));
  process.stdout.write(`Content-Length: ${body.length}\r\n\r\n`);
  process.stdout.write(body);
};
const texts = new Map();
let asked = 1000;

function publish(uri) {
  const lines = texts.get(uri).split('\n');
  const line = lines.findIndex(text => text.includes('BAD'));
  send({ method: 'textDocument/publishDiagnostics', params: { uri, diagnostics: line < 0 ? [] : [{
    range: { start: { line, character: lines[line].indexOf('BAD') }, end: { line, character: lines[line].indexOf('BAD') + 3 } },
    severity: 1, source: 'mock', message: 'bad',
  }] } });
}

function receive({ id, method, params, result }) {
  log({ method: method ?? 'response', params: method ? params : result, pid: process.pid });
  const uri = params?.textDocument?.uri;
  switch (method) {
    case 'initialize':
      if (process.env.MOCK_FAIL) { process.stderr.write('cannot start\n'); process.exit(3); }
      if (process.env.MOCK_WAIT) break;
      send({ id, result: { capabilities: {
        hoverProvider: true, definitionProvider: true, referencesProvider: false,
        renameProvider: { prepareProvider: true }, completionProvider: { triggerCharacters: ['.'] },
      } } });
      break;
    case 'initialized':
      if (process.env.MOCK_QUICK) { send({ method: 'experimental/serverStatus', params: { quiescent: true, health: 'ok' } }); break; }
      send({ id: ++asked, method: 'workspace/configuration', params: { items: [{ section: 'rust-analyzer' }, { section: 'other' }] } });
      send({ id: ++asked, method: 'unknown/request' });
      send({ method: 'experimental/serverStatus', params: { quiescent: false, health: 'ok' } });
      setTimeout(() => send({ method: 'experimental/serverStatus', params: { quiescent: true, health: 'ok' } }), 20);
      break;
    case 'textDocument/didOpen':
      texts.set(uri, params.textDocument.text);
      publish(uri);
      break;
    case 'textDocument/didChange':
      texts.set(uri, params.contentChanges[0].text);
      if (texts.get(uri).includes('CRASH')) { process.stderr.write('crashing\n'); process.exit(9); }
      publish(uri);
      break;
    case 'textDocument/hover':
      if (!texts.get(uri).includes('SLOW')) send({ id, result: { contents: texts.get(uri), position: params.position } });
      break;
    case 'textDocument/definition':
      send({ id, result: [{ targetUri: uri, targetSelectionRange: { start: params.position, end: params.position } }] });
      break;
    case 'textDocument/rename':
      send({ id, result: { documentChanges: [{ textDocument: { uri }, edits: [{ range: {}, newText: params.newName }] },
        ...(params.newName === 'move' ? [{ kind: 'rename' }] : [])] } });
      break;
    case 'shutdown':
      if (!process.env.MOCK_HANG) send({ id, result: null });
      break;
    case 'exit':
      process.exit(0);
  }
}

let buffer = Buffer.alloc(0);
process.stdin.on('data', chunk => {
  buffer = Buffer.concat([buffer, chunk]);
  for (;;) {
    const end = buffer.indexOf('\r\n\r\n');
    if (end < 0) return;
    const length = Number(/Content-Length: (\d+)/.exec(buffer.subarray(0, end).toString())[1]);
    if (buffer.length < end + 4 + length) return;
    const body = buffer.subarray(end + 4, end + 4 + length).toString();
    buffer = buffer.subarray(end + 4 + length);
    receive(JSON.parse(body));
  }
});
process.stdin.on('end', () => { if (!process.env.MOCK_HANG) process.exit(0); });
if (process.env.MOCK_HANG) setInterval(() => {}, 1000);
