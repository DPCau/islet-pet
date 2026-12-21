# 対応ペットパックの形式

[简体中文](pet-format.md) · [English](pet-format.en.md) · [繁體中文](pet-format.zh-TW.md) · **日本語**

[ホーム](../README.ja.md)

Islet Pet は Codex のペットマニフェストとスプライトシートに対応した独自の読み込み機能を持ちます。Codex のインストールは不要です。`~/.islet-pet/pets/`（または `$ISLET_PET_HOME/pets/`）だけを読み取り専用で検索し、`~/.codex` や `CODEX_HOME` を参照・変更したり、他のアプリのペットを移動・変更したりしません。

ペットごとにサブディレクトリを作成し、「設定 → デスクトップペット」で選択します。対応する既存パックはディレクトリごと手動コピーでき、以後は互いに独立します。自動インポートはありません。外部パックや Codex がなくても内蔵の iPets-default と iPets-round を使えます。

```text
~/.islet-pet/pets/example-pet/
├── pet.json
└── spritesheet.webp
```

```json
{
  "id": "example-pet",
  "displayName": "サンプルペット",
  "description": "任意の説明",
  "spritesheetPath": "spritesheet.webp"
}
```

- pet.json の id を省略するとフォルダ名を使います。displayName がないか空白なら name、それも利用できなければフォルダ名を使います。
- ID が重複した場合はディレクトリ名順で最初の有効なパックを表示します。iPets-default、iPets-round と旧 ID nori は内蔵ペット用です。
- spritesheetPath はパックからの相対ファイル名です。見つからない場合は spritesheet.webp、spritesheet.png、spritesheet-clean.png の順に試します。ローカルパックは変更・再配布しません。

## スプライトシート

WebP または PNG を推奨します。**8 列 × 9 行**（1536 × 1872）または **8 列 × 11 行**（1536 × 2288）で、各セルは 192 × 208 px。最初の 9 行は共通です。

| 行（0 起点） | アニメーション | 有効フレーム数 |
| --- | --- | --- |
| 0 | `idle` | 6 |
| 1 | `running-right` | 8 |
| 2 | `running-left` | 8 |
| 3 | `waving` | 4 |
| 4 | `jumping` | 5 |
| 5 | `failed` | 8 |
| 6 | `waiting` | 6 |
| 7 | `running` | 6 |
| 8 | `review` | 6 |


セッションの状態に応じたアニメーションを選択します。有効な外部素材がなければ内蔵素材を使用します。形式は Codex のペットレイアウトおよび[スプライトインポート仕様](https://github.com/xpert-ai/xpert/blob/041b3edcf893154b526f2febade0b554ec03e06c/docs/pet-sprite-import.md)を参考にしています。パスとファイルサイズには制限があり、パック外の画像は読み込みません。

## ESP32-P4 への同期

ボードはデスクトップ側の選択に従います。ペットをボード用のフレームと名前ビットマップに変換し、新しい最初のフレームのデコードが成功するまで現在表示中のペットを維持します。他のアニメーションはバックグラウンドで同期します。キャッシュ容量を超える場合は状態ごとに静止画を使用できます。

ボードに置換可能なキャッシュを一つ保存し、ダイジェストと Flash の読み戻しを検証します。再接続時に同じ素材は転送しません。予約 Flash 領域がなくてもメモリから表示できます。ペット変更のための再書き込みは不要です。
