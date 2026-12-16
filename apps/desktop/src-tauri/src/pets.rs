//! Read-only discovery of Codex pet packs plus the built-in companion.

use base64::Engine;
use image::{ImageFormat, ImageReader};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Cursor, Read};
use std::path::{Path, PathBuf};

pub const BUILTIN_ID: &str = "nori";
const MAX_SHEET_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SHEET_EDGE: u32 = 4096;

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
pub struct PetAnimation {
    pub row: u32,
    pub frames: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetSheet {
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub rows: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub animations: BTreeMap<String, PetAnimation>,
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

fn pack_file(dir: &Path, candidate: &str) -> Option<PathBuf> {
    let relative = Path::new(candidate);
    if relative.is_absolute()
        || relative.components().any(|part| {
            !matches!(
                part,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return None;
    }
    let dir = dir.canonicalize().ok()?;
    let path = dir.join(relative).canonicalize().ok()?;
    (path.starts_with(&dir) && path.is_file()).then_some(path)
}

fn read_bounded(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max_bytes).then_some(bytes)
}

fn read_pet_json(dir: &Path) -> Option<Value> {
    let bytes = read_bounded(&pack_file(dir, "pet.json")?, MAX_MANIFEST_BYTES)?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value.is_object().then_some(value)
}

fn mime_for(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("image/png"),
        ImageFormat::WebP => Some("image/webp"),
        ImageFormat::Jpeg => Some("image/jpeg"),
        _ => None,
    }
}

fn sheet_for_reader<R: io::BufRead + io::Seek>(reader: ImageReader<R>) -> Option<PetSheet> {
    mime_for(reader.format()?)?;
    let (width, height) = reader.into_dimensions().ok()?;
    sheet_geometry(width, height)
}

fn sheet_candidates<'a>(
    dir: &'a Path,
    declared: Option<&'a str>,
) -> impl Iterator<Item = PathBuf> + 'a {
    declared
        .into_iter()
        .chain([
            "spritesheet.webp",
            "spritesheet.png",
            "spritesheet-clean.png",
        ])
        .filter_map(|candidate| pack_file(dir, candidate))
}

fn probe_sheet(dir: &Path, declared: Option<&str>) -> Option<PetSheet> {
    sheet_candidates(dir, declared).find_map(|path| {
        let file = File::open(&path).ok()?;
        if file.metadata().ok()?.len() > MAX_SHEET_BYTES {
            return None;
        }
        let reader = ImageReader::new(BufReader::new(file))
            .with_guessed_format()
            .ok()?;
        sheet_for_reader(reader)
    })
}

fn sheet_geometry(width: u32, height: u32) -> Option<PetSheet> {
    if width == 0
        || height == 0
        || width > MAX_SHEET_EDGE
        || height > MAX_SHEET_EDGE
        || width % 8 != 0
    {
        return None;
    }
    let cell_width = width / 8;
    // For scaled sheets divisible by both 9 and 11, select the cell ratio
    // closest to the original 192×208 rather than assuming the first layout.
    let rows = [9, 11]
        .into_iter()
        .filter(|rows| height % rows == 0)
        .min_by_key(|rows| (height / rows * 192).abs_diff(cell_width * 208))?;
    let cell_height = height / rows;
    let animations = ROWS
        .iter()
        .enumerate()
        .map(|(row, (name, count))| {
            (
                name.to_string(),
                PetAnimation {
                    row: row as u32,
                    frames: *count,
                },
            )
        })
        .collect();
    Some(PetSheet {
        width,
        height,
        columns: 8,
        rows,
        cell_width,
        cell_height,
        animations,
    })
}

fn scan_dir(dir: &Path, out: &mut Vec<PetPack>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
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
        let Some(sheet) = probe_sheet(&pack_dir, declared) else {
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
    packs_from(&codex_pets_dir(home))
}

fn packs_from(root: &Path) -> Vec<PetPack> {
    let mut packs = vec![builtin()];
    scan_dir(root, &mut packs);
    packs
}

pub fn image_for(home: &Path, pet_id: &str) -> Option<PetImage> {
    image_from(&codex_pets_dir(home), pet_id)
}

fn image_from(root: &Path, pet_id: &str) -> Option<PetImage> {
    if pet_id == BUILTIN_ID {
        return None;
    }
    let mut packs = Vec::new();
    scan_dir(root, &mut packs);
    let pack = packs.into_iter().find(|pack| pack.id == pet_id)?;
    let dir = PathBuf::from(pack.path.as_deref()?);
    let json = read_pet_json(&dir)?;
    let declared = json.get("spritesheetPath").and_then(Value::as_str);
    let mut candidates = sheet_candidates(&dir, declared);
    candidates.find_map(|path| load_image(&path))
}

fn load_image(path: &Path) -> Option<PetImage> {
    let bytes = read_bounded(path, MAX_SHEET_BYTES)?;
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let mime = mime_for(reader.format()?)?;
    let sheet = sheet_for_reader(reader)?;
    // Probe dimensions during listing, but reject truncated/corrupt data before
    // sending it to the WebView. Validate the same bytes that will be rendered.
    let mut decoder = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SHEET_EDGE);
    limits.max_image_height = Some(MAX_SHEET_EDGE);
    decoder.limits(limits);
    decoder.decode().ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(PetImage {
        data_url: format!("data:{mime};base64,{encoded}"),
        sheet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use serde_json::json;

    fn pack(root: &Path, id: &str, manifest: Value) -> PathBuf {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pet.json"), manifest.to_string()).unwrap();
        dir
    }

    #[test]
    fn nine_and_eleven_row_layouts_include_explicit_row_indices() {
        for (width, cell_height) in [(1536, 208), (768, 104), (192, 26), (264, 36)] {
            for rows in [9, 11] {
                let sheet = sheet_geometry(width, rows * cell_height).unwrap();
                assert_eq!((sheet.columns, sheet.rows), (8, rows));
                assert_eq!(
                    (sheet.cell_width, sheet.cell_height),
                    (width / 8, cell_height)
                );
                let wire = serde_json::to_value(sheet).unwrap();
                for (name, row, frames) in [
                    ("idle", 0, 6),
                    ("jumping", 4, 5),
                    ("failed", 5, 8),
                    ("waiting", 6, 6),
                    ("running", 7, 6),
                    ("review", 8, 6),
                ] {
                    assert_eq!(
                        wire["animations"][name],
                        json!({"row": row, "frames": frames})
                    );
                }
            }
        }
        // Both dimensions divide by 9 and 11. A near-Codex cell ratio disambiguates.
        assert_eq!(sheet_geometry(264, 396).unwrap().rows, 11);
        assert_eq!(sheet_geometry(264, 297).unwrap().rows, 9);
        for (width, height) in [
            (767, 936),
            (768, 937),
            (0, 936),
            (768, 0),
            (8192, 936),
            (768, 4608),
        ] {
            assert!(sheet_geometry(width, height).is_none());
        }
    }

    #[test]
    fn discovers_png_and_webp_using_valid_fallback_and_actual_content_type() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let standard = pack(
            root,
            "standard",
            json!({"displayName": "标准", "spritesheetPath": "bad.webp"}),
        );
        fs::write(standard.join("bad.webp"), b"bad image").unwrap();
        let sprite = RgbaImage::from_pixel(192, 234, Rgba([93, 235, 120, 255]));
        sprite.save(standard.join("spritesheet.png")).unwrap();
        let extended = pack(
            root,
            "extended-dir",
            json!({"id": "extended", "spritesheetPath": "custom.sheet"}),
        );
        let sprite = RgbaImage::from_pixel(192, 286, Rgba([93, 235, 120, 255]));
        sprite
            .save_with_format(extended.join("custom.sheet"), ImageFormat::WebP)
            .unwrap();

        let packs = packs_from(root);
        assert_eq!(
            packs
                .iter()
                .map(|pack| pack.id.as_str())
                .collect::<Vec<_>>(),
            [BUILTIN_ID, "extended", "standard"]
        );
        assert_eq!(packs[2].name, "标准");
        let png = image_from(root, "standard").unwrap();
        assert!(png.data_url.starts_with("data:image/png;base64,"));
        assert_eq!(png.sheet.rows, 9);
        let webp = image_from(root, "extended").unwrap();
        assert!(webp.data_url.starts_with("data:image/webp;base64,"));
        assert_eq!(webp.sheet.rows, 11);
    }

    #[test]
    fn skips_bad_packs_and_never_loads_an_image_outside_the_pack() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("pets");
        let outside = temp.path().join("outside.png");
        let sprite = RgbaImage::new(192, 234);
        sprite.save(&outside).unwrap();
        pack(
            &root,
            "relative",
            json!({"spritesheetPath": "../../outside.png"}),
        );
        pack(&root, "absolute", json!({"spritesheetPath": outside}));
        let malformed = pack(&root, "malformed", json!([]));
        sprite.save(malformed.join("spritesheet.png")).unwrap();
        let large = pack(&root, "large", json!({}));
        let sheet = large.join("spritesheet.png");
        sprite.save(&sheet).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(sheet)
            .unwrap()
            .set_len(MAX_SHEET_BYTES + 1)
            .unwrap();
        #[cfg(unix)]
        {
            let linked = pack(&root, "linked", json!({}));
            std::os::unix::fs::symlink(&outside, linked.join("spritesheet.png")).unwrap();
        }
        let packs = packs_from(&root);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].id, BUILTIN_ID);
        assert!(image_from(&root, "relative").is_none());
        assert!(image_from(&root, BUILTIN_ID).is_none());
    }

    #[test]
    fn skips_truncated_image_data_and_loads_the_next_candidate() {
        let temp = tempfile::tempdir().unwrap();
        let dir = pack(
            temp.path(),
            "pet",
            json!({"spritesheetPath": "truncated.png"}),
        );
        let good = dir.join("spritesheet.png");
        RgbaImage::new(192, 234).save(&good).unwrap();
        let mut bytes = fs::read(&good).unwrap();
        let idat = bytes.windows(4).position(|chunk| chunk == b"IDAT").unwrap();
        bytes.truncate(idat + 5);
        let bad = dir.join("truncated.png");
        fs::write(&bad, bytes).unwrap();
        assert!(load_image(&bad).is_none());
        let fallback = image_from(temp.path(), "pet").unwrap();
        assert_eq!(fallback.sheet.rows, 9);
        assert!(fallback.data_url.starts_with("data:image/png;base64,"));
    }
}
