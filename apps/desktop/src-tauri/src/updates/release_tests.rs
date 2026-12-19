//! Opt-in release acceptance. A mock runtime always targets a disposable bundle.
use super::*;
use axum::{routing::get, Router};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn mock_app() -> tauri::App<tauri::test::MockRuntime> {
    let config: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert_eq!(config["plugins"]["updater"]["requireSignedVersion"], true);
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().plugins = serde_json::from_value(config["plugins"].clone()).unwrap();
    context.package_info_mut().version = "0.0.1".parse().unwrap();
    tauri::test::mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap()
}

#[tokio::test]
async fn download_limits_truncation_and_failure() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    for response in [
        "HTTP/1.1 200 OK\r\nContent-Length: 80\r\n\r\nshort",
        "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 200\r\n\r\n",
    ] {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = socket.accept().await.unwrap();
            stream.read(&mut [0; 1024]).await.unwrap();
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let client = UpdateProxy::Direct {}.configure(Client::builder()).unwrap();
        assert!(fetch(&client, &url, 100, |_, _| {}).await.is_err());
        server.await.unwrap();
    }
}

#[tokio::test]
#[ignore = "requires locally signed macOS release files"]
async fn verify_release() {
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../release");
    let manifest = fs::read(release.join("latest.json")).unwrap();
    let archive = fs::read(release.join(archive_name(APP_VERSION))).unwrap();
    let signature =
        fs::read_to_string(release.join(format!("{}.sig", archive_name(APP_VERSION)))).unwrap();
    let router = Router::new()
        .route("/latest.json", get(move || async move { manifest }))
        .route("/archive", get(move || async move { archive }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = UpdateProxy::Direct {}.configure(Client::builder()).unwrap();
    let raw = fetch(&client, &format!("{base}/latest.json"), 65536, |_, _| {})
        .await
        .unwrap();
    let manifest: Value = serde_json::from_slice(&raw).unwrap();
    let mut progress = 0;
    let mut bytes = fetch(
        &client,
        &format!("{base}/archive"),
        ARCHIVE_LIMIT,
        |n, total| {
            assert!(n > progress && Some(n) <= total);
            progress = n;
        },
    )
    .await
    .unwrap();
    assert_eq!(bytes.len() as u64, progress);
    server.abort();
    let temp = tempfile::tempdir().unwrap();
    let app_dir = temp.path().join("Islet Pet.app");
    let bin = app_dir.join("Contents/MacOS/islet-pet-desktop");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, b"old").unwrap();
    let settings = temp.path().join("settings.json");
    fs::write(&settings, br#"{"autoUpdateCheck":false}"#).unwrap();
    let app = mock_app();
    let updater = app.updater_builder().executable_path(&bin).build().unwrap();
    let update = updater.restore_update(manifest.clone()).unwrap().unwrap();
    validate_update(&update, APP_VERSION).unwrap();
    assert_eq!(update.signature, signature.trim());
    update.verify(&bytes).unwrap();
    let mut wrong = manifest.clone();
    wrong["version"] = json!("999.0.0");
    assert!(matches!(
        updater
            .restore_update(wrong)
            .unwrap()
            .unwrap()
            .verify(&bytes),
        Err(tauri_plugin_updater::Error::SignedVersionMismatch { .. })
    ));
    let mut missing = manifest.clone();
    missing["platforms"]["darwin-aarch64"]
        .as_object_mut()
        .unwrap()
        .remove("signature");
    assert!(updater.restore_update(missing).is_err());
    let mut foreign = manifest;
    foreign["platforms"]["darwin-aarch64"]["url"] = json!("https://example.com/replaced");
    assert!(validate_update(
        &updater.restore_update(foreign).unwrap().unwrap(),
        APP_VERSION
    )
    .is_err());
    bytes[4] ^= 1;
    assert!(update.install(&bytes).is_err());
    assert_eq!(fs::read(&bin).unwrap(), b"old");
    bytes[4] ^= 1;
    update.install(&bytes).unwrap();
    let info = plist::Value::from_file(app_dir.join("Contents/Info.plist")).unwrap();
    assert_eq!(
        info.as_dictionary().unwrap()["CFBundleShortVersionString"].as_string(),
        Some(APP_VERSION)
    );
    assert_eq!(
        fs::read(&settings).unwrap(),
        br#"{"autoUpdateCheck":false}"#
    );
    assert!(Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict", "--deep", "--verbose=5"])
        .arg(&app_dir)
        .status()
        .unwrap()
        .success());
    assert!(app_dir.join("Contents/MacOS/islet-hook").is_file());
    assert!(bin.is_file());
}

#[tokio::test]
#[ignore = "explicit verification of the published GitHub release over the selected proxy"]
async fn public_download() {
    let proxy = std::env::var("ISLET_TEST_PROXY")
        .map(|value| serde_json::from_str::<UpdateProxy>(&value).unwrap())
        .unwrap_or_default();
    let client = proxy.client().unwrap();
    let feed = fetch(&client, FEED, 2 * 1024 * 1024, |_, _| {})
        .await
        .unwrap();
    let channel = if std::env::var_os("ISLET_TEST_PREVIEW").is_some() {
        UpdateChannel::Preview
    } else {
        UpdateChannel::Stable
    };
    let info = newest(&feed, "0.0.1", channel).unwrap();
    assert_eq!(info.version, APP_VERSION);
    assert!(info.has_pkg && info.has_manifest);
    let raw = fetch(
        &client,
        &asset(&info.version, "latest.json"),
        65536,
        |_, _| {},
    )
    .await
    .unwrap();
    let app = mock_app();
    let updater = app.updater_builder().build().unwrap();
    let update = updater
        .restore_update(serde_json::from_slice(&raw).unwrap())
        .unwrap()
        .unwrap();
    validate_update(&update, &info.version).unwrap();
    let bytes = fetch(
        &client,
        update.download_url.as_str(),
        ARCHIVE_LIMIT,
        |_, _| {},
    )
    .await
    .unwrap();
    update.verify(&bytes).unwrap();
}
