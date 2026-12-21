# Islet Pet コンパニオンデバイスプロトコル

[简体中文](device-protocol.md) · [English](device-protocol.en.md) · [繁體中文](device-protocol.zh-TW.md) · **日本語**

[ホーム](../README.ja.md)

v1 はデスクトップの DeviceManager からペット状態、アクティブセッション数、未読数を同期します。v2 は TLS でペット素材と保留項目を転送し、v3 は 8 連携元、事前チェック、絞り込みとカウントダウンを追加します。「設定 → デバイス」で明示的に一台をスキャン・選択・接続します。P4 は GATT、フラグメント受信と ACK indication を提供します。macOS と Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 で v1 のペアリング、保護された購読、状態適用、再接続を検証済みです。[ファームウェアガイド](../firmware/esp32-p4-companion/README.ja.md)を参照してください。

## GATT

サービス UUID は `8ab13ae0-cb61-4d17-a3e1-3204e5c6ea45`。応答付き書き込みは `8ab13ae1-cb61-4d17-a3e1-3204e5c6ea45`、indication は `8ab13ae2-cb61-4d17-a3e1-3204e5c6ea45`。広告にサービス UUID、スキャン応答に Islet Pet の名前を含みます。検出は未検証で、初回は明示接続が必要です。v2 の信頼保存後は指紋再検証付き自動再接続が可能です。

一意のサービス、一意の WRITE 特性と INDICATE 特性を要求して購読します。P4 は書き込みと indication CCCD に MITM 認証付き LE Secure Connections 暗号化を要求し、ボンディングします。板の 6 桁コードを OS のダイアログに入力します。v1 はここで DeviceManager に渡せますが、v2 は追加の身元検証が必要です。同時に一台だけ接続し、切り替え前に切断します。

## v1 · フラグメントと状態同期

UTF-8 JSON、最大 2048 バイト。特性値上限は min(ATT MTU−3, 512)、最小 20。ヘッダーは 7 バイト。

| オフセット | 内容 |
| --- | --- |
| 0 | フレーム版 0xa1 |
| 1–4 | 非ゼロ転送 ID、u32 リトルエンディアン |
| 5 | 0 起点インデックス |
| 6 | 総フラグメント数 |
| 7 以降 | データ 1 バイト以上、末尾は短くても可 |

各方向で一つのメッセージの全片を順番に送ります。複数片の末尾以外は同長・ヘッダー込み 20 バイト以上、末尾は先頭以下。最大 158 片。先頭で再構成をリセットし、合意した上限を守ります。無効・順序違い・切断で未完成状態を消去し、デスクトップは不正同期リンクを破棄します。UUID やフラグメント検査は認証ではなく、未検証リンクを DeviceManager に渡してはいけません。

### メッセージと同期

包絡は v、epoch、revision、message。v=1、epoch/revision は非ゼロ u64 JSON 整数、10 進数で引用符・小数・指数表記なし。64 ビット精度を維持し重複・未知フィールドを拒否。名前付き JSON オブジェクトのみ、位置配列は不可。message は type と対応する data を持ち、省略フィールドを null にしません。

| 方向 | type | data |
| --- | --- | --- |
| デスクトップ → デバイス | state.snapshot | mood: idle/working/waiting/celebrating/failed、activeSessions:u16、unread:u32 |
| デバイス → デスクトップ | state.ack | 省略、包絡に epoch/revision をエコー |
| デスクトップ → デバイス | interaction.offer | 非ゼロ offerId:u32、expiresInMs（1–120000）、kind オブジェクト。kind.type は attention/permission/question。question は optionCount（1–8） |
| デバイス → デスクトップ | interaction.answer | offerId、choice オブジェクト。choice.type は confirm/dismiss/allow_once/deny/select。select は 0 起点 index |

接続ごとに新 epoch を生成し完全スナップショットを送ります。可視状態変化で revision が増えます。適用後に ACK、再送も ACK 可能。デスクトップは一致 ACK または切断まで毎秒再送し、検証済みリンクだけへ送ります。オフライン受信機は検証接続内で最初の有効 epoch を採用、異なる epoch、古い revision、同版異内容を拒否。適用コールバック成功後のみ ACK、重複は再適用しません。切断で状態と旧フラグメントを破棄。受信機自体は認証しません。

v1 対話はメモリ転送とローカル呼び出しのみで検証済み、BLE 未接続です。現在の状態 ACK 後だけ offer を発行し最大一件。dismiss は全種、confirm は attention、allow_once/deny は permission、select は question の有効選択肢。接続・版・offer ID・期限が一致する必要があります。受理で待機を解除し、状態変化、期限、切断で無効になります。

### 相互運用テストベクトル

Rust DeviceManager と板側 C 受信機がメモリとプロセスパイプで実フラグメントを交換します。20/512 バイト上限、ACK 喪失・再送、状態変更・再接続、位置配列、エスケープ重複フィールド、不正数値の拒否と順序違いの有効 JSON 受理を検証します。BLE や実画面は使いません。次のベクトルには IEEE 754 の安全整数範囲外の二値があり、C が再構成・解析し ACK を生成します。

```json
{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.snapshot","data":{"mood":"waiting","activeSessions":65535,"unread":4294967295}}}
```

20 バイト上限、転送 ID 0x12345678 の ACK は 8 片。ヘッダー a1 78 56 34 12 ii 08、ii=00..07、最初の 7 片は 13 バイトずつ、末尾は k"}}。改行・NUL は送信しません。

```json
{"v":1,"epoch":18446744073709551615,"revision":9007199254740993,"message":{"type":"state.ack"}}
```

## v2 · 信頼済みコンパニオン

同じ GATT に能力特性 8ab13ae3-cb61-4d17-a3e1-3204e5c6ea45 を追加。旧特性キャッシュ時は購読後に 0xa3 を送り、板は [0xa3, 2] を返します。v2 信頼を保存済みのデスクトップは v1 再接続を拒否します。

0xa2 で始まる GATT 値に TLS バイトを格納。TLS 1.3 で双方の秘密鍵保有を証明し、初回に同じセッション由来 6 桁コードを照合します。双方向確認後に相手証明書 SHA-256 指紋を保存し再接続時に検証します。Bluetooth ペアリングコードとは別です。明示切断すると次の手動接続まで自動再接続を停止。オフラインで信頼解除した場合は他方も解除して再接続します。

TLS 内メッセージは type:u8、length:u16（リトルエンディアン）、本文最大 16384 バイト。

| 型 | 内容 |
| --- | --- |
| 1,2,4 | 信頼、準備完了、信頼解除 |
| 3 | ロック、ペット状態、動きの軽減、各プラットフォーム作業・保留数 |
| 10–14,16 | 素材 SHA-256、総長、再開オフセット、CRC32 ブロック、完了確認・再試行 |
| 20–23 | 保留リスト・詳細・選択プレビュー、送信確認、結果 |
| 24,25 | 板からの切断、ハートビート |

v2 は 7 枠で Gemini CLI を generic に集計し、デスクトップは独自 ID を維持します。接続内リクエスト番号を使い、項目には一時 token、送信には現在の確認番号を要求します。接続、ID、期限、選択を再検証します。通知のみは閲覧と元アプリを開く操作だけです。macOS ロック時は保留と要求を消去し待機ペットだけ表示。保留同期と PC への引き継ぎは macOS 対応。質問・選択肢・権限理由・ペット名はデスクトップ生成の圧縮ビットマップで送信します。

## v3 · 8 連携元と事前チェック

同じ GATT、probe 0xa3 → [0xa3, 2]、相互 TLS 1.3 とヘッダー。ALPN islet-companion/3 選択時のみ有効。ALPN なしでは v2、新フィールドと 26/27 を省略。認証失敗は切断。幅未指定整数は 1 バイト、複数バイトはリトルエンディアン。20–23、26、27 の先頭は nonce:u32。板要求は非ゼロ、同期応答はエコー、不一致は無視、非同期は 0。

| 型・方向 | 本文（保留・事前チェックの nonce は省略） |
| --- | --- |
| 3 PC → 板 | locked,mood,reduced と各連携元 working,pending。v3 19 バイト、v2 17 |
| 26 板 → PC | refresh=0 ページを開く、1 更新 |
| 27 PC → 板 | mode,flags,issue 8 組、nonce 込み 28 バイト |
| 20 板 → PC | リスト 0,orientation,page,filter、詳細 1,orientation,token:u32,question,page |
| 21 PC → 板 | リスト 0,count,more、各 token:u32,remainingMs:u32、ページビットマップ。最大 5 項目 |
| 21 PC → 板 | 詳細 1,token:u32,kind,questionCount,question,optionCount,multi,custom,remainingMs:u32 とビットマップ |
| 21 PC → 板 | プレビュー 2,token:u32,review:u32,remainingMs:u32 とビットマップ |
| 22 板 → PC | v2 の action,token:u32 と下記操作フィールド |
| 23 PC → 板 | 同期 code、非同期 code,token:u32、リスト変更は code=12 のみ |

連携元 0–7 は claude_code、codex、workbuddy、workbuddy_cli、antigravity、dsh、generic、gemini。計数最大 255。ロック時は待機・全ゼロを送り要求と事前チェックキャッシュを消去。filter は連携元番号または 255（すべて）。

### ホスト事前チェック

読み取り専用、接続ごとに同時一件。通常照会は 5 秒以内、明示更新は 1 秒以内の結果を再利用可能。固定コードのみ送りパス、コマンド、トークン、エラー原文は PC 内に保持。

| フィールド | コード |
| --- | --- |
| mode | 0 未検出、1 未連携、2 通知のみ、3 都度対話、4 ブリッジ、5 設定異常、6 リクエスト単位 |
| flags | ビット和 1 回答、2 承認、4 実行前確認、8 Codex app-server 有効、16 要確認 |
| issue | 0 なし、1 Hook 無効、2 プラグイン無効、3 読み取り不可、4 形式異常、5 書き込み不可、6 設定・パス確認、7 ローカル入口異常、8 旧版、9 Codex /hooks で信頼確認 |

能力は現在の設定に基づきます。Codex プロキシは独立してその経由セッションのみ有効。各保留の kind は 0 通知、1 回答、2 都度権限。

### 保留項目と確認

ページ・問・選択は 0 起点。方向 0 縦、1 横。ビットマップは width:u16,height:u16,more と zlib 圧縮の単色画素（行ごと上位ビット先頭）。期限昇順表示。remainingMs の板カウントダウンは目安で PC の期限が優先。v2 は filter、remainingMs なし。

22 の action 0 は元アプリを開く（追加なし）、1 PC へ引き継ぎ（問番号と選択）、2 プレビュー（方向、ページと選択）。各問は u16 ビットマスク、最大 16 問 × 16 選択肢。権限は 1 許可、2 拒否のみ。3 は現在の review:u32 のみ。ID・元・選択・確認番号を検証し、取消・期限切れ・再送で新回答を生成しません。

23 の 1–8 はアプリを開いた、PC で続行、送信済み確認待ち、送信済み、ホスト確認、失敗、元端末に戻る、終了。v3 の 9 取消、10 期限切れ、11 PC で処理、12 リスト変更。非同期は token 一致、12 は閲覧中リストを更新。ホスト確認は送達のみで実行を意味しません。

## v4 · オフライン BLE OTA 基盤

同じ GATT、probe、相互 TLS 1.3、ALPN islet-companion/4 選択時のみ有効。v4 → v3 → ALPN なし v2 の順。全 v3 に 40–46 を追加。幅未指定は u8、複数バイトはリトルエンディアン。論理ブロック 2048 バイト（末尾は短く可）、ブロックと全包の SHA-256。4096 バイト毎または完了時チェックポイント保存。

| 型 | 方向 | 本文 |
| --- | --- | --- |
| 40 query | PC → 板 | `request:u8` |
| 41 start | PC → 板 | `schema:u8, reserved:u8, version_code:u32, package_size:u32, board_model[16], layout[16], version[32], package_digest[32]`，106 バイト，`schema=1`、`reserved=0`，要求番号なし、応答は 0 |
| 42 block | PC → 板 | `request:u8, block_index:u16, block_digest[32], data:1..2048`，最大 2083 バイト |
| 43 confirm | PC → 板 | `request:u8, confirmed_bytes:u32` |
| 44 complete | PC → 板 | `request:u8, package_digest[32]` |
| 45 cancel | PC → 板 | `request:u8` |
| 46 result | 板 → PC | `result:u8, request:u8, ...` |

結果コード：`0 ok / 1 invalid / 2 failed / 3 unknown / 4 busy`。応答本文：

```text
40 query     -> [0, request, state:u8, confirmed_bytes:u32]
41 start     -> [0, 0, state:u8, confirmed_bytes:u32]
42 block     -> [0, request, confirmed_bytes:u32]
43 confirm   -> [0, request, confirmed_bytes:u32]
44 complete  -> [0, request, state:u8]
45 cancel    -> [0, request]
その他/未知    -> [3, request]
```


既知型の不正フィールド・長さは invalid、未知型は unknown。ホストテスト状態は idle → receiving → ready → activating → done。切断時は保存済み位置で paused、なければ idle。再開はメタデータを照合し確認済み部分をテストコールバックで検査、失敗はチェックポイント消去。全包検証と有効化の阻害条件も模擬します。

板は相互確認済み v4 の 40–45 のみ受理し、それ以外のセッションまたは逆方向 46 で安全セッションを終了します。現状は query のみで実更新は start で拒否します。デスクトップ「デバイス接続」はオフラインシミュレーションで確認版をデータディレクトリに保存します。実署名検証、Flash 書き込み、パーティション移行、ロールバックは未実装です。
