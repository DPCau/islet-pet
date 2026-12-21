# 相容寵物套件格式

[简体中文](pet-format.md) · [English](pet-format.en.md) · **繁體中文** · [日本語](pet-format.ja.md)

[返回首頁](../README.zh-TW.md)

Islet Pet 參考 Codex 寵物套件的清單和圖集安排，實現了自己的讀取器。格式相容不等於依賴安裝 Codex：應用程式唯讀掃描自己的 `~/.islet-pet/pets/`，不讀取或寫入 `~/.codex`，不讀取 `CODEX_HOME`，也不會修改或移動其他應用程式的寵物套件。設定應用程式資料根目錄的 `ISLET_PET_HOME` 時，對應的寵物目錄是 `$ISLET_PET_HOME/pets/`。

將每個寵物放在自己的寵物目錄下的獨立子目錄中，然後在「設定 → 桌面寵物」中選擇。可以使用已有的相容套件：手動複製整個寵物套件目錄到 `~/.islet-pet/pets/` 即可，兩邊此後各自獨立；應用程式不提供自動匯入。沒有可用寵物套件時仍可使用內建 iPets-default 或 iPets-round，不要求安裝 Codex。

```text
~/.islet-pet/pets/example-pet/
├── pet.json
└── spritesheet.webp
```

```json
{
  "id": "example-pet",
  "displayName": "範例桌面寵物",
  "description": "可選的寵物介紹",
  "spritesheetPath": "spritesheet.webp"
}
```

- 在 `pet.json` 中，`id` 省略時使用目錄名；`displayName` 缺失或為空白時使用 `name`，兩者都不可用時使用目錄名。
- 重複 ID 只顯示按目錄名排序後第一個有效的套件；iPets-default、iPets-round 和舊版 ID nori 留給內建桌面寵物。
- `spritesheetPath` 使用相對於套件目錄的檔名。沒有找到指定檔案時，依次嘗試 `spritesheet.webp`、`spritesheet.png`、`spritesheet-clean.png`。應用程式不會改寫或分發本機的寵物套件。

## 圖集

推薦使用 WebP 或 PNG。圖集採用 **8 欄 × 9 列**（1536 × 1872）或 **8 欄 × 11 列**（1536 × 2288）的等分網格，每格 192 × 208 px。兩種佈局共用前 9 列。

| 列（從 0 開始） | 動畫 | 有效影格數 |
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

應用程式按工作階段狀態選擇動畫。沒有選擇可用的外部圖集時，使用內建 iPets-default 或 iPets-round。

格式參考：Codex 寵物套件清單和圖集排布，以及[寵物圖集匯入規範](https://github.com/xpert-ai/xpert/blob/041b3edcf893154b526f2febade0b554ec03e06c/docs/pet-sprite-import.md)。應用程式對目錄內檔案的路徑和大小有限制，清單中指向目錄外的貼圖不會被讀取。

## 同步到 ESP32-P4

板端跟隨桌面選擇。桌面把目前形象轉換為板端可用的影格和名稱點陣圖。同步時保留正在顯示的寵物，直到新形象的第一影格透過解碼。剩餘動作繼續在背景同步。大圖集超出快取容量時可改用每種狀態一張靜態圖。

板上儲存一份可替換的資源快取。同步完成後驗證摘要和 Flash 讀回，重新連線時跳過相同資源。預留 Flash 區不可用時，資源仍可在記憶體顯示。換寵物無需重刷韌體。
