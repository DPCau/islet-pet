# Codex 宠物包格式

Islet Pet 只读扫描 `~/.codex/pets/`。将每个宠物放在独立的子目录中，然后在「设置 → 桌宠」中选择。用 `ISLET_PET_CODEX_PETS` 可指定其他扫描目录。

```text
~/.codex/pets/example-pet/
├── pet.json
└── spritesheet.webp
```

```json
{
  "id": "example-pet",
  "displayName": "示例桌宠",
  "description": "可选的宠物介绍",
  "spritesheetPath": "spritesheet.webp"
}
```

- 在 `pet.json` 中，`id` 省略时使用目录名；`displayName` 省略时可用 `name`，都未提供时使用目录名。
- 重复 ID 只显示按目录名排序后第一个有效的包；`nori` 留给内置桌宠。
- `spritesheetPath` 使用相对于包目录的文件名。没有找到指定文件时，依次尝试 `spritesheet.webp`、`spritesheet.png`、`spritesheet-clean.png`。应用不会改写或分发本机的宠物包。

## 图集

推荐使用 WebP 或 PNG。图集采用 **8 列 × 9 行**（1536 × 1872）或 **8 列 × 11 行**（1536 × 2288）的等分网格，每格 192 × 208 px。两种布局共用前 9 行。

| 行（从 0 开始） | 动画 | 有效帧数 |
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

应用按会话状态选择动画。没有选择可用的外部图集时，使用内置 Nori。

帧数参考：[宠物图集导入规范](https://github.com/xpert-ai/xpert/blob/041b3edcf893154b526f2febade0b554ec03e06c/docs/pet-sprite-import.md)。
