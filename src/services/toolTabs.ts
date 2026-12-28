/** ツールのタブ名の辞書キー。端末とエディタのタブ名は内容から決まるため含めない（SE5） */
const toolTabLabels = {
  terminals: 'tabTerminals',
  settings: 'tabSettings',
  search: 'tabSearch',
  diff: 'tabDiff',
  problems: 'tabProblems',
  output: 'tabOutput',
  comments: 'tabComments',
  usage: 'tabUsage',
} as const;

export function toolTabTitle(
  kind: string,
  labels: Record<(typeof toolTabLabels)[keyof typeof toolTabLabels], string>,
): string | undefined {
  return Object.hasOwn(toolTabLabels, kind) ? labels[toolTabLabels[kind as keyof typeof toolTabLabels]] : undefined;
}
