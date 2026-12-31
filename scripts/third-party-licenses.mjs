// `cargo metadata` の出力から、依存の一覧とライセンスの本文を作る。
// 引数には、Cargo の依存ではない同梱物（Ghostty など）のライセンスのファイルを指定する。
//   cargo metadata --locked --format-version 1 --manifest-path native/Cargo.toml | node scripts/third-party-licenses.mjs
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';

const metadata = JSON.parse(readFileSync(0, 'utf8'));
const packages = metadata.packages
  .filter(found => found.source !== null)
  .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
const texts = new Map();

for (const found of packages) {
  console.log(`${found.name} ${found.version}: ${found.license ?? found.license_file ?? 'see repository'}`);
  const folder = path.dirname(found.manifest_path);
  for (const name of readdirSync(folder).filter(name => /^(licen[sc]e|copying|notice)/i.test(name)).sort()) {
    const file = path.join(folder, name);
    if (!statSync(file).isFile()) continue;
    const text = readFileSync(file, 'utf8').trim();
    const users = texts.get(text) ?? [];
    users.push(`${found.name} ${found.version}`);
    texts.set(text, users);
  }
}

for (const file of process.argv.slice(2)) {
  const text = readFileSync(file, 'utf8').trim();
  const users = texts.get(text) ?? [];
  users.push(path.basename(path.dirname(file)));
  texts.set(text, users);
}

// 同じ本文は1回だけ載せる。
for (const [text, users] of texts) {
  console.log(`\n${'='.repeat(72)}\n${users.join(', ')}\n${'='.repeat(72)}\n${text}`);
}
