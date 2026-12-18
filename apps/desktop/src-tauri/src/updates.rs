//! User-initiated release discovery. The only network destination is the public release feed.
use crate::{settings::APP_VERSION, state::AppState};
use reqwest::{Client, Proxy, Url};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};

const FEED: &str = "https://api.github.com/repos/DPCau/islet-pet/releases?per_page=30";
const RELEASES: &str = "https://github.com/DPCau/islet-pet/releases";
const BAD_PROXY: &str =
    "请输入有效的代理地址和端口，例如 http://127.0.0.1:7897。请勿填写账号或密码。";
const BAD_FEED: &str = "未能读取发布信息，请稍后重试。";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "mode", deny_unknown_fields)]
pub enum UpdateProxy {
    // Struct variants enforce deny_unknown_fields even when no fields are allowed.
    System {},
    Direct {},
    Manual { address: String },
}

impl Default for UpdateProxy {
    fn default() -> Self {
        Self::System {}
    }
}

fn manual_proxy(address: &str) -> Result<Proxy, &'static str> {
    let (scheme, host_port) = address.split_once("://").unwrap_or(("http", address));
    let host_port = host_port.strip_suffix('/').unwrap_or(host_port);
    if !matches!(scheme, "http" | "https" | "socks5" | "socks5h")
        || host_port.len() > 300
        || host_port.contains(['@', '/', '\\', '?', '#', '%'])
        || host_port
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(BAD_PROXY);
    }
    // Check the explicit port before URL parsing normalizes default ports away.
    let (host, port) = host_port.rsplit_once(':').ok_or(BAD_PROXY)?;
    if host.is_empty() || !matches!(port.parse::<u16>(), Ok(1..)) {
        return Err(BAD_PROXY);
    }
    let url = Url::parse(&format!("{scheme}://{host_port}")).map_err(|_| BAD_PROXY)?;
    // The proxy matcher uses HTTP URI syntax even for SOCKS. Do not let an
    // unrepresentable manual address silently turn into a direct connection.
    if url.host().is_none() || url.as_str().parse::<axum::http::Uri>().is_err() {
        return Err(BAD_PROXY);
    }
    Proxy::all(url).map_err(|_| BAD_PROXY)
}

impl UpdateProxy {
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Self::Manual { address } = self {
            manual_proxy(address)?;
        }
        Ok(())
    }

    fn client(&self) -> Result<Client, &'static str> {
        let builder = Client::builder()
            .https_only(true)
            .user_agent("Islet-Pet-Update-Check")
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12));
        let builder = match self {
            Self::System {} => builder,
            Self::Direct {} => builder.no_proxy(),
            Self::Manual { address } => builder.no_proxy().proxy(manual_proxy(address)?),
        };
        builder
            .build()
            .map_err(|_| "无法创建网络连接，请检查代理设置。")
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    preview: bool,
    available: bool,
}

fn version(tag: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.build.is_empty() && v.pre.is_empty()).then_some(v)
}

fn newest(bytes: &[u8], current: &str) -> Result<UpdateInfo, &'static str> {
    // The project publishes previews as ordinary vX.Y.Z tags flagged prerelease on GitHub.
    let releases: Vec<Release> = serde_json::from_slice(bytes).map_err(|_| BAD_FEED)?;
    let (latest, preview) = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((version(&r.tag_name)?, r.prerelease)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .ok_or(BAD_FEED)?;
    Ok(UpdateInfo {
        available: latest > Version::parse(current).map_err(|_| BAD_FEED)?,
        version: latest.to_string(),
        preview,
    })
}

fn network_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "检查超时，请检查网络和更新代理。"
    } else {
        "无法连接 GitHub，请检查网络和更新代理。"
    }
}

async fn query(proxy: UpdateProxy) -> Result<UpdateInfo, &'static str> {
    let mut response = proxy
        .client()?
        .get(FEED)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(network_error)?;
    match response.status().as_u16() {
        200 => {}
        403 | 429 => return Err("GitHub 暂时限制了请求，请稍后重试。"),
        _ => return Err(BAD_FEED),
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if body.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(BAD_FEED);
        }
        body.extend_from_slice(&chunk);
    }
    newest(&body, APP_VERSION)
}

#[tauri::command]
pub async fn check_for_updates(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<UpdateInfo, &'static str> {
    if window.label() != "settings" {
        return Err("请从设置中检查更新。");
    }
    query(state.settings.get().settings.update_proxy).await
}

#[tauri::command]
pub async fn open_releases(
    window: tauri::WebviewWindow,
    tag: Option<String>,
) -> Result<(), &'static str> {
    if window.label() != "settings" {
        return Err("请从设置中打开发布页。");
    }
    let url = match tag {
        Some(tag) if version(&tag).is_some() => format!("{RELEASES}/tag/{tag}"),
        Some(_) => return Err(BAD_FEED),
        None => RELEASES.to_owned(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("/usr/bin/open")
            .arg(url)
            .status();
        #[cfg(target_os = "windows")]
        let result = std::process::Command::new("explorer").arg(url).status();
        #[cfg(all(unix, not(target_os = "macos")))]
        let result = std::process::Command::new("xdg-open").arg(url).status();
        result.is_ok_and(|status| status.success())
    })
    .await
    .ok()
    .filter(|ok| *ok)
    .map(|_| ())
    .ok_or("无法打开浏览器，请访问 GitHub 的 Islet Pet 发布页。")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_published_previews_in_numeric_order_and_ignores_unrelated_tags() {
        let data = br#"[
            {"tag_name":"v1.0.0","prerelease":false,"draft":true},
            {"tag_name":"v0.10.0","prerelease":true,"draft":false},
            {"tag_name":"v0.9.0","prerelease":false,"draft":false},
            {"tag_name":"firmware-v9","prerelease":false,"draft":false}
        ]"#;
        let update = newest(data, "0.9.1").unwrap();
        assert!(update.available && update.preview);
        assert_eq!(update.version, "0.10.0");
        assert!(!newest(data, "0.10.0").unwrap().available);
        assert!(!newest(data, "0.11.0").unwrap().available);
        assert!(newest(b"[]", "0.2.0").is_err());
        assert!(newest(b"<html>", "0.2.0").is_err());
        assert!(version("v1.2.3/../../other").is_none());
    }

    #[test]
    fn proxy_modes_have_explicit_distinct_wire_formats() {
        for proxy in [
            UpdateProxy::System {},
            UpdateProxy::Direct {},
            UpdateProxy::Manual {
                address: "localhost:8080".into(),
            },
        ] {
            let json = serde_json::to_string(&proxy).unwrap();
            assert_eq!(serde_json::from_str::<UpdateProxy>(&json).unwrap(), proxy);
        }
        for invalid in [
            r#"{"mode":"manual"}"#,
            r#"{"mode":"direct","address":"proxy:8080"}"#,
            r#"{"mode":"other"}"#,
        ] {
            assert!(serde_json::from_str::<UpdateProxy>(invalid).is_err());
        }
    }

    #[test]
    fn proxy_validation_rejects_secrets_and_non_proxy_input() {
        for addr in [
            "localhost:7897",
            "http://127.0.0.1:80",
            "https://example.org:443/",
            "socks5://[::1]:1080",
            "socks5h://localhost:1080",
        ] {
            assert!(manual_proxy(addr).is_ok(), "{addr}");
        }
        for addr in [
            "",
            "127.0.0.1",
            "http://localhost",
            "a:0",
            "a:65536",
            "file://host:42",
            "http://user:pass@proxy:88",
            "host:80/path",
            "host:80?token=1",
            "host:80\n",
            ":8080",
        ] {
            assert!(manual_proxy(addr).is_err(), "{addr}");
        }
    }

    #[tokio::test]
    async fn manual_proxy_receives_only_a_tunnel_to_the_public_api() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let mock = async move {
            let (mut connection, _) = listener.accept().await.unwrap();
            let mut line = String::new();
            BufReader::new(&mut connection)
                .read_line(&mut line)
                .await
                .unwrap();
            assert_eq!(line.trim(), "CONNECT api.github.com:443 HTTP/1.1");
            connection
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        };
        let (response, _) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(query(UpdateProxy::Manual { address }), mock)
        })
        .await
        .expect("local proxy was not contacted");
        assert!(response.is_err());
    }

    #[tokio::test]
    #[ignore = "explicit network check against public GitHub Releases"]
    async fn public_feed() {
        let proxy = std::env::var("ISLET_TEST_PROXY")
            .map(|s| serde_json::from_str(&s).unwrap())
            .unwrap_or_default();
        println!("{:?}", query(proxy).await.unwrap());
    }
}
