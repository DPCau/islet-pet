# Compatible desktop pet packs

[简体中文](pet-format.md) · **English** · [繁體中文](pet-format.zh-TW.md) · [日本語](pet-format.ja.md)

[Home](../README.en.md)

Islet Pet implements its own reader based on the Codex pet manifest and spritesheet layout. Compatibility does not require Codex. The app scans only its own directory, `~/.islet-pet/pets/` (or `$ISLET_PET_HOME/pets/`), read-only; it never reads or writes `~/.codex` or `CODEX_HOME`, modifies or moves another app's pets.

Place each pet in its own subdirectory and select it in Settings → Desktop Pet. Manually copy the entire compatible pack; the two copies are independent. There is no automatic import. The built-in iPets-default and iPets-round require no external packs or Codex.

```text
~/.islet-pet/pets/example-pet/
├── pet.json
└── spritesheet.webp
```

```json
{
  "id": "example-pet",
  "displayName": "Example pet",
  "description": "Optional description",
  "spritesheetPath": "spritesheet.webp"
}
```

- In pet.json, missing id uses the directory name. Missing/blank displayName falls back to name, then directory name.
- Duplicate IDs use the first valid pack in directory-name order. iPets-default, iPets-round and legacy nori are reserved for built-ins.
- spritesheetPath is a filename relative to the pack. If not found, try spritesheet.webp, spritesheet.png, spritesheet-clean.png in order. The app never modifies or redistributes local packs.

## Spritesheet

Use WebP or PNG, **8 columns × 9 rows** (1536 × 1872) or **8 × 11** (1536 × 2288), with equal 192 × 208 px cells. The first nine rows are shared.

| Row (zero-based) | Animation | Valid frames |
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


Animation follows session state; without an available external sheet, one of the built-ins is used. Format references: Codex pet layout and [pet sprite import specification](https://github.com/xpert-ai/xpert/blob/041b3edcf893154b526f2febade0b554ec03e06c/docs/pet-sprite-import.md). Files are subject to path and size limits; paths outside the pack are rejected.

## ESP32-P4 synchronization

The board follows desktop selection. The app converts the selected pet to board-compatible frames and a name bitmap. It keeps the displayed pet until the new first frame decodes; other animations transfer in the background. Large sheets may use a static frame per state if the cache is too small.

The board retains one replaceable cache, verifies the digest and flash readback and skips identical assets on reconnect. Without reserved flash, assets can still display from memory. Pet changes do not require reflashing.
