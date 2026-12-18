//! Read-only discovery of Codex pet packs plus the built-in companion.

use base64::Engine;
use image::{ImageFormat, ImageReader};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Cursor, Read};
use std::path::{Path, PathBuf};

pub const BUILTIN_ID: &str = "iPets-default";
pub const ROUND_ID: &str = "iPets-round";
pub const LEGACY_BUILTIN_ID: &str = "nori";

fn reserved_id(id: &str) -> bool {
    matches!(id, BUILTIN_ID | ROUND_ID | LEGACY_BUILTIN_ID)
}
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

/// Packs live in Islet Pet's own data directory. Host directories are never scanned.
pub fn pets_dir() -> PathBuf {
    pets_dir_in(&crate::settings::data_dir())
}

fn pets_dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("pets")
}

pub fn builtin() -> PetPack {
    PetPack {
        id: BUILTIN_ID.to_string(),
        name: BUILTIN_ID.to_string(),
        description: Some(
            "原创薄荷色小海灵。会呼吸、眨眼，也会陪着你一起等 AI 干完活。".to_string(),
        ),
        source: "builtin".to_string(),
        path: None,
        sheet: None,
    }
}

fn round_builtin() -> PetPack {
    PetPack {
        id: ROUND_ID.into(),
        name: ROUND_ID.into(),
        description: Some("板端原创圆耳桌宠，保留了薄荷色圆身和粉色腮红。".into()),
        source: "builtin".into(),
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

fn nonempty_field<'a>(json: &'a Value, field: &str) -> Option<&'a str> {
    json.get(field)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

struct PackCandidate {
    dir: PathBuf,
    manifest: Value,
    id: String,
}

impl PackCandidate {
    fn declared_sheet(&self) -> Option<&str> {
        self.manifest.get("spritesheetPath").and_then(Value::as_str)
    }
}

fn pack_candidates(root: &Path) -> impl Iterator<Item = PackCandidate> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    dirs.into_iter().filter_map(|dir| {
        let manifest = read_pet_json(&dir)?;
        let dir_name = dir.file_name()?.to_string_lossy();
        let id = nonempty_field(&manifest, "id")
            .unwrap_or(&dir_name)
            .to_string();
        (!reserved_id(&id)).then_some(PackCandidate { dir, manifest, id })
    })
}

pub fn list_pets() -> Vec<PetPack> {
    packs_from(&pets_dir())
}

fn packs_from(root: &Path) -> Vec<PetPack> {
    let mut packs = vec![builtin(), round_builtin()];
    for candidate in pack_candidates(root) {
        if packs.iter().any(|pack| pack.id == candidate.id) {
            continue;
        }
        let Some(sheet) = probe_sheet(&candidate.dir, candidate.declared_sheet()) else {
            continue;
        };
        let dir_name = candidate
            .dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let name = nonempty_field(&candidate.manifest, "displayName")
            .or_else(|| nonempty_field(&candidate.manifest, "name"))
            .unwrap_or(&dir_name)
            .to_string();
        packs.push(PetPack {
            id: candidate.id,
            name,
            description: candidate
                .manifest
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_string),
            source: "pack".to_string(),
            path: Some(candidate.dir.to_string_lossy().into_owned()),
            sheet: Some(sheet),
        });
    }
    packs
}

pub fn image_for(pet_id: &str) -> Option<PetImage> {
    image_from(&pets_dir(), pet_id)
}

pub(crate) fn pack_revision(
    pet_id: &str,
) -> Option<(std::time::SystemTime, u64, std::time::SystemTime, u64)> {
    let pack = pack_candidates(&pets_dir()).find(|pack| {
        pack.id == pet_id && probe_sheet(&pack.dir, pack.declared_sheet()).is_some()
    })?;
    let sheet = sheet_candidates(&pack.dir, pack.declared_sheet()).find(|path| {
        File::open(path)
            .ok()
            .and_then(|file| {
                ImageReader::new(BufReader::new(file))
                    .with_guessed_format()
                    .ok()
            })
            .and_then(sheet_for_reader)
            .is_some()
    })?;
    let image = fs::metadata(sheet).ok()?;
    let manifest = fs::metadata(pack_file(&pack.dir, "pet.json")?).ok()?;
    Some((
        image.modified().ok()?,
        image.len(),
        manifest.modified().ok()?,
        manifest.len(),
    ))
}

fn image_from(root: &Path, pet_id: &str) -> Option<PetImage> {
    if reserved_id(pet_id) {
        return None;
    }
    let pack = pack_candidates(root).find(|pack| {
        pack.id == pet_id && probe_sheet(&pack.dir, pack.declared_sheet()).is_some()
    })?;
    let mut candidates = sheet_candidates(&pack.dir, pack.declared_sheet());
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
    fn pet_library_lives_only_in_the_app_data_directory() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("islet data");
        let library = pets_dir_in(&data);
        assert_eq!(library, data.join("pets"));
        let dir = pack(&library, "宠物 包", json!({"id": "custom-pet"}));
        RgbaImage::new(192, 234)
            .save(dir.join("spritesheet.png"))
            .unwrap();
        let packs = packs_from(&library);
        assert_eq!(packs[2].id, "custom-pet");
        assert_eq!(packs[2].source, "pack");
        assert!(image_from(&library, "custom-pet").is_some());

        let hosts = root.path().join("hosts");
        let codex = root.path().join("codex");
        let outside = pack(&codex.join("pets"), "outside", json!({"id": "outside"}));
        RgbaImage::new(192, 234)
            .save(outside.join("spritesheet.png"))
            .unwrap();
        let foreign = pack(
            &hosts.join(".codex").join("pets"),
            "foreign",
            json!({"id": "foreign"}),
        );
        RgbaImage::new(192, 234)
            .save(foreign.join("spritesheet.png"))
            .unwrap();
        assert_eq!(packs_from(&library).len(), 3);
        assert!(image_from(&library, "outside").is_none());
        assert!(image_from(&library, "foreign").is_none());
        let empty = root.path().join("empty data");
        let fallback = packs_from(&pets_dir_in(&empty));
        assert_eq!(fallback.len(), 2);
        assert_eq!(fallback[0].id, BUILTIN_ID);
    }

    #[test]
    fn duplicate_id_uses_same_valid_pack_for_listing_and_loading() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        pack(root, "a-missing-sheet", json!({"id": "duplicate"}));
        let first = pack(
            root,
            "b-first",
            json!({"id": "duplicate", "name": "第一个"}),
        );
        RgbaImage::new(192, 286)
            .save(first.join("spritesheet.png"))
            .unwrap();
        let later = pack(root, "c-later", json!({"id": "duplicate"}));
        RgbaImage::new(192, 234)
            .save(later.join("spritesheet.png"))
            .unwrap();

        let packs = packs_from(root);
        assert_eq!(packs.len(), 3);
        assert_eq!(packs[2].name, "第一个");
        assert_eq!(packs[2].sheet.as_ref().unwrap().rows, 11);
        assert_eq!(image_from(root, "duplicate").unwrap().sheet.rows, 11);
    }

    #[test]
    fn blank_display_name_uses_manifest_name() {
        let temp = tempfile::tempdir().unwrap();
        let dir = pack(
            temp.path(),
            "pet-folder",
            json!({"displayName": "  ", "name": " 小岛 "}),
        );
        RgbaImage::new(192, 234)
            .save(dir.join("spritesheet.png"))
            .unwrap();
        let packs = packs_from(temp.path());
        assert_eq!(packs[2].name, "小岛");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn loads_pack_by_id_without_round_tripping_a_lossy_directory_name() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join(OsStr::from_bytes(b"pet-\xff"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("pet.json"), r#"{"id":"native-path"}"#).unwrap();
        RgbaImage::new(192, 234)
            .save(dir.join("spritesheet.png"))
            .unwrap();
        let packs = packs_from(temp.path());
        assert_eq!(packs[2].id, "native-path");
        assert_eq!(
            image_from(temp.path(), "native-path").unwrap().sheet.rows,
            9
        );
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
            [BUILTIN_ID, ROUND_ID, "extended", "standard"]
        );
        assert_eq!(packs[3].name, "标准");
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
        assert_eq!(packs.len(), 2);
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
