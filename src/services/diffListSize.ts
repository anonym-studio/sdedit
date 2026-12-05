/** Height of the file list in the Git tab, once the user has dragged the border under it. */
export const listHeightKey = 'sdedit.diffListHeight';
export const minimumListHeight = 48;
const largestShare = 0.7;

export function clampListHeight(value: number, panelHeight: number): number {
  const maximum = Math.max(minimumListHeight, Math.floor(panelHeight * largestShare));
  return Math.max(minimumListHeight, Math.min(maximum, Math.round(value)));
}

export function parseListHeight(raw: string | null): number | undefined {
  const value = Number(raw ?? '');
  return Number.isFinite(value) && value >= minimumListHeight ? Math.round(value) : undefined;
}
