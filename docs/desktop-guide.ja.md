# デスクトップと連携ガイド

[简体中文](desktop-guide.md) · [English](desktop-guide.en.md) · [繁體中文](desktop-guide.zh-TW.md) · **日本語**

[ホーム](../README.ja.md) · [ローカル HTTP プロトコル](architecture.ja.md) · [コンパニオン](../firmware/esp32-p4-companion/README.ja.md)

## ウインドウとディスプレイ

設定ウインドウを閉じてもアプリは終了しません。展開したアイランドから、またはペットをダブルクリックして設定を開けます。

### 言語とアプリへのアクセス

「設定 → 一般 → 言語」で「システムに従う」（既定）、English、简体中文、繁體中文、日本語を選択します。すべてのデスクトップウインドウに即時反映され、再起動後も保持されます。対応するシステム優先言語がなければ英語になります。OS の言語設定を変更したらアプリを再起動してください。ホストが送信した原文、外部ペットパック、実機のコンパニオン UI は変更されません。

「一般 → アプリへのアクセス」で Dock とメニューバーのアイコンを個別に切り替えます。Dock を非表示にしてもアイランドとペットは動作します。メニューバーのアイコンをクリックすると設定が開きます。すべての入口とフローティングウインドウを非表示にした場合はアプリを再起動すると設定が開きます。

![一般設定](assets/ja/settings-general.png)

### 更新、アプリ内インストールと PKG による復旧

「情報とアップデート」は既定で起動後と 24 時間ごとに更新を確認します。自動インストールは行わず、自動確認をオフにしても「今すぐ確認」を利用できます。

v0.2.1 から署名付きアプリ内更新に対応します。以前の版は更新用公開鍵がないため、終了して最新の PKG または DMG を手動でインストールしてください。PKG は「アプリケーション」に直接配置します。アプリは ad-hoc 署名、PKG は Apple Installer 署名なしで、いずれも公証されていません。SHA-256 を確認し、初回起動がブロックされたら「システム設定 → プライバシーとセキュリティ → このまま開く」で該当ファイルのみ許可してください。

安定版はドラフトとプレリリースを除外します。プレビュー版は新しい安定版も対象です。「情報」に更新バッジが表示されます。「ダウンロードしてインストール」は対象バージョンをダウンロードし、署名とバージョンの紐付けを検証してアプリを置換し、再起動します。チャンネルやプロキシを変更したら再確認してください。

保留中のリクエスト、ホスト未確認の回答、ペアリングや転送、直近のホスト活動があるとインストールを待機します。ダウンロードや待機中にキャンセルできますが、置換開始後は終了しないでください。権限、通信、署名のエラー時は PKG またはリリース履歴の DMG を利用できます。

更新プロキシはシステム、手動 HTTP/HTTPS/SOCKS5/SOCKS5H、直接接続をサポートします。クエリ、マニフェスト、アプリ内ダウンロードに適用し、ブラウザからの PKG/DMG はブラウザ自身の設定を使用します。

初回起動とシステムセキュリティの項目に Gatekeeper の状態を表示します。高度な操作は既定で折りたたまれています。すべての入手元を許可すると Mac 全体に影響するため、再確認と管理者認証が必要です。新しい macOS ではシステム設定の選択肢を表示するだけの場合があります。状態を更新し、Gatekeeper を復元すれば保護を再度有効化できます。管理対象の Mac では制限される場合があります。

### ダイナミックアイランドとデスクトップペット

macOS のアイランドはメニューバー中央に配置されます。ノッチのある内蔵画面ではシステムの画面情報に合わせ、左右等幅で状態を表示します。ポインタがメニューバーに近づくと左右が縮み、ノッチの下にクリック可能な状態行を表示します。ノッチなしの画面ではカプセル全体が下に移動します。

「ダイナミックアイランド → ディスプレイ」で画面ごとのホバー/クリック展開、ノッチの位置と突出量を設定します。既定ではホバー 350 ms でプレビューを開き、ポインタが離れて 300 ms 後に閉じます。ノッチ、状態行、プレビュー内をクリックすると固定できます。詳細パネルは全画面で共用します。「表示と操作」で「外側をクリック」（既定、閉じるボタン非表示）または「閉じるボタンをクリック」を選べます。待機時に非表示にしても活動時に再表示され、ディスプレイ設定から詳細を開けます。

カプセルとノッチ下の状態行は、左右の余白をそろえた 1 行表示です。アイコンと状態を左に、進捗や件数を右に配置します。幅が足りない場合はアイコンを縮小し、表示できる場合は残りの数を `+N` で示します。

- **幅を自動調整**はノッチのない画面で使用できます。既定の幅は 144–280 pt で、最小幅と最大幅をそれぞれ 80–480 pt の範囲で設定できます。設定した中心から左右均等に広がり、内容が減ると既定で 400 ミリ秒後に縮みます（0–3000 ミリ秒）。表示切り替え時は広い方の幅を確保します。以前手動で設定した幅は自動調整を有効にするまで維持されます。
- **メニューバーから退避**では、近づいてからの待ち時間（既定 0 ミリ秒）、離れてからの待ち時間（200 ミリ秒）、片道の移動時間（240 ミリ秒）を画面ごとに調整できます。移動時間を短くすると速くなります。ノッチのない画面ではメニューバー下の間隔（既定 6 pt）も設定できます。「退避をプレビュー」を押すと選択中の画面で 1 回往復します。動きを減らす場合は移動時間が最長 140 ミリ秒になり、アニメーションをオフにすると待ち時間後に瞬時に移動します。
- サイズを自動設定に戻しても時間設定は維持されます。「この画面の時間設定をリセット」はサイズを保ったまま、縮小と退避の時間を初期値に戻します。

作業中と保留中が共存する場合、既定で 5 秒ごとに切り替わります。新規リクエストを優先し、作業中の表示でもオレンジの点で保留を通知します。詳細は保留項目を優先します。各グループのアイコンはプラットフォームごとに一つ表示します。「状態表示」で間隔と表示するアイコンを変更できます。

展開と折りたたみで大きさ、角丸、状態テキストが連続的に変化します。ノッチのある画面も折りたたみ時の下辺の角丸を維持します。「アニメーション」で軽い弾み、動きの軽減、オフを全画面共通で選べます。既定では macOS の視差効果を減らす設定に従い、低電力モードでは動きを無効にします。両設定を個別に解除できます。

![アイランド設定](assets/ja/settings-island.png)

ペットは画面間をドラッグでき、離すと移動先の使用可能領域に収まります。「デスクトップペット → 表示と動き」で表示、サイズ、動きの軽減（コンパニオンにも反映）を設定します。「文字サイズ」で吹き出し（10–20 px）と下部の状態 · プラットフォーム（8–16 px）を個別に調整でき、即時プレビューと既定値 11/8 px へのリセットが可能です。

![ペット設定](assets/ja/settings-pet.png)

### ホスト不要のプレビュー

「設定 → プレビュー」でタスク開始、64% の進捗、質問、権限、完了、失敗を試せます。「デモをリセット」はデモセッションだけを消去し、実際のタスクや保留リクエストには影響しません。

![プレビュー](assets/ja/settings-preview.png)

「連携 → 汎用 HTTP / CLI」からローカルエンドポイント、イベント URL、トークン、curl の例、Hook コマンドをコピーできます。以下は uv でランタイムファイルを読む例です。

```bash
RUNTIME="${ISLET_PET_HOME:-$HOME/.islet-pet}/runtime/ingress.json"
TOKEN=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["token"])' "$RUNTIME")
PORT=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["port"])' "$RUNTIME")
curl --noproxy 127.0.0.1 -fsS -X POST "http://127.0.0.1:$PORT/v1/events" \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"タスク完了"}}'
```

フィールドは[アーキテクチャとイベントプロトコル](architecture.ja.md)を参照してください。GET /v1/health は認証不要です。

## AI ホストとの連携（任意）

1. ソースから実行する場合、islet-hook をデスクトップバイナリの隣にビルドします。「連携」で再検出し、認証と事前チェック（設定の読み書き、形式、Hook パス、無効化、バージョン情報、最近のイベント）を確認します。バージョンは過去の記録の場合もあります。
2. ホストを選択します。既定は「通知のみ」です。回答を送る場合は対応する都度承認、回答、ツール実行前確認を選択します。既存設定は `~/.islet-pet/backups/` にバックアップします。アプリ移動後は Hook パスを更新してください。
3. ホストの Hook 管理画面でコマンドを確認し信頼してから再読み込みしてください。セッションを一度実行して再検出するとイベント受信を確認できます。すべてのイベント権限が有効とは限りません。
4. 通知のみへ戻すと回答を停止し、選択を解除するとアプリ管理の項目を削除します。いずれも対象経路の未送信リクエストをキャンセルします。Codex app-server は独立しています。

| ホスト | ユーザー設定 | 対応する操作 |
| --- | --- | --- |
| Claude Code CLI/Desktop | `~/.claude/settings.json` | `PermissionRequest`、`AskUserQuestion`。SSH はリモート側の設定が必要 |
| Codex CLI/Desktop | `~/.codex/hooks.json` | `PermissionRequest`。`/hooks` で確認。アプリは `config.toml` を読み取り専用で参照 |
| WorkBuddy Desktop | `~/.workbuddy/settings.json` | `PermissionRequest` と `updatedInput` に対応する版で承認・回答 |
| WorkBuddy Code CLI / CodeBuddy | `~/.codebuddy/settings.json` | Hook v1.16+、上記フィールドが必要 |
| Gemini CLI | `~/.gemini/settings.json` | `BeforeTool`、最終権限はホストが判断 |
| Antigravity | `~/.gemini/config/hooks.json` | `PreToolUse`、最終権限はホストが判断 |
| DeepSeek Harness | `~/.dsh/profiles/*/package.json` を読み取り専用で検出 | [Host-only ブリッジ](../integrations/deepseek-harness/README.ja.md)を有効にすると質問・承認に対応 |
| 汎用 HTTP / CLI | `/v1/interactions` | 呼び出し元が作成する質問・権限、従来の `reply.blocking` にも対応 |

ネイティブ Hook は最大 55 秒待ちます。ホストで操作を確認してから「今回のみ許可」または「拒否」を選び、質問には一問ずつ回答してください。アプリがオフラインまたは受理を拒否した場合はホストが処理します。受理後の期限切れ、キャンセル、切断、不正回答では拒否またはキャンセルとなり、自動許可しません。ホストによる Hook の早期終了後の動作はホストの仕様に従います。実行結果はホストの記録で確認してください。

### Codex CLI の読み込み確認と app-server

「Codex CLI の読み込みをテスト」は一時ディレクトリで 7 個の項目を生成し、独立した `codex app-server` と `hooks/list` を使って認識を確認します。ログインやモデルの実行は不要です。実際の設定の信頼状態と実行は `/hooks` で確認してください。

stdio 起動コマンドを指定できるクライアントでは、Codex app-server のコマンド・ファイル承認および質問の受信を有効にし、`/path/to/islet-hook --codex-app-server` などの表示コマンドを指定します。クライアントの PATH から `codex` を利用できる必要があります。プロキシ経由で起動したセッションだけが対象で、起動済みの Codex Desktop は引き継げません。

プロキシは最大 5 分待ち、リクエスト ID ごとに承認または構造化回答を返します。非公開質問、必須の人手確認、権限拡大、未対応リクエストは元のクライアントへ返します。スイッチをオフにすると未送信リクエストをキャンセルします。

### DeepSeek Harness

対象 profile に [Host-only ブリッジ](../integrations/deepseek-harness/README.ja.md)をインストールして有効にします。アプリはマニフェストを読み取り専用で検出します。再読み込み後はホスト側で確認してください。分離設定と模擬入力でテスト済みですが、実ホストのエンドツーエンド検証は未完了です。

## ソースから実行

Rust stable、Xcode Command Line Tools、Node.js 22、pnpm 10 を用意し、リポジトリのルートで実行します。

```bash
pnpm install --frozen-lockfile
cargo build -p islet-hook
pnpm --filter @islet-pet/desktop build
cargo run -p islet-pet-desktop
```

Vite 開発モード（beforeDevCommand は npm run dev）：

```bash
cd apps/desktop && ./node_modules/.bin/tauri dev
```

データは `~/.islet-pet/settings.json`（設定、Unix 0600）、`~/.islet-pet/runtime/ingress.json`（0600、ポート・トークン・PID）、`~/.islet-pet/logs/hook.log`（転送診断、トークンなし）に保存します。`target/debug/islet-pet-desktop` は前回のビルドに埋め込まれたフロントエンドを読み込みます。変更後はフロントエンドと Rust の両方を再ビルドしてください。

### macOS での分離動作確認

```bash
pnpm --filter @islet-pet/desktop build
cargo build --locked -p islet-pet-desktop -p islet-hook
node scripts/smoke-macos.mjs
```

ログイン済みの GUI セッションで実行してください。一時ディレクトリでアプリを起動し、ポートの切り替え、認証、重複排除、観測、都度承認、回答、権限解除、キャンセルを検証します。実際の Hook プログラムと模擬ホスト入力を使い、実ホストの設定は変更しません。引数でアプリと Hook のパスを指定できます。GUI がない場合は `cargo test --workspace --locked` を利用できます。

### Hook 転送の確認（実ホスト設定を変更しない）

分離環境で起動したアプリに送信する例：

```bash
printf '%s' '{"hook_event_name":"SessionStart","session_id":"manual-1","cwd":"/tmp/demo"}'   | ./target/debug/islet-hook --host claude_code
```

## ローカルパッケージング

```bash
pnpm package:macos
# アプリ内更新用の署名付きパッケージが必要な場合
TAURI_SIGNING_PRIVATE_KEY_PATH="$KEY_PATH" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$KEY_PASSWORD" pnpm package:macos
pnpm release:manifest
bash scripts/verify-macos-release.sh
```

Apple シリコン Mac で release/ に Hook 同梱の PKG、DMG、SHA-256 を生成します。アプリと Hook に ad-hoc 署名を付け、バージョンに紐付いた更新署名を生成します。検証スクリプトは DMG を読み取り専用でマウントし、PKG を展開して一時領域で署名と置換を確認します。秘密鍵はアプリの公開鍵に対応する必要があります。各タグの latest.json は独立しています。GitHub Actions の macOS ARM64 リリースはバージョンタグで手動実行し、TAURI_SIGNING_PRIVATE_KEY と TAURI_SIGNING_PRIVATE_KEY_PASSWORD を設定します。プレビュー版では該当オプションを選択してください。
