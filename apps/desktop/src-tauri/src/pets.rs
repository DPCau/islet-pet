//! Read-only discovery of Codex pet packs plus the built-in companion.

use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const BUILTIN_ID: &str = "nori";

const ROWS: [(&str, u32); 9] = [
    ("idle", 6),
    ("running-right", 8),
    ("running-left", 8),
    ("waving", 4),
    ("jumping", 5),
    ("failed", 8),
    ("waiting", 6),
    ("running", 6),
    ("review", 6),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetSheet {
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub rows: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub frames: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetPack {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source: String,
    pub path: Option<String>,
    pub sheet: Option<PetSheet>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetImage {
    pub data_url: String,
    pub sheet: PetSheet,
}

pub fn codex_pets_dir(home: &Path) -> PathBuf {
    if let Ok(value) = std::env::var("ISLET_PET_CODEX_PETS") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    home.join(".codex").join("pets")
}

pub fn builtin() -> PetPack {
    PetPack {
        id: BUILTIN_ID.to_string(),
        name: "Nori".to_string(),
        description: Some(
            "原创薄荷色小海灵。会呼吸、眨眼，也会陪着你一起等 AI 干完活。".to_string(),
        ),
        source: "builtin".to_string(),
        path: None,
        sheet: None,
    }
}

fn read_pet_json(dir: &Path) -> Option<Value> {
    let bytes = fs::read(dir.join("pet.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn find_sheet(dir: &Path, declared: Option<&str>) -> Option<PathBuf> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(value) = declared {
        if !value.trim().is_empty() {
            candidates.push(value.to_string());
        }
    }
    candidates.extend(
        [
            "spritesheet.webp",
            "spritesheet.png",
            "spritesheet-clean.png",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    for candidate in candidates {
        let path = dir.join(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn sheet_for(path: &Path) -> Option<PetSheet> {
    let (width, height) = image::image_dimensions(path).ok()?;
    if width == 0 || height == 0 || width % 8 != 0 {
        return None;
    }
    // Codex sheets are 8 columns and either 9 or 11 rows of 208px cells.
    let rows = if height % 208 == 0 {
        height / 208
    } else if height % 9 == 0 {
        9
    } else {
        9
    };
    if rows < 9 {
        return None;
    }
    let cell_width = width / 8;
    let cell_height = height / rows;
    let mut frames = BTreeMap::new();
    for (index, (name, count)) in ROWS.iter().enumerate() {
        if (index as u32) < rows {
            frames.insert((*name).to_string(), *count);
        }
    }
    Some(PetSheet {
        width,
        height,
        columns: 8,
        rows,
        cell_width,
        cell_height,
        frames,
    })
}

fn scan_dir(dir: &Path, out: &mut Vec<PetPack>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    for pack_dir in dirs {
        let Some(json) = read_pet_json(&pack_dir) else {
            continue;
        };
        let dir_name = pack_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = json
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&dir_name)
            .to_string();
        if id == BUILTIN_ID || out.iter().any(|pack| pack.id == id) {
            continue;
        }
        let name = json
            .get("displayName")
            .or_else(|| json.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&dir_name)
            .to_string();
        let declared = json.get("spritesheetPath").and_then(Value::as_str);
        let Some(sheet_path) = find_sheet(&pack_dir, declared) else {
            continue;
        };
        let Some(sheet) = sheet_for(&sheet_path) else {
            continue;
        };
        out.push(PetPack {
            id,
            name,
            description: json
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_string),
            source: "codex".to_string(),
            path: Some(pack_dir.to_string_lossy().into_owned()),
            sheet: Some(sheet),
        });
    }
}

pub fn list_pets(home: &Path) -> Vec<PetPack> {
    let mut packs = vec![builtin()];
    scan_dir(&codex_pets_dir(home), &mut packs);
    packs
}

pub fn image_for(home: &Path, pet_id: &str) -> Option<PetImage> {
    if pet_id == BUILTIN_ID {
        return None;
    }
    let mut packs = Vec::new();
    scan_dir(&codex_pets_dir(home), &mut packs);
    let pack = packs.into_iter().find(|pack| pack.id == pet_id)?;
    let dir = PathBuf::from(pack.path.as_deref()?);
    let json = read_pet_json(&dir)?;
    let sheet_path = find_sheet(&dir, json.get("spritesheetPath").and_then(Value::as_str))?;
    let bytes = fs::read(&sheet_path).ok()?;
    let mime = match sheet_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(PetImage {
        data_url: format!("data:{mime};base64,{encoded}"),
        sheet: pack.sheet?,
    })
}
