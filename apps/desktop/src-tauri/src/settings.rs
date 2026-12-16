//! Persistent preferences, stored at `~/.islet-pet/settings.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Root data directory. `ISLET_PET_HOME` exists for tests and portable runs.
pub fn data_dir() -> PathBuf {
    if let Ok(value) = std::env::var("ISLET_PET_HOME") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".islet-pet")
}

pub fn host_home() -> PathBuf {
    if let Ok(value) = std::env::var("ISLET_PET_HOSTS_HOME") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub island_enabled: bool,
    pub pet_enabled: bool,
    pub pet_id: String,
    pub pet_scale: f64,
    pub reduced_motion: bool,
    pub sound_enabled: bool,
    pub island_top_offset: f64,
    pub pet_x: Option<f64>,
    pub pet_y: Option<f64>,
    pub ingress_port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            island_enabled: true,
            pet_enabled: true,
            pet_id: "nori".to_string(),
            pet_scale: 1.0,
            reduced_motion: false,
            sound_enabled: false,
            island_top_offset: 8.0,
            pet_x: None,
            pet_y: None,
            ingress_port: 47321,
        }
    }
}

impl Settings {
    pub fn sanitize(mut self) -> Self {
        self.pet_scale = self.pet_scale.clamp(0.6, 1.6);
        self.island_top_offset = self.island_top_offset.clamp(0.0, 240.0);
        if self.ingress_port < 1024 {
            self.ingress_port = 47321;
        }
        if self.pet_id.trim().is_empty() {
            self.pet_id = "nori".to_string();
        }
        self
    }
}

pub struct SettingsStore {
    path: PathBuf,
    inner: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let settings = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .unwrap_or_default()
            .sanitize();
        Self {
            path,
            inner: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.inner.lock().unwrap().clone()
    }

    pub fn set(&self, settings: Settings) -> io::Result<Settings> {
        let settings = settings.sanitize();
        let mut current = self.inner.lock().unwrap();
        write_private_json(&self.path, &settings)?;
        *current = settings.clone();
        Ok(settings)
    }
}

/// Never expose a partially written JSON document or create a world-readable token file.
pub fn write_private_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(file.as_file_mut(), value)?;
    file.as_file_mut().flush()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub port: u16,
    pub token: String,
    pub data_dir: String,
    pub version: String,
    pub ingress_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn private_json_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ingress.json");
        fs::write(&path, "old contents").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        }

        let expected = json!({"token": "test-only"});
        write_private_json(&path, &expected).unwrap();
        let actual: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(actual, expected);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}
