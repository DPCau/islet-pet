use super::*;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub exists: bool,
    pub readable: bool,
    pub writable: bool,
    pub valid: bool,
    pub disabled: Option<bool>,
    pub current: bool,
    pub approval_hint: Option<&'static str>,
    pub version_warning: Option<&'static str>,
    pub issue: Option<&'static str>,
    #[serde(skip)]
    pub events: Vec<&'static str>,
    pub version: Option<String>,
}

fn can_write(path: &Path, directory: bool) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if meta.is_dir() != directory || meta.permissions().readonly() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        let mode = if directory {
            libc::W_OK | libc::X_OK
        } else {
            libc::W_OK
        };
        // SAFETY: name is NUL terminated and lives through the access call.
        unsafe { libc::access(name.as_ptr(), mode) == 0 }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

// Read only the user's state for our own permission handler. A stored hash
// is a hint, never proof that the current command is trusted or loaded.
fn codex_state(home: &Path, doc: &Value) -> Option<(bool, Option<&'static str>)> {
    let path = home.join(".codex/config.toml");
    let config: toml::Table = if path.try_exists().ok()? {
        toml::from_str(&fs::read_to_string(path).ok()?).ok()?
    } else {
        toml::Table::new()
    };
    if let Some(features) = config.get("features") {
        if let Some(enabled) = features
            .get("hooks")
            .or_else(|| features.get("codex_hooks"))
        {
            if !enabled.as_bool()? {
                return Some((true, None));
            }
        }
    }
    let source = home.join(".codex/hooks.json");
    let canonical = source.canonicalize().unwrap_or_else(|_| source.clone());
    let states = config.get("hooks").and_then(|h| h.get("state"));
    for (g, group) in doc["hooks"][EVENT_PERMISSION_REQUEST]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        for (h, entry) in group["hooks"].as_array().into_iter().flatten().enumerate() {
            if entry["command"].as_str().and_then(marked_host) != Some("codex") {
                continue;
            }
            let state = [&source, &canonical].into_iter().find_map(|file| {
                let key = format!("{}:permission_request:{g}:{h}", file.display());
                let table = states?;
                table.get(&key).or_else(|| table.get(format!("file:{key}")))
            });
            if let Some(state) = state {
                if state.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
                    return Some((true, Some("PermissionRequest 已禁用，请在 /hooks 中启用")));
                }
                if state
                    .get("trusted_hash")
                    .or_else(|| state.get("trusted_content_hash"))
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty())
                {
                    return Some((
                        false,
                        Some("找到审批条目的信任记录，请在 /hooks 核对当前命令"),
                    ));
                }
            }
            return Some((false, Some("未找到审批条目的信任记录，请在 /hooks 审核")));
        }
    }
    Some((false, None))
}

pub(super) fn hooks_disabled(home: &Path, host: HostId, document: &Value) -> Option<bool> {
    if document["disableAllHooks"] == true
        || document.pointer("/hooksConfig/enabled") == Some(&Value::Bool(false))
    {
        return Some(true);
    }
    if host == HostId::Codex {
        return Some(codex_state(home, document)?.0);
    }
    Some(false)
}

fn version_hint(home: &Path, host: HostId) -> Option<String> {
    let (path, key) = match host {
        HostId::ClaudeCode => (".claude.json", "lastVersion"),
        HostId::WorkbuddyCli => (".codebuddy.json", "lastVersion"),
        HostId::Codex => (".codex/version.json", "current_version"),
        HostId::Gemini => (".gemini/version.json", "currentVersion"),
        _ => return None,
    };
    let value = read_json_if_exists(&home.join(path)).ok()??;
    let version = value[key].as_str()?;
    (version.len() <= 48
        && version.contains('.')
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b)))
    .then(|| version.into())
}

/// Read-only probe. Rebuild the desired managed entries in memory to catch
/// invalid shapes, outdated paths, missing events and partially edited groups.
pub fn preflight(home: &Path, raw: &HostDescriptor, shim: &str) -> Preflight {
    let Some(spec) = parse_host_id(&raw.id).and_then(spec_for) else {
        return Preflight::default();
    };
    let mut result = Preflight {
        events: spec.events.to_vec(),
        ..Default::default()
    };
    if spec.id == HostId::Antigravity && raw.interactive {
        result.events.push(EVENT_PRE_TOOL_USE);
    }
    if !raw.detected {
        return result;
    }
    result.version = version_hint(home, spec.id);
    if spec.id == HostId::WorkbuddyCli {
        if let Some(version) = result.version.as_deref() {
            let mut parts = version
                .trim_start_matches('v')
                .split('.')
                .map(|s| s.parse::<u32>().ok());
            if let (Some(Some(major)), Some(Some(minor))) = (parts.next(), parts.next()) {
                if (major, minor) < (1, 16) {
                    result.version_warning =
                        Some("记录的版本低于 1.16，请升级 CodeBuddy CLI 并确认 Hook 支持");
                }
            }
        }
    }
    let Some(path) = raw.config_path.as_deref().map(Path::new) else {
        return result;
    };
    result.exists = path.try_exists().unwrap_or(true);
    if spec.kind != ConfigKind::DshReadOnly {
        result.writable = !path.is_symlink()
            && (!result.exists || can_write(path, false))
            && path
                .ancestors()
                .skip(1)
                .find(|dir| dir.exists())
                .is_some_and(|dir| can_write(dir, true));
    }
    let mut config = match read_json_if_exists(path) {
        Ok(Some(doc)) => {
            result.readable = true;
            doc
        }
        Ok(None) => serde_json::json!({}),
        Err(HostError::InvalidJson { .. }) => {
            result.readable = true;
            result.issue = Some("配置 JSON 无法解析，请修复后重新检测");
            return result;
        }
        Err(_) => {
            result.issue = Some("无法读取配置，请检查文件权限");
            return result;
        }
    };
    if spec.kind == ConfigKind::DshReadOnly {
        result.valid = result.exists && config.is_object();
        result.disabled = config
            .pointer("/dsh/profile/bundles")
            .and_then(Value::as_array)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry["name"] == "dsh-islet-pet-bridge")
            })
            .and_then(|entry| entry["enabled"].as_bool())
            .map(|enabled| !enabled);
        if result.disabled == Some(true) {
            result.issue = Some("桥接插件已禁用，请在 DeepSeek Harness 中启用并重载");
        }
        return result;
    }
    result.disabled = hooks_disabled(home, spec.id, &config);
    if spec.id == HostId::Codex {
        result.approval_hint = codex_state(home, &config).and_then(|(_, hint)| hint);
    }
    let original = config.clone();
    let command = hook_command(shim, spec.id, false);
    let interactive = raw.interactive.then(|| hook_command(shim, spec.id, true));
    let merged = match spec.kind {
        ConfigKind::CommonHooks => {
            merge_common_config(&mut config, spec, true, &command, interactive.as_deref())
        }
        ConfigKind::Antigravity => {
            merge_antigravity_config(&mut config, true, &command, interactive.as_deref())
        }
        ConfigKind::DshReadOnly => unreachable!(),
    };
    result.valid = merged.is_ok();
    result.current = raw.installed && !shim.is_empty() && config == original && result.valid;
    result.issue = if !result.valid {
        Some("Hook 结构异常或存在同名条目，请检查配置")
    } else if path.is_symlink() {
        Some("配置文件是符号链接，请手动管理")
    } else if !result.writable {
        Some("配置或所在目录不可写，请检查文件权限")
    } else if result.disabled.is_none() {
        Some("无法解析 Codex 配置，请检查 config.toml")
    } else if result.disabled == Some(true) {
        Some("宿主已禁用 Hook，请在宿主中启用后重新检测")
    } else if shim.is_empty() {
        Some("找不到可执行的 islet-hook，请检查应用安装位置")
    } else if raw.installed && !result.current {
        Some("Hook 路径或条目已变化，请更新配置并在宿主中重新确认")
    } else {
        None
    };
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modes_round_trip_for_all_hook_hosts_and_detect_stale_commands() {
        for spec in HOST_SPECS
            .iter()
            .filter(|spec| spec.kind != ConfigKind::DshReadOnly)
        {
            let temp = tempfile::tempdir().unwrap();
            let home = temp.path();
            let path = host_config_path(home, spec.id).unwrap();
            let backups = home.join("backups");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let original = if spec.kind == ConfigKind::Antigravity {
                json!({"other":{}})
            } else {
                json!({"hooks":{"SessionStart":[{"hooks":[{"command":"other"}]}]}})
            };
            fs::write(&path, original.to_string()).unwrap();
            let before = descriptor_for(home, spec);
            let report = preflight(home, &before, "shim");
            assert!(report.readable && report.writable && report.valid && !report.current);
            assert!(!before.interactive && !backups.exists());
            let installed = set_enabled(home, spec.id, true, "shim", &backups).unwrap();
            assert!(!installed.interactive && preflight(home, &installed, "shim").current);
            let active = set_mode(home, spec.id, true, true, "shim", &backups).unwrap();
            assert!(active.interactive, "{}", spec.name);
            assert!(preflight(home, &active, "shim").current);
            assert!(!preflight(home, &active, "moved").current);
            let config = read_json_if_exists(&path).unwrap().unwrap();
            let hooks = if spec.kind == ConfigKind::Antigravity {
                &config[ISLET_MARKER]
            } else {
                &config["hooks"]
            };
            for event in interactive_events(spec.id) {
                let entry = &hooks[*event][0]["hooks"][0];
                assert_eq!(
                    entry["timeout"],
                    if spec.id == HostId::Gemini { 65000 } else { 65 }
                );
                assert!(entry["command"].as_str().unwrap().contains(" --interact "));
            }
            assert!(!hooks["SessionStart"].to_string().contains("--interact"));
            set_mode(home, spec.id, true, false, "shim", &backups).unwrap();
            assert!(!interactive_configured(home, spec.id));
            set_enabled(home, spec.id, false, "", &backups).unwrap();
            assert_eq!(read_json_if_exists(&path).unwrap().unwrap(), original);
        }
    }

    #[test]
    fn preflight_checks_real_config_shape_permissions_and_host_switches_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let spec = spec_for(HostId::Codex).unwrap();
        let config = home.join(".codex/config.toml");
        let hooks = home.join(".codex/hooks.json");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        let inspect = || preflight(home, &descriptor_for(home, spec), "shim");
        assert!(inspect().writable && !hooks.exists());
        fs::write(&hooks, r#"{"hooks":{"Stop":{}}}"#).unwrap();
        assert!(!inspect().valid);
        fs::write(&hooks, "{").unwrap();
        assert!(inspect().readable && !inspect().valid);
        fs::write(&hooks, "{}").unwrap();
        set_mode(home, spec.id, true, true, "shim", &home.join("backup")).unwrap();
        let original = fs::read(&hooks).unwrap();
        fs::write(&config, "[features]\nhooks = false\n").unwrap();
        assert_eq!(inspect().disabled, Some(true));
        assert!(!interactive_configured(home, spec.id));
        fs::write(&config, "[invalid").unwrap();
        assert_eq!(inspect().disabled, None);
        assert!(!interactive_configured(home, spec.id));
        fs::write(&config, "[features]\nhooks = true\n").unwrap();
        assert!(interactive_configured(home, spec.id));
        let permissions = hooks.metadata().unwrap().permissions();
        let mut readonly = permissions.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&hooks, readonly).unwrap();
        assert!(!inspect().writable);
        fs::set_permissions(&hooks, permissions).unwrap();
        assert_eq!(fs::read(hooks).unwrap(), original);
    }

    #[test]
    fn codex_tracks_only_the_managed_permission_slot_and_preserves_hook_order() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let hooks = home.join(".codex/hooks.json");
        let config = home.join(".codex/config.toml");
        fs::create_dir_all(hooks.parent().unwrap()).unwrap();
        let spec = spec_for(HostId::Codex).unwrap();
        let inspect = || preflight(home, &descriptor_for(home, spec), "shim");
        set_mode(home, spec.id, true, true, "shim", &home.join("bak")).unwrap();
        let mut doc = read_json_if_exists(&hooks).unwrap().unwrap();
        doc["hooks"]["PermissionRequest"]
            .as_array_mut()
            .unwrap()
            .push(common_hook_group("other"));
        fs::write(&hooks, doc.to_string()).unwrap();
        assert!(inspect().current);
        let state = |index, flag| {
            format!(
                "[hooks.state.'{}:permission_request:{index}:0']\nenabled = {flag}\n",
                hooks.display()
            )
        };
        fs::write(&config, state(1, false)).unwrap();
        assert!(interactive_configured(home, spec.id));
        fs::write(&config, state(0, false)).unwrap();
        assert_eq!(inspect().disabled, Some(true));
        assert!(descriptor_for(home, spec).interactive);
        assert!(!interactive_configured(home, spec.id));
        assert!(set_mode(home, spec.id, true, true, "shim", &home.join("bak")).is_err());
        set_enabled(home, spec.id, true, "shim", &home.join("bak")).unwrap();
        assert_eq!(
            read_json_if_exists(&hooks).unwrap().unwrap()["hooks"]["PermissionRequest"][1],
            common_hook_group("other")
        );
    }

    #[test]
    fn bridge_reports_the_matching_profile_and_ignores_unrelated_strings() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let spec = spec_for(HostId::Dsh).unwrap();
        let profiles = home.join(".dsh/profiles");
        fs::create_dir_all(profiles.join("desktop")).unwrap();
        fs::write(
            profiles.join("desktop/package.json"),
            r#"{"description":"dsh-islet-pet-bridge"}"#,
        )
        .unwrap();
        assert!(!descriptor_for(home, spec).installed);
        fs::create_dir_all(profiles.join("second")).unwrap();
        fs::write(
            profiles.join("second/package.json"),
            r#"{"dsh":{"profile":{"bundles":[{"name":"dsh-islet-pet-bridge","enabled":false}]}}}"#,
        )
        .unwrap();
        let raw = descriptor_for(home, spec);
        assert!(raw.installed && raw.config_path.as_ref().unwrap().contains("second"));
        assert_eq!(preflight(home, &raw, "").disabled, Some(true));
    }
}
