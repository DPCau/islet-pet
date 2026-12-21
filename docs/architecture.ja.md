# アーキテクチャとイベントプロトコル

[简体中文](architecture.md) · [English](architecture.en.md) · [繁體中文](architecture.zh-TW.md) · **日本語**

現行ソースとローカル HTTP API の仕様です。インストールとリリースの互換性は [README](../README.ja.md) を参照してください。

## 構成とデータフロー

```text
ホスト Hook / Codex プロキシ ──┐
DeepSeek Harness プラグイン ───┼→ ローカル HTTP → セッション状態 / リクエスト → Tauri スナップショット → アイランド / ペット
汎用 HTTP クライアント ─────────┘
```

- `apps/desktop`：Tauri 2、Rust、React でアイランド、ペット、設定の各ウインドウを提供します。
- `crates/islet-core`：正規化イベント、セッション状態、構造化リクエストを定義します。キーは (host, sessionId)。セッション、最近のイベント、リクエストはメモリ上にあります。
- `crates/islet-hosts`：ホストを検出し、ユーザーの選択に従いアプリ管理の Hook を追加・削除します。ホストがなくても起動します。[連携ガイド](desktop-guide.ja.md)を参照してください。
- `crates/islet-hook`：既定で /v1/events?source=hook に状態を送り、失敗時はローカル診断を記録して静かに終了します。通常イベントはプロンプト、質問本文、モデル出力、ツール引数・結果を含みません。--interact で対応する構造化リクエストを個別に有効化し、--codex-app-server で任意の stdio JSON-RPC プロキシを提供します。
- `integrations/deepseek-harness`：任意の Host-only Cordis プラグイン。認証付きローカル HTTP に構造化質問・権限リクエストを送り、状態イベントにはユーザーテキストやモデル出力、ツール引数・結果を含めません。[プラグイン説明](../integrations/deepseek-harness/README.ja.md)を参照。

ウインドウは Rust からスナップショットを取得し、islet://snapshot を購読し、必要に応じてポーリングします。アプリ生成のテキストはデスクトップ言語に従い、ホスト原文とプロトコル値は保持します。

## ローカル HTTP API

127.0.0.1 のみで待ち受けます。既定ポート 47321 が使用中なら続く 19 ポートを試します。実際のポートと起動ごとに生成されるトークンは `~/.islet-pet/runtime/ingress.json`（Unix 0600）に保存します。ISLET_PET_HOME でデータディレクトリを変更できます。

| API | 用途 | 認証 |
| --- | --- | --- |
| `GET /v1/health` | アプリとプロトコルのバージョン | 不要 |
| `GET /v1/hook-check` | islet-hook --probe で認証・バージョンを確認 | Bearer token |
| `POST /v1/events` | 正規化イベントを送信 | Bearer token |
| `GET /v1/snapshot` | セッション、保留イベント、リクエストの取得 | Bearer token |
| `POST /v1/reply` | {"eventId":"…","answer":…} で回答 | Bearer token |
| `POST /v1/interactions` | 質問・権限リクエストの作成（冪等性は後述） | Bearer token |
| `GET /v1/interactions/{id}` | 回答を含まないリクエスト情報を取得 | Bearer token |
| `GET /v1/interactions/{id}/wait` | pending からの遷移または waitMs 経過まで待機 | Bearer token |
| `POST /v1/interactions/{id}/answer` | 回答または今回のみの権限決定 | Bearer token |
| `POST /v1/interactions/{id}/cancel` | キャンセル可能なリクエストを取り消す | Bearer token |
| `POST /v1/interactions/{id}/ack` | ホストが回答の受信・未達を確認 | Bearer token |

JSON 送信には `Content-Type: application/json`、認証には `Authorization: Bearer <token>` を指定します。

### イベント形式

```json
{"v":1,"id":"demo-completed-1","host":"generic","surface":"cli","sessionId":"demo","kind":"turn.completed","payload":{"message":"タスク完了"}}
```

| フィールド | 意味 |
| --- | --- |
| kind | 必須、下記のドット区切りイベント名 |
| v | プロトコル 1、省略または 0 は現行版 |
| id | 任意の冪等キー、省略時は自動生成 |
| ts | Unix ミリ秒。10^12 未満の正値は秒と解釈、省略時は受信時刻 |
| host | claude_code、codex、workbuddy、workbuddy_cli、antigravity、gemini、dsh、generic（既定） |
| surface | cli（既定）、desktop、ide |
| sessionId | セッション ID、省略時は `<host>-default` |
| title、cwd | 任意のタイトルと作業ディレクトリ |
| payload | イベント固有の任意データ |
| reply | 任意の blocking と timeoutMs |

イベント名：`session.started`、`session.ended`、`prompt.submitted`、`activity.started`、`activity.finished`、`permission.requested`、`question.requested`、`progress.updated`、`turn.completed`、`turn.failed`、`turn.cancelled`、`notice`、`heartbeat`。

POST /v1/events は単一オブジェクトまたは最大 64 件の配列を受け付け、本文上限は 2 MiB。全件の検証に成功してから入力順に適用します。不正フィールドは 422、成功は 202 と results を返し、通常は accepted、重複 ID は duplicate です。

### ホストの事前チェックと都度操作

「連携」が設定の形式、書き込み権限、管理項目、無効化、バージョン情報を読み取り、ローカル Hook で認証付き API を検査します。Codex CLI テストは一時 HOME と CODEX_HOME で initialize、hooks/list を実行し、実設定・ログイン・信頼情報をコピーしません。hooks.state はヒントであり実際の信頼はホストが判断します。

ネイティブ Hook は source=hook、Codex プロキシは source=codex-app-server を指定します。作成と /wait に同じ source が必要で、すべて Bearer 認証必須です。受理前と送信前に経路の有効化を確認します。設定で無効にするとそのホスト・経路の未送達のみ取り消します。汎用クライアントと DSH は source を省略します。

| 入力 | 出力・制約 |
| --- | --- |
| Claude Code、WorkBuddy、CodeBuddy の PreToolUse / AskUserQuestion | hookSpecificOutput.updatedInput は質問原文を保持。answers のキーは質問原文、複数ラベルはカンマ区切り。完全で有効な回答のみ permissionDecision: allow を付加可能 |
| 上記ホストと Codex の PermissionRequest | hookSpecificOutput.decision.behavior は allow または deny。権限規則は保存しない |
| Gemini CLI BeforeTool、Antigravity PreToolUse | decision: allow は通常チェック継続、deny は拒否。質問ツールはホストに委ねる |
| Codex item/commandExecution/requestApproval、item/fileChange/requestApproval | RPC ID ごとに accept または decline、キャンセル時 cancel |
| Codex item/tool/requestUserInput | 質問 ID ごとに answers、非公開質問は元クライアントへ、キャンセル時 RPC エラー |

ネイティブ Hook の待機上限は 55 秒、実行タイムアウトは 65 秒（Gemini CLI は 65000 ms）。プロキシは最大 5 分、32 件同時処理し、serverRequest/resolved と turn/completed で対応する待機を解除します。受理後に失敗しても別の回答者に戻しません。各問に明示回答が必要です。送達確認はホスト経路への書き込みを示し、実行結果ではありません。ホストによるプロセス終了後の動作はホストが決めます。

### ブロッキング回答

汎用 HTTP の question.requested、permission.requested で `"reply":{"blocking":true,"timeoutMs":120000}` を指定できます。回答後に同じバッチの後続イベントを処理します。アプリまたは /v1/reply から回答されると status: answered と answer を返します。既定 120 秒、範囲 1–600 秒。回答なしは timeout です。ネイティブ権限とは独立した互換 API で、DSH などは次の構造化 API を利用します。

## 構造化された質問と今回のみの権限

明示的に回答を待つホスト向けです。アイランドで保留項目と選択を記録してポーリングで返します。ツール実行や権限の記憶はしません。

質問の例：

```json
{
  "id": "islet-7d1d9b6d-2c2f-4f6e-9c8e-6a8d1e2f3a4b",
  "host": "dsh",
  "sessionId": "session-123",
  "kind": "question",
  "questions": [
    {
      "id": "package-manager",
      "header": "パッケージマネージャー",
      "question": "どれを使いますか？",
      "options": [{"label": "npm"}, {"label": "pnpm"}],
      "multiSelect": false,
      "allowOther": true
    }
  ],
  "expiresInMs": 1800000
}
```

権限リクエストは `"kind":"permission"` と `"permission":{"toolName":"bash","reason":"テストを実行"}` を使い、questions は含めません。id 省略時は生成されます。作成成功は 202 {ok:true,interaction}、同じ id・内容は 200、内容違いは 409。expiresInMs は既定 30 分、範囲 1 秒–1 時間。質問本文と選択肢ラベルは空白も切り詰めも変更しません。他の表示フィールドはトリムと長さ制限を行います。質問 ID とラベルは一意で、数、本文、自由入力に制限があります。事前に検証してください。

状態：pending、answered、confirmed、cancelled、expired、failed。

- 新規は pending、ユーザー送信で answered、/ack の delivered:true で confirmed、false で failed。confirmed はホストが受信したことだけを示します。
- pending または answered は cancelled / expired へ遷移できます。終端状態は約 15 秒保持します。
- GET /v1/interactions/{id}/wait?waitMs=… は既定 0、最大 25000。pending を離れると {ok:true,id,status,answer?}、タイムアウトなら pending。**スキップや空回答として扱わないでください**。answer は answered のみ。解決まで繰り返し待機します。
- GET /v1/interactions/{id} とスナップショットは回答を含みません。

回答例：

```json
{"answers":[{"id":"package-manager","selected":["pnpm"]}]}
```

各問は順不同でちょうど一度、selected のラベルは元の選択肢と完全一致かつ重複なし。単一選択は最大一つ、または selected:[] と custom。複数選択は両方指定可能です。明示スキップは selected:[] かつ custom なし。未回答をスキップとはみなしません。custom は前後空白を除き最大 4000 文字。ホストへのマッピングでは元の ID とラベルを使用します。

権限決定は {"decision":"allow-once"} または {"decision":"reject"} のみ、回答項目はなし。「常に許可」はありません。不正回答 422、状態競合 409、取消・期限切れ 410、未知 ID 404。同一回答の再送は冪等です。取消、agent 破棄、プラグイン無効化時には cancelled または質問エラーとし、許可を返しません。

/answer 成功は 200 {ok:true,status}。/cancel 本文なし、取消可能または既に取消・期限切れは 200、confirmed/failed は 409。/ack 本文 {"delivered":true|false} は answered のみ confirmed/failed にします。認証失敗 401、検証失敗 422、エラー {ok:false,error}。

記録はメモリ上で、再起動や期限切れ後は回答できません。アダプターは作成成功確認後だけ引き継ぎ、以降別の回答者へ戻さず、無効回答・切断時は安全側に失敗させます。取消・アンロード時は可能な限り取消し結果を破棄します。作成レスポンス喪失時は生成 ID を GET で照会できますが、照会も失敗した場合は二重提示の競合が残ります。

## ウインドウとローカルデータ

アイランドとペットは透明な最前面ウインドウで、設定は通常ウインドウです。設定とペット位置は `~/.islet-pet/settings.json`、ホスト設定のバックアップは `~/.islet-pet/backups/`、Hook 診断は `~/.islet-pet/logs/hook.log`、読み取り専用ペットパックは `~/.islet-pet/pets/` に保存します。[ペットパック形式](pet-format.ja.md)を参照してください。
