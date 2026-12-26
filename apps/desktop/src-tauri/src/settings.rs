//! Persistent preferences, stored at `~/.islet-pet/settings.json`.

use crate::display::IslandDisplaySettings;
use crate::locale::{self, Language};
use crate::updates::UpdateProxy;
use islet_core::HostId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ISLAND_ICON_HOSTS: [HostId; 8] = [
    HostId::ClaudeCode,
    HostId::Codex,
    HostId::Workbuddy,
    HostId::WorkbuddyCli,
    HostId::Antigravity,
    HostId::Gemini,
    HostId::Dsh,
    HostId::Generic,
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandMotion {
    #[default]
    Spring,
    Reduced,
    Off,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandDismissMode {
    #[default]
    OutsideClick,
    Button,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Preview,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    Auto,
    Light,
    Dark,
}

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

pub(crate) fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|value| !value.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
}

pub fn host_home() -> PathBuf {
    env_path("ISLET_PET_HOSTS_HOME")
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(deserialize_with = "locale::deserialize_saved_language")]
    pub language: Language,
    pub appearance: Appearance,
    pub update_proxy: UpdateProxy,
    pub update_channel: UpdateChannel,
    pub auto_update_check: bool,
    pub last_update_check_ms: Option<i64>,
    pub dock_visible: bool,
    pub menu_bar_icon: bool,
    pub island_enabled: bool,
    pub pet_enabled: bool,
    pub pet_id: String,
    pub pet_scale: f64,
    pub pet_bubble_font_size: u8,
    pub pet_status_font_size: u8,
    pub reduced_motion: bool,
    pub sound_enabled: bool,
    pub island_top_offset: f64,
    pub island_idle_hidden: bool,
    pub island_dismiss_mode: IslandDismissMode,
    pub island_motion: Option<IslandMotion>,
    pub island_follow_system_motion: bool,
    pub island_disable_motion_on_low_power: bool,
    pub island_show_agent_icons: bool,
    pub island_icon_hosts: Vec<HostId>,
    pub island_rotation_seconds: u8,
    pub island_displays: BTreeMap<String, IslandDisplaySettings>,
    pub pet_x: Option<f64>,
    pub pet_y: Option<f64>,
    pub ingress_port: u16,
    pub codex_app_server_interactions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            appearance: Appearance::Auto,
            update_proxy: UpdateProxy::default(),
            update_channel: UpdateChannel::Stable,
            auto_update_check: true,
            last_update_check_ms: None,
            dock_visible: true,
            menu_bar_icon: false,
            island_enabled: true,
            pet_enabled: true,
            pet_id: crate::pets::BUILTIN_ID.into(),
            pet_scale: 1.0,
            pet_bubble_font_size: 11,
            pet_status_font_size: 8,
            reduced_motion: false,
            sound_enabled: false,
            island_top_offset: 8.0,
            island_idle_hidden: false,
            island_dismiss_mode: IslandDismissMode::default(),
            island_motion: None,
            island_follow_system_motion: true,
            island_disable_motion_on_low_power: true,
            island_show_agent_icons: true,
            island_icon_hosts: ISLAND_ICON_HOSTS.to_vec(),
            island_rotation_seconds: 5,
            island_displays: BTreeMap::new(),
            pet_x: None,
            pet_y: None,
            ingress_port: 47321,
            codex_app_server_interactions: false,
        }
    }
}

impl Settings {
    pub fn effective_island_motion(&self, system_reduced: bool, low_power: bool) -> IslandMotion {
        let selected = self.island_motion.unwrap_or_default();
        if selected == IslandMotion::Off || (low_power && self.island_disable_motion_on_low_power) {
            IslandMotion::Off
        } else if selected == IslandMotion::Reduced
            || (system_reduced && self.island_follow_system_motion)
        {
            IslandMotion::Reduced
        } else {
            IslandMotion::Spring
        }
    }

    pub fn sanitize(mut self) -> Self {
        self.pet_scale = self.pet_scale.clamp(0.6, 1.6);
        self.pet_bubble_font_size = self.pet_bubble_font_size.clamp(10, 20);
        self.pet_status_font_size = self.pet_status_font_size.clamp(8, 16);
        self.island_top_offset = self.island_top_offset.clamp(0.0, 240.0);
        self.island_rotation_seconds = self.island_rotation_seconds.clamp(2, 30);
        self.island_icon_hosts = ISLAND_ICON_HOSTS
            .into_iter()
            .filter(|host| self.island_icon_hosts.contains(host))
            .collect();
        for display in self.island_displays.values_mut() {
            display.sanitize();
        }
        if self.ingress_port < 1024 {
            self.ingress_port = 47321;
        }
        if self.pet_id.trim().is_empty() || self.pet_id == crate::pets::LEGACY_BUILTIN_ID {
            self.pet_id = crate::pets::BUILTIN_ID.into();
        }
        self
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsPatch {
    pub language: Option<Language>,
    pub appearance: Option<Appearance>,
    pub update_proxy: Option<UpdateProxy>,
    pub update_channel: Option<UpdateChannel>,
    pub auto_update_check: Option<bool>,
    pub dock_visible: Option<bool>,
    pub menu_bar_icon: Option<bool>,
    pub island_enabled: Option<bool>,
    pub pet_enabled: Option<bool>,
    pub pet_id: Option<String>,
    pub pet_scale: Option<f64>,
    pub pet_bubble_font_size: Option<u8>,
    pub pet_status_font_size: Option<u8>,
    pub reduced_motion: Option<bool>,
    pub sound_enabled: Option<bool>,
    pub island_top_offset: Option<f64>,
    pub island_idle_hidden: Option<bool>,
    pub island_dismiss_mode: Option<IslandDismissMode>,
    pub island_motion: Option<IslandMotion>,
    pub island_follow_system_motion: Option<bool>,
    pub island_disable_motion_on_low_power: Option<bool>,
    pub island_show_agent_icons: Option<bool>,
    pub island_icon_hosts: Option<Vec<HostId>>,
    pub island_rotation_seconds: Option<u8>,
    pub ingress_port: Option<u16>,
    pub codex_app_server_interactions: Option<bool>,
}

impl SettingsPatch {
    fn apply(self, current: &mut Settings) {
        macro_rules! update_fields {
            ($($field:ident),* $(,)?) => { $(
                if let Some(value) = self.$field {
                    current.$field = value;
                }
            )* };
        }
        update_fields!(
            language,
            appearance,
            update_proxy,
            update_channel,
            auto_update_check,
            dock_visible,
            menu_bar_icon,
            island_enabled,
            pet_enabled,
            pet_id,
            pet_scale,
            pet_bubble_font_size,
            pet_status_font_size,
            reduced_motion,
            sound_enabled,
            island_top_offset,
            island_idle_hidden,
            island_dismiss_mode,
            island_follow_system_motion,
            island_disable_motion_on_low_power,
            island_show_agent_icons,
            island_icon_hosts,
            island_rotation_seconds,
            ingress_port,
            codex_app_server_interactions,
        );
        if let Some(motion) = self.island_motion {
            current.island_motion = Some(motion);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub system_language: Language,
    pub revision: u64,
    #[serde(flatten)]
    pub settings: Settings,
}

pub struct SettingsStore {
    path: PathBuf,
    inner: Mutex<SettingsView>,
}

impl SettingsStore {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let mut settings = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .unwrap_or_default()
            .sanitize();
        settings
            .island_motion
            .get_or_insert(if settings.reduced_motion {
                IslandMotion::Reduced
            } else {
                IslandMotion::Spring
            });
        Self {
            path,
            inner: Mutex::new(SettingsView {
                revision: 1,
                system_language: locale::system_language(),
                settings,
            }),
        }
    }

    pub fn get(&self) -> SettingsView {
        self.inner.lock().unwrap().clone()
    }

    pub fn patch(&self, patch: SettingsPatch) -> io::Result<SettingsView> {
        if let Some(proxy) = &patch.update_proxy {
            proxy
                .validate()
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        }
        self.update(|current| patch.apply(current))
    }

    pub fn record_update_check(&self, now: i64) -> io::Result<SettingsView> {
        self.update(|current| current.last_update_check_ms = Some(now))
    }

    pub fn save_display(
        &self,
        id: String,
        patch: IslandDisplaySettings,
        reset_geometry: bool,
    ) -> io::Result<SettingsView> {
        self.update(|current| {
            let display = current.island_displays.entry(id).or_default();
            if reset_geometry {
                *display = IslandDisplaySettings {
                    visible: display.visible,
                    expand_mode: display.expand_mode,
                    shrink_delay_ms: display.shrink_delay_ms,
                    menu_enter_delay_ms: display.menu_enter_delay_ms,
                    menu_exit_delay_ms: display.menu_exit_delay_ms,
                    menu_move_ms: display.menu_move_ms,
                    ..Default::default()
                };
            }
            display.patch(patch);
        })
    }

    pub fn save_pet_position(&self, x: f64, y: f64) -> io::Result<SettingsView> {
        self.update(|current| {
            current.pet_x = Some(x);
            current.pet_y = Some(y);
        })
    }

    fn update(&self, edit: impl FnOnce(&mut Settings)) -> io::Result<SettingsView> {
        let mut current = self.inner.lock().unwrap();
        let mut settings = current.settings.clone();
        edit(&mut settings);
        let settings = settings.sanitize();
        write_private_json(&self.path, &settings)?;
        current.revision += 1;
        current.settings = settings;
        Ok(current.clone())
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
    fn language_defaults_persists_and_does_not_reset_other_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for old in [
            json!({"petEnabled": false}),
            json!({"petEnabled": false, "language": "future"}),
        ] {
            fs::write(&path, old.to_string()).unwrap();
            let store = SettingsStore::load(dir.path());
            assert_eq!(store.get().settings.language, Language::System);
            assert!(!store.get().settings.pet_enabled);
            for language in ["en", "zh-CN", "zh-TW", "ja", "system"] {
                let updated = store
                    .patch(serde_json::from_value(json!({"language":language})).unwrap())
                    .unwrap();
                let value = serde_json::to_value(updated).unwrap();
                assert_eq!(value["language"], language);
                assert_ne!(value["systemLanguage"], "system");
                let saved: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                assert_eq!(saved["language"], language);
                assert!(saved.get("systemLanguage").is_none());
                assert_eq!(saved["petEnabled"], false);
                assert_eq!(
                    SettingsStore::load(dir.path()).get().settings.language,
                    store.get().settings.language
                );
            }
            assert!(
                serde_json::from_value::<SettingsPatch>(json!({"language":"invalid"})).is_err()
            );
        }
    }

    #[test]
    fn pet_fonts_migrate_clamp_and_save_independently() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            r#"{"petScale":0.75,"petX":-38}"#,
        )
        .unwrap();
        let load = || SettingsStore::load(dir.path());
        let fonts = || {
            let saved = load().get().settings;
            assert_eq!((saved.pet_scale, saved.pet_x), (0.75, Some(-38.)));
            (saved.pet_bubble_font_size, saved.pet_status_font_size)
        };
        let save = |patch| {
            load()
                .patch(serde_json::from_value(patch).unwrap())
                .unwrap()
        };
        assert_eq!(fonts(), (11, 8));
        save(json!({"petBubbleFontSize": 18}));
        assert_eq!(fonts(), (18, 8));
        save(json!({"petStatusFontSize": 15}));
        assert_eq!(fonts(), (18, 15));
        save(json!({"petBubbleFontSize": 0, "petStatusFontSize": 255}));
        assert_eq!(fonts(), (10, 16));
        save(json!({"petBubbleFontSize": 255, "petStatusFontSize": 0}));
        assert_eq!(fonts(), (20, 8));
    }

    #[test]
    fn appearance_and_proxy_migrate_and_persist_without_touching_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, json!({"petEnabled": false}).to_string()).unwrap();
        let store = SettingsStore::load(dir.path());
        assert_eq!(store.get().settings.appearance, Appearance::Auto);
        assert_eq!(store.get().settings.update_proxy, UpdateProxy::default());
        for theme in ["dark", "light", "auto"] {
            let patch = json!({"appearance":theme, "updateProxy":{"mode":"manual","address":"http://127.0.0.1:7897"}});
            store
                .patch(serde_json::from_value(patch.clone()).unwrap())
                .unwrap();
            let after = serde_json::to_value(SettingsStore::load(dir.path()).get()).unwrap();
            assert_eq!(after["appearance"], theme);
            assert_eq!(after["updateProxy"], patch["updateProxy"]);
            assert_eq!(after["petEnabled"], false);
        }
        let before = fs::read(&path).unwrap();
        let bad =
            json!({"updateProxy":{"mode":"manual","address":"http://name:secret@localhost:8888"}});
        assert!(store.patch(serde_json::from_value(bad).unwrap()).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn update_preferences_default_and_persist_without_touching_legacy_settings() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            json!({"petEnabled": false}).to_string(),
        )
        .unwrap();
        let store = SettingsStore::load(dir.path());
        assert_eq!(
            store.get().settings.update_channel,
            crate::settings::UpdateChannel::Stable
        );
        assert!(store.get().settings.auto_update_check);
        assert_eq!(store.get().settings.last_update_check_ms, None);
        let saved = store
            .patch(
                serde_json::from_value(json!({
                    "updateChannel": "preview",
                    "autoUpdateCheck": false
                }))
                .unwrap(),
            )
            .unwrap();
        assert_eq!(
            saved.settings.update_channel,
            crate::settings::UpdateChannel::Preview
        );
        assert!(!saved.settings.auto_update_check);
        assert!(
            serde_json::from_value::<SettingsPatch>(json!({"lastUpdateCheckMs":1234})).is_err()
        );
        store.record_update_check(1234).unwrap();
        assert_eq!(
            SettingsStore::load(dir.path())
                .get()
                .settings
                .last_update_check_ms,
            Some(1234)
        );
        assert!(!saved.settings.pet_enabled);
    }

    #[test]
    fn application_entry_preferences_default_for_legacy_files_and_persist_together() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, json!({"petEnabled": false}).to_string()).unwrap();
        let store = SettingsStore::load(dir.path());
        let initial = store.get().settings;
        assert!(initial.dock_visible);
        assert!(!initial.menu_bar_icon);

        let saved = store
            .patch(
                serde_json::from_value(json!({
                    "dockVisible": false,
                    "menuBarIcon": true
                }))
                .unwrap(),
            )
            .unwrap();
        assert!(!saved.settings.dock_visible);
        assert!(saved.settings.menu_bar_icon);
        assert!(!saved.settings.pet_enabled);

        let reloaded = SettingsStore::load(dir.path()).get().settings;
        assert!(!reloaded.dock_visible);
        assert!(reloaded.menu_bar_icon);
        assert!(!reloaded.pet_enabled);
    }

    #[test]
    fn dismissal_mode_migrates_and_persists_independently_of_expand_mode() {
        use crate::display::IslandExpandMode;
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("settings.json"),
            json!({"islandDisplays": {"screen": {"expandMode": "click"}}, "dockVisible": false})
                .to_string(),
        )
        .unwrap();
        let store = SettingsStore::load(dir.path());
        assert_eq!(
            store.get().settings.island_dismiss_mode,
            IslandDismissMode::OutsideClick
        );
        for (value, expected) in [
            ("button", IslandDismissMode::Button),
            ("outsideClick", IslandDismissMode::OutsideClick),
        ] {
            let saved = store
                .patch(serde_json::from_value(json!({"islandDismissMode": value})).unwrap())
                .unwrap();
            assert_eq!(saved.settings.island_dismiss_mode, expected);
            let reloaded = SettingsStore::load(dir.path()).get().settings;
            assert_eq!(reloaded.island_dismiss_mode, expected);
            assert_eq!(
                reloaded.island_displays["screen"].expand_mode,
                Some(IslandExpandMode::Click)
            );
            assert!(!reloaded.dock_visible);
        }
        assert!(
            serde_json::from_value::<SettingsPatch>(json!({"islandDismissMode": "invalid"}))
                .is_err()
        );
    }

    #[test]
    fn legacy_reduced_motion_sets_the_initial_island_preference() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        for (legacy, initial) in [(true, IslandMotion::Reduced), (false, IslandMotion::Spring)] {
            fs::write(&settings_path, json!({"reducedMotion": legacy}).to_string()).unwrap();
            let store = SettingsStore::load(dir.path());
            let prefs = store.get().settings;
            assert_eq!(prefs.island_motion, Some(initial));
            assert!(prefs.island_follow_system_motion && prefs.island_disable_motion_on_low_power);
            store
                .patch(serde_json::from_value(json!({"islandMotion": "off"})).unwrap())
                .unwrap();
            let prefs = SettingsStore::load(dir.path()).get().settings;
            assert_eq!(prefs.island_motion, Some(IslandMotion::Off));
            assert_eq!(prefs.reduced_motion, legacy);
        }
    }

    #[test]
    fn effective_motion_preserves_the_selection_across_system_state_changes() {
        use IslandMotion::{Off, Reduced, Spring};
        let mut prefs = Settings::default();
        assert_eq!(prefs.effective_island_motion(false, false), Spring);
        assert_eq!(prefs.effective_island_motion(true, false), Reduced);
        assert_eq!(prefs.effective_island_motion(true, true), Off);
        assert_eq!(prefs.effective_island_motion(false, false), Spring);

        prefs.island_follow_system_motion = false;
        assert_eq!(prefs.effective_island_motion(true, false), Spring);
        assert_eq!(prefs.effective_island_motion(true, true), Off);
        prefs.island_disable_motion_on_low_power = false;
        assert_eq!(prefs.effective_island_motion(true, true), Spring);

        prefs.island_motion = Some(Reduced);
        assert_eq!(prefs.effective_island_motion(false, true), Reduced);
        prefs.island_motion = Some(Off);
        assert_eq!(prefs.effective_island_motion(false, false), Off);
    }

    #[test]
    fn partial_updates_keep_other_preferences_and_drag_coordinates() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path());
        let dragged = store.save_pet_position(-140.0, 220.0).unwrap();
        let scale = store
            .patch(serde_json::from_value(json!({"petScale": 2.0})).unwrap())
            .unwrap();
        assert_eq!(scale.settings.pet_scale, 1.6);
        assert_eq!(scale.settings.pet_x, Some(-140.0));
        let hidden = store
            .patch(serde_json::from_value(json!({"petEnabled": false})).unwrap())
            .unwrap();
        let moved = store.save_pet_position(90.0, 210.0).unwrap();
        assert!(dragged.revision < scale.revision && scale.revision < hidden.revision);
        assert!(moved.revision > hidden.revision);
        assert!(serde_json::from_value::<SettingsPatch>(json!({"petX": 0})).is_err());

        let reloaded = SettingsStore::load(dir.path()).get();
        assert_eq!(reloaded.settings.pet_x, Some(90.0));
        assert_eq!(reloaded.settings.pet_y, Some(210.0));
        assert_eq!(reloaded.settings.pet_scale, 1.6);
        assert!(!reloaded.settings.pet_enabled);
        let disk: serde_json::Value =
            serde_json::from_slice(&fs::read(&store.path).unwrap()).unwrap();
        assert!(disk.get("revision").is_none());
    }

    #[test]
    fn display_updates_and_geometry_reset_keep_per_screen_choices() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path());
        let patch = |value| serde_json::from_value(value).unwrap();
        store
            .save_display(
                "internal".into(),
                patch(json!({"expandMode": "click", "wing": 80})),
                false,
            )
            .unwrap();
        store
            .save_display(
                "external".into(),
                patch(json!({"visible": false, "width": 220})),
                false,
            )
            .unwrap();
        store
            .save_display("internal".into(), patch(json!({"offset": 300})), false)
            .unwrap();
        let before = store.get();
        assert_eq!(before.settings.island_displays["internal"].wing, Some(80.));
        assert_eq!(
            before.settings.island_displays["internal"].offset,
            Some(160.)
        );
        store
            .save_display("internal".into(), Default::default(), true)
            .unwrap();
        let reloaded = SettingsStore::load(dir.path()).get();
        let displays = reloaded.settings.island_displays;
        assert_eq!(
            displays["internal"].expand_mode,
            Some(crate::display::IslandExpandMode::Click)
        );
        assert_eq!(displays["internal"].wing, None);
        assert_eq!(displays["internal"].offset, None);
        assert_eq!(displays["external"].visible, Some(false));
        assert_eq!(displays["external"].width, Some(220.));
    }

    #[test]
    fn per_display_timing_and_width_survive_reload_and_geometry_reset() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path());
        let save = |id: &str, patch, reset| {
            store
                .save_display(id.into(), serde_json::from_value(patch).unwrap(), reset)
                .unwrap();
        };
        save("outer", json!({"width":182}), false);
        assert_eq!(
            store.get().settings.island_displays["outer"].width_limits(),
            None
        );
        save(
            "outer",
            json!({
                "adaptiveWidth":true, "minWidth":112, "maxWidth":260, "menuGap":16,
                "menuEnterDelayMs":150, "menuExitDelayMs":650, "menuMoveMs":520, "shrinkDelayMs":950
            }),
            false,
        );
        save("inner", json!({"menuMoveMs":0, "menuExitDelayMs":0}), false);
        let reload = || {
            SettingsStore::load(dir.path())
                .get()
                .settings
                .island_displays
        };
        let displays = reload();
        let screen = &displays["outer"];
        assert_eq!(screen.width_limits(), Some((112., 260.)));
        assert_eq!(screen.menu_gap, Some(16.));
        assert_eq!(displays["inner"].menu_move_ms, Some(0));
        assert_eq!(displays["inner"].menu_exit_delay_ms, Some(0));
        save("outer", json!({"adaptiveWidth":false}), false);
        let fixed = &reload()["outer"];
        assert_eq!(fixed.width_limits(), None);
        assert_eq!(fixed.width, Some(182.));
        save("outer", json!({}), true);
        let reset = &reload()["outer"];
        assert_eq!(reset.width_limits(), Some((144., 280.)));
        assert_eq!(reset.width, None);
        assert_eq!(reset.menu_gap, None);
        assert_eq!(reset.shrink_delay_ms, Some(950));
        assert_eq!(reset.menu_enter_delay_ms, Some(150));
        assert_eq!(reset.menu_exit_delay_ms, Some(650));
        assert_eq!(reset.menu_move_ms, Some(520));
    }

    #[test]
    fn adaptive_limits_and_timing_are_sanitized_before_persisting() {
        let mut prefs: IslandDisplaySettings = serde_json::from_value(json!({
            "minWidth": 520, "maxWidth": 42, "menuGap": 100,
            "menuEnterDelayMs": 6000, "menuExitDelayMs": 6000, "menuMoveMs": 6000, "shrinkDelayMs": 6000
        })).unwrap();
        prefs.sanitize();
        assert_eq!(prefs.width_limits(), Some((480., 480.)));
        assert_eq!(prefs.menu_gap, Some(32.));
        assert_eq!(prefs.menu_enter_delay_ms, Some(1000));
        assert_eq!(prefs.menu_exit_delay_ms, Some(2000));
        assert_eq!(prefs.menu_move_ms, Some(1000));
        assert_eq!(prefs.shrink_delay_ms, Some(3000));
        prefs.min_width = None;
        prefs.max_width = Some(60.);
        prefs.sanitize();
        assert_eq!(prefs.width_limits(), Some((80., 80.)));
    }

    #[test]
    fn legacy_auto_expand_is_ignored_without_losing_preferences() {
        use crate::display::IslandExpandMode;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            json!({
                "islandIdleHidden": true,
                "islandDisplays": {
                    "internal": { "autoExpand": true, "width": 195 },
                    "external": { "autoExpand": false, "visible": false }
                }
            })
            .to_string(),
        )
        .unwrap();
        let store = SettingsStore::load(dir.path());
        let current = store.get().settings;
        assert!(current.island_idle_hidden);
        assert_eq!(current.island_displays["internal"].width, Some(195.));
        assert_eq!(current.island_displays["external"].visible, Some(false));
        assert!(current
            .island_displays
            .values()
            .all(|screen| screen.expand_mode.unwrap_or_default() == IslandExpandMode::Hover));
        assert_eq!(current.island_rotation_seconds, 5);
        assert_eq!(current.island_icon_hosts, ISLAND_ICON_HOSTS);
        let patch = serde_json::from_value(json!({
            "islandShowAgentIcons": false,
            "islandRotationSeconds": 45,
            "islandIconHosts": ["codex", "codex", "dsh"]
        }))
        .unwrap();
        store.patch(patch).unwrap();
        let reloaded = SettingsStore::load(dir.path()).get().settings;
        assert!(!reloaded.island_show_agent_icons);
        assert_eq!(reloaded.island_rotation_seconds, 30);
        assert_eq!(reloaded.island_icon_hosts, [HostId::Codex, HostId::Dsh]);
        assert!(!fs::read_to_string(path).unwrap().contains("autoExpand"));
    }

    #[test]
    fn a_failed_write_leaves_the_previous_value_and_revision_intact() {
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(dir.path());
        // Replacing a directory with a settings file must fail, even as root.
        fs::create_dir(&store.path).unwrap();
        let before = store.get();
        assert!(store.save_pet_position(40.0, 60.0).is_err());
        let after = store.get();
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.settings.pet_x, None);
        assert_eq!(after.settings.pet_y, None);
    }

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
