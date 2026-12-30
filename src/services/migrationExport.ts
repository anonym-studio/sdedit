// MG1: v0.2.0 へ引き継ぐ内容を、localStorage から集める。元の内容は変えない

export const migrationKeyPrefix = 'sdedit.';

export function collectAppData(storage: Pick<Storage, 'length' | 'key' | 'getItem'>) {
  const items: Record<string, string> = {};
  for (let index = 0; index < storage.length; index += 1) {
    const key = storage.key(index);
    if (!key?.startsWith(migrationKeyPrefix)) continue;
    const value = storage.getItem(key);
    if (value !== null) items[key] = value;
  }
  return items;
}
