// PV-04（MD1）: Markdown プレビューの HTML は、解析した後、表示に使う要素と属性だけを残す。
// 画面ではアプリのコマンドを呼べるため、除去の前に描画へ渡さない
import rehypeRaw from 'rehype-raw';
import rehypeSanitize, { defaultSchema, type Options as Schema } from 'rehype-sanitize';
import rehypeSlug from 'rehype-slug';
import type { PluggableList } from 'unified';

const idPrefix = 'md-';
const removedTags = new Set(['picture', 'source']);
/** 中の文章も残さない要素。ほかの許可しない要素は、タグだけを除く */
const strippedTags = ['script', 'style', 'iframe', 'object', 'svg', 'math', 'template', 'noscript', 'textarea', 'select', 'button'];

type Node = { type: string; tagName?: string; properties?: Record<string, unknown>; children?: Node[] };

/** 入力欄はタスク一覧のチェックだけを残す。除去の処理は、ほかの入力欄もチェックに変えるため、先に除く */
function removeInputs() {
  const prune = (node: Node) => {
    if (!node.children) return;
    node.children = node.children.filter(child => child.tagName !== 'input' || child.properties?.type === 'checkbox');
    node.children.forEach(prune);
  };
  return prune;
}

const schema: Schema = {
  ...defaultSchema,
  clobberPrefix: idPrefix,
  strip: strippedTags,
  tagNames: defaultSchema.tagNames?.filter(tag => !removedTags.has(tag)),
  attributes: {
    ...defaultSchema.attributes,
    '*': ['align', 'alt', 'colSpan', 'dir', 'height', 'id', 'lang', 'open', 'rowSpan', 'start', 'title', 'width'],
    img: ['src'],
    input: [...(defaultSchema.attributes?.input ?? []), 'checked'],
  },
  protocols: { href: ['http', 'https'], src: ['http', 'https'] },
};

export const headingIdPrefix = idPrefix;

export const markdownRehypePlugins: PluggableList = [
  rehypeRaw,
  removeInputs,
  [rehypeSanitize, schema],
  [rehypeSlug, { prefix: idPrefix }],
];
