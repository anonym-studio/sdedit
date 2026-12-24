// AI2: 行へのコメント。フォルダーごとに、アプリの設定と同じ場所へ保存する（プロジェクトには書かない）
import type { AgentComment } from './agentMessage';

const KEY_PREFIX = 'sdedit.comments.v1:';

function parse(raw: string | null): AgentComment[] {
  try {
    const value: unknown = JSON.parse(raw ?? '[]');
    return Array.isArray(value) ? value.filter((item): item is AgentComment =>
      item && ['id', 'relativePath', 'text', 'body'].every(key => typeof item[key] === 'string')
      && Number.isInteger(item.line) && typeof item.sent === 'boolean') : [];
  } catch {
    return [];
  }
}

/** コメントの行の内容が、付けた時と変わっているか。行番号は変えない */
export function commentMoved(comment: Pick<AgentComment, 'line' | 'text'>, content: string | undefined) {
  return content === undefined || content.split('\n')[comment.line - 1] !== comment.text;
}

export class CommentStore {
  private key: string;
  private comments: AgentComment[];
  private listeners = new Set<() => void>();

  constructor(root: string) {
    this.key = KEY_PREFIX + root;
    this.comments = parse(localStorage.getItem(this.key));
  }

  getSnapshot = () => this.comments;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  /** 保存できない場合は、変更せずに例外を投げる */
  private update(comments: AgentComment[]) {
    if (comments.length) localStorage.setItem(this.key, JSON.stringify(comments));
    else localStorage.removeItem(this.key);
    this.comments = comments;
    for (const listener of this.listeners) listener();
  }

  /** 差分の行には CRLF の `\r` が残るため、エディタの内容に合わせて除く */
  add(comment: Pick<AgentComment, 'relativePath' | 'line' | 'text' | 'body'>) {
    this.update([...this.comments, { ...comment, text: comment.text.replace(/\r$/, ''), id: crypto.randomUUID(), sent: false }]
      .sort((a, b) => a.relativePath.localeCompare(b.relativePath) || a.line - b.line));
  }

  edit(id: string, body: string) {
    this.update(this.comments.map(comment => comment.id === id ? { ...comment, body, sent: false } : comment));
  }

  markSent(ids: string[]) {
    this.update(this.comments.map(comment => ids.includes(comment.id) ? { ...comment, sent: true } : comment));
  }

  remove(id: string) {
    this.update(this.comments.filter(comment => comment.id !== id));
  }
}
