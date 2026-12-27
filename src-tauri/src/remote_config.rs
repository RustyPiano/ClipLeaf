use crate::{updates, AppState};
use anyhow::{ensure, Result};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

const CONFIG_URL: &str = "https://clipleaf.app/config/v1.json";
const CACHE_FILE: &str = "remote-config-v1.json";
const MAX_BYTES: usize = 16 * 1024;

#[derive(Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct RemoteConfig {
    announcement: Option<Announcement>,
    #[ts(inline)]
    pub features: Features,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    pub phone_link: bool,
    pub device_sync: bool,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
struct Announcement {
    id: String,
    enabled: bool,
    versions: Option<String>,
    platforms: Option<Vec<String>>,
    rollout: u8,
    expires_at: Option<String>,
    #[ts(inline)]
    title: Title,
    #[ts(inline)]
    action: Option<Action>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, TS)]
struct Title {
    #[serde(rename = "zh-CN")]
    zh: String,
    en: String,
}

#[derive(Clone, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
enum Action {
    ViewBeta,
}

fn parse(json: &str, version: &Version, platform: &str) -> Result<RemoteConfig> {
    ensure!(json.len() <= MAX_BYTES, "Config too large");
    let mut config: RemoteConfig = serde_json::from_str(json)?;
    if let Some(a) = &config.announcement {
        ensure!(
            !a.id.trim().is_empty() && a.id.len() <= 80,
            "Invalid announcement ID"
        );
        ensure!(a.rollout <= 100, "Invalid rollout");
        for title in [&a.title.zh, &a.title.en] {
            ensure!(
                !title.trim().is_empty()
                    && title.chars().count() <= 120
                    && !title.contains(char::is_control),
                "Invalid announcement title"
            );
        }
        if let Some(date) = &a.expires_at {
            chrono::DateTime::parse_from_rfc3339(date)?;
        }
        let versions = a.versions.as_deref().map(VersionReq::parse).transpose()?;
        if !a.enabled
            || a.rollout == 0
            || versions.is_some_and(|v| !v.matches(version))
            || a.platforms
                .as_ref()
                .is_some_and(|list| !list.iter().any(|os| os == platform))
        {
            config.announcement = None;
        }
    }
    Ok(config)
}

pub fn load(app: &AppHandle) -> RemoteConfig {
    let cached = updates::read_cache(app, CACHE_FILE).and_then(|json| {
        json.map(|json| parse(&json, &app.package_info().version, std::env::consts::OS))
            .transpose()
    });
    match cached {
        Ok(Some(config)) => return config,
        Ok(None) => {}
        Err(e) => log::warn!("Ignoring cached remote config: {e}"),
    }
    RemoteConfig {
        announcement: None,
        features: Features {
            phone_link: true,
            device_sync: true,
        },
    }
}

pub async fn refresh(app: &AppHandle) -> Result<()> {
    let json = updates::download_json(app, CONFIG_URL, MAX_BYTES).await?;
    let config = parse(&json, &app.package_info().version, std::env::consts::OS)?;
    updates::save_cache(app, CACHE_FILE, json).await?;
    let state = app.state::<AppState>();
    let previous = {
        let mut current = state.remote_config.lock().unwrap();
        if *current == config {
            return Ok(());
        }
        std::mem::replace(&mut *current, config.clone())
    };
    if previous.features.phone_link && !config.features.phone_link {
        app.state::<crate::phone::Service>().shutdown();
    }
    if previous.features.device_sync != config.features.device_sync {
        state.sync.set_enabled(config.features.device_sync);
    }
    app.emit("update-status", updates::status(app))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notices_match_the_installed_version_and_platform_without_changing_flags() {
        let mut file = json!({
            "announcement": {
                "id": "beta", "enabled": true, "rollout": 20, "action": "viewBeta",
                "title": {"zh-CN": "试用", "en": "Try Beta"},
                "versions": ">=2.10.5, <3.0.0", "platforms": ["macos"]
            },
            "features": {"phoneLink": false, "deviceSync": true}
        });
        for (version, os, visible) in [
            ("2.10.4", "macos", false),
            ("2.10.5", "macos", true),
            ("2.10.5", "windows", false),
            ("3.0.0-beta.1", "macos", false),
            ("3.0.0", "macos", false),
        ] {
            let config = parse(&file.to_string(), &version.parse().unwrap(), os).unwrap();
            assert_eq!(config.announcement.is_some(), visible);
            assert!(!config.features.phone_link && config.features.device_sync);
        }
        let version = Version::new(2, 10, 5);
        let typo = file.to_string().replace("versions", "version");
        assert!(parse(&typo, &version, "macos").is_err());
        file["announcement"]["enabled"] = json!(false);
        assert!(parse(&file.to_string(), &version, "macos")
            .unwrap()
            .announcement
            .is_none());
        file["announcement"]["action"] = json!("https://example.org");
        assert!(parse(&file.to_string(), &version, "macos").is_err());
    }

    #[test]
    fn published_config_parses() {
        parse(
            include_str!("../../config/v1.json"),
            &Version::new(3, 0, 0),
            "linux",
        )
        .unwrap();
    }
}
