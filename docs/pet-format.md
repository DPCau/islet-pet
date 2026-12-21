# 兼容桌宠包格式

**简体中文** · [English](pet-format.en.md) · [繁體中文](pet-format.zh-TW.md) · [日本語](pet-format.ja.md)

[返回首页](../README.md)

Islet Pet 参考 Codex 宠物包的清单和图集安排，实现了自己的读取器。格式兼容不等于依赖安装 Codex：应用只读扫描自己的 `~/.islet-pet/pets/`，不读取或写入 `~/.codex`，不读取 `CODEX_HOME`，也不会修改或移动其他应用的宠物包。设置应用数据根目录的 `ISLET_PET_HOME` 时，对应的宠物目录是 `$ISLET_PET_HOME/pets/`。

将每个宠物放在自己的宠物目录下的独立子目录中，然后在「设置 → 桌宠」中选择。可以使用已有的兼容包：手动复制整个宠物包目录到 `~/.islet-pet/pets/` 即可，两边此后各自独立；应用不提供自动导入。没有可用宠物包时仍可使用内置 iPets-default 或 iPets-round，不要求安装 Codex。

```text
~/.islet-pet/pets/example-pet/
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

- 在 `pet.json` 中，`id` 省略时使用目录名；`displayName` 缺失或为空白时使用 `name`，两者都不可用时使用目录名。
- 重复 ID 只显示按目录名排序后第一个有效的包；iPets-default、iPets-round 和旧版 ID nori 留给内置桌宠。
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

应用按会话状态选择动画。没有选择可用的外部图集时，使用内置 iPets-default 或 iPets-round。

格式参考：Codex 宠物包清单和图集排布，以及[宠物图集导入规范](https://github.com/xpert-ai/xpert/blob/041b3edcf893154b526f2febade0b554ec03e06c/docs/pet-sprite-import.md)。应用对目录内文件的路径和大小有限制，清单中指向目录外的贴图不会被读取。

## 同步到 ESP32-P4

板端跟随桌面选择。桌面把当前形象转换为板端可用的帧和名称位图。同步时保留正在显示的宠物，直到新形象的首帧通过解码。剩余动作继续在后台同步。大图集超出缓存容量时可改用每种状态一张静态图。

板上保存一份可替换的资源缓存。同步完成后校验摘要和 Flash 回读，重连时跳过相同资源。预留 Flash 区不可用时，资源仍可在内存显示。换宠物无需重刷固件。
