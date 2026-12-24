# macOS の署名と公証（リリース）

リリース用ワークフロー（[release.yml](../../.github/workflows/release.yml)）の `sign-macos` ジョブが、macOS のアプリを Developer ID で署名し、Apple の公証を受けてから公開します。ローカルのビルドは [README](../README_JA.md#ソースからのビルドと開発) を参照してください。

**このリポジトリの状態（2026-11-28）:** 2章の設定は完了し、`v0.1.1`（Run `46141711971`）で Developer ID 署名・公証済みの初回リリースを公開しました。通常のリリースでは 4章の操作だけが必要です。2章は、鍵の入れ替えや別のリポジトリで設定する場合に使います。

## 1. 仕組み

| ジョブ | 内容 | 署名の鍵 |
| --- | --- | --- |
| `build` | 3 OS の検証とビルド。macOS はアドホック署名の成果物 `unsigned-macos` を作る | 使わない |
| `sign-macos` | [sign-macos.sh](../../scripts/sign-macos.sh) で署名、公証、ステープルを行う。npm と cargo の依存コードは実行しない | Environment `release-signing` の承認後に使う |
| `publish` | 署名済みの成果物を公開する。`unsigned-macos` は公開しない | 使わない |

シークレットが足りない、署名できない、公証が通らない場合は、`sign-macos` が失敗し、リリースは公開されません。

## 2. 初回の設定

リポジトリの管理者が一度だけ行います。**ワークフローを `main` にマージする前に Environment を作成してください。** 先に実行すると、保護のない同名の Environment が作られます。

### 2.1 Environment の作成

GitHub の `Settings → Environments` で `release-signing` を作成し、次を設定します。

- `Required reviewers`: 承認者を指定する
- `Deployment branches and tags`: `Selected branches and tags` にして、ブランチ `main` とタグ `v*` を追加する

`gh` で作成する場合は、次を実行します。実行した利用者が承認者になります。

```sh
repo=anonym-studio/sdedit
user_id=$(gh api user -q .id)
printf '{"reviewers":[{"type":"User","id":%s}],"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' "$user_id" |
  gh api -X PUT "repos/$repo/environments/release-signing" --input -
gh api -X POST "repos/$repo/environments/release-signing/deployment-branch-policies" -f name=main -f type=branch
gh api -X POST "repos/$repo/environments/release-signing/deployment-branch-policies" -f name='v*' -f type=tag
```

### 2.2 証明書の書き出し

1. 「キーチェーンアクセス」で「自分の証明書」を開く。
2. `Developer ID Application` の証明書（秘密鍵を含む）だけを選び、`.p12` 形式で書き出す。
3. 他で使っていないパスワードを設定する。
4. 書き出し先はリポジトリの外にする。

証明書が「証明書」にはあるのに「自分の証明書」に出ない場合は、証明書と秘密鍵が別のキーチェーンにある可能性があります。証明書がシステムキーチェーン、秘密鍵がログインキーチェーンにあるときは、次で証明書をログインキーチェーンにも追加し、キーチェーンアクセスを開き直します。

```sh
tmp=$(mktemp -d)
security find-certificate -c "Developer ID Application" -p /Library/Keychains/System.keychain > "$tmp/developer-id.pem"
security add-certificates -k ~/Library/Keychains/login.keychain-db "$tmp/developer-id.pem"
rm -rf "$tmp"
```

### 2.3 シークレットの登録

Environment のシークレットとして登録します。リポジトリ全体のシークレットにはしません。

| 名前 | 内容 |
| --- | --- |
| `APPLE_CERTIFICATE` | `.p12` を base64 にした文字列 |
| `APPLE_CERTIFICATE_PASSWORD` | `.p12` のパスワード |
| `APPLE_SIGNING_IDENTITY` | 証明書の名前（`Developer ID Application: …`）または SHA-1 |
| `APPLE_API_KEY` | App Store Connect API のキー ID |
| `APPLE_API_ISSUER` | 同じキーの Issuer ID |
| `APPLE_API_KEY_P8` | API キーのファイル（`.p8`）の内容 |

値がシェルの履歴に残らないように、標準入力で渡します。自分の端末で実行してください。

`gh secret set` は、空の入力でも登録に成功します。名前の一覧では空かどうか分からないため、次の関数で空の値とないファイルを除きます。

```sh
source <署名用の環境変数ファイル>
export GH_REPO=anonym-studio/sdedit
set_secret() { gh secret set "$1" -e release-signing; }
set_value() { if [ -n "$2" ]; then printf '%s' "$2" | set_secret "$1"; else echo "$1: 値が空のため登録しません"; fi; }
set_file() { if [ -s "$2" ]; then set_secret "$1" < "$2"; else echo "$1: ファイルがないため登録しません"; fi; }

set_value APPLE_SIGNING_IDENTITY "$APPLE_SIGNING_IDENTITY"
set_value APPLE_API_KEY "$APPLE_API_KEY"
set_value APPLE_API_ISSUER "$APPLE_API_ISSUER"
set_file APPLE_API_KEY_P8 "$APPLE_API_KEY_PATH"
```

次に `.p12` を指定します。`p12=` と入力した後にファイルを端末へドラッグすると、パスが正確に入ります。確認のコマンドはパスワードの入力を求め、`1`（証明書が1つ）を表示します。

```sh
p12=<書き出した.p12>
/usr/bin/openssl pkcs12 -in "$p12" -nokeys | grep -c 'BEGIN CERTIFICATE'
```

```sh
[ -s "$p12" ] && base64 -i "$p12" | set_secret APPLE_CERTIFICATE
```

最後にパスワードを登録します。入力を求められるので、このコマンドは単独で実行します。

```sh
set_secret APPLE_CERTIFICATE_PASSWORD
```

```sh
gh secret list -e release-signing   # 名前だけが表示される
```

登録後、`dry_run` が成功したら、書き出した `.p12` は削除するか、安全な場所に保管します。

## 3. 公開せずに確認する

`dry_run` を指定すると、ビルドと署名だけを行い、タグとリリースは作りません。

```sh
gh workflow run release.yml --repo anonym-studio/sdedit --ref main -f dry_run=true
```

1. 実行画面で `release-signing` を承認する。
2. 成功後、成果物 `release-macos-arm64` を取得して展開する。
3. `spctl --assess --type execute -vv sdedit.app` が `accepted` と `source=Notarized Developer ID` を表示することを確認する。
4. 別の Mac でダウンロードして起動し、端末が動くことを確認する。

## 4. リリース時の操作

Environment `release-signing` は `main` ブランチと `v*` タグのみ許可しているため、PR に `release` ラベルを付けてマージする経路（`pull_request` イベントは PR 元ブランチの ref で実行される）では `sign-macos` ジョブがブランチ制限で拒否されます。

公開の前後には [版の更新の確認](git_workflow.md#版の更新の確認) の項目を更新します。

署名付きリリースは、変更を `main` へマージした後に **`main` ブランチで `release.yml` を手動実行（`workflow_dispatch`）** して行います。

```sh
gh workflow run release.yml --repo anonym-studio/sdedit --ref main -f bump=patch -f dry_run=false
```

ビルドの後に承認待ちになるので、対象のコミットとワークフローの変更内容を確認してから `release-signing` を承認します。

## 5. 鍵の管理

- 証明書の期限が切れた、または作り直した場合は、`APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_SIGNING_IDENTITY` を更新する。
- 鍵の漏えいが疑われる場合は、Apple Developer と App Store Connect で証明書と API キーを失効させ、シークレットを入れ替える。
- `release.yml` と `sign-macos.sh` の変更は、署名の鍵を扱う変更としてレビューする。
