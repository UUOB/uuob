//! "Update to …": UUOB installs newer versions of itself. It uses the same
//! feed, and checks the same signatures, as UUOB did when it was a Tauri app
//! and as the apps still do (`crates/uuob-update`), so installed copies of any
//! version find the next one.
//!
//! - Mac: the signed `.app.tar.gz` replaces this `UUOB.app`; the app restarts.
//! - Linux, the program without a window (`uuob run`, which includes this file):
//!   the signed program goes into UUOB's data folder, which needs no root, and
//!   the installed `uuob` runs it from there while it is newer (see
//!   crates/uuob-cli).
//! - Android doesn't update itself: F-Droid or the download page does. (The
//!   feed still lists Android, for copies from before that still update
//!   themselves to this one.)

#[path = "../../uuob-update/src/feed.rs"]
mod feed;

use serde_json::Value as Json;

/// Where UUOB's updates are published. A test build may name another feed
/// (`UUOB_UPDATE_FEED` when it is built).
const FEED: &str = match option_env!("UUOB_UPDATE_FEED") {
    Some(feed) => feed,
    None => "https://raw.githubusercontent.com/jachymri/uuob-releases/main/uuob.json",
};
/// The key UUOB's updates are signed with (minisign, as Tauri's signer writes it).
/// A test build with its own feed names its own key too (`UUOB_UPDATE_KEY`).
const KEY: &str = match option_env!("UUOB_UPDATE_KEY") {
    Some(key) => key,
    None => "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU5QjY3MTNBQjA5NTI0QzAKUldUQUpKV3dPbkcyV2VzZU9XSWJQT29NWTR3angxNjU1VWJZazJsMi80Zjl6WDJoSWxMK0t3MlUK",
};

/// This device's name in the feed: `darwin-aarch64`, `android-aarch64`, …
fn target() -> String {
    let os = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    format!("{os}-{}", std::env::consts::ARCH)
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let failed = |e: ureq::Error| format!("The update couldn’t be downloaded ({e}).");
    let response = ureq::get(url).call().map_err(failed)?;
    response.into_body().with_config().limit(1 << 30).read_to_vec().map_err(failed)
}

/// The newer version and its file for this device, if one is published.
fn newer() -> Result<Option<(String, feed::File)>, String> {
    let current = semver::Version::parse(crate::VERSION).map_err(|e| e.to_string())?;
    feed::newer(&get(FEED)?, &current, &target())
}

/// The newer version, if there is one.
pub fn check() -> Result<Option<String>, String> {
    Ok(newer()?.map(|(version, _)| version))
}

/// Downloads the newer version and checks its signature, then installs it:
/// on a Mac `{"restart": "<the app>"}`, on Linux `{"restart": "<the program>",
/// "version": …}` (`params.dir`: where). Null when there is nothing newer.
pub fn install(params: &Json) -> Result<Json, String> {
    let Some((version, file)) = newer()? else { return Ok(Json::Null) };
    let data = get(&file.url)?;
    feed::verify(&data, &file.signature, KEY)?;
    platform::install(data, &version, params)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    /// Unpacks the new `UUOB.app` next to this one and swaps the two.
    pub fn install(archive: Vec<u8>, _: &str, _: &Json) -> Result<Json, String> {
        let text = |e: std::io::Error| format!("The update couldn’t be installed ({e}).");
        let exe = std::env::current_exe().map_err(text)?;
        // …/UUOB.app/Contents/MacOS/UUOB
        let app = exe.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app")).ok_or("UUOB isn’t running as an app")?;
        let folder = app.parent().ok_or("UUOB isn’t running as an app")?;
        let staging = folder.join(".uuob-update");
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(text)?;
        let swapped = (|| {
            tar::Archive::new(flate2::read::GzDecoder::new(&archive[..])).unpack(&staging)?;
            let new = find_app(&staging)?;
            let old = staging.join("previous.app");
            std::fs::rename(app, &old)?;
            if let Err(e) = std::fs::rename(&new, app) {
                let _ = std::fs::rename(&old, app);
                return Err(e);
            }
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&staging);
        swapped.map_err(text)?;
        Ok(json!({ "restart": app }))
    }

    fn find_app(folder: &Path) -> std::io::Result<std::path::PathBuf> {
        std::fs::read_dir(folder)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .ok_or_else(|| std::io::Error::other("the update has no app in it"))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    /// Writes the program as `<dir>/uuob` and its version as `<dir>/version`.
    /// Only the program without a window passes `dir`; the window doesn't
    /// update itself.
    pub fn install(program: Vec<u8>, version: &str, params: &Json) -> Result<Json, String> {
        let Some(dir) = params["dir"].as_str().map(Path::new) else {
            return Err("On Linux, update UUOB with its install line (see docs/setup.md).".into());
        };
        let text = |e: std::io::Error| format!("The update couldn’t be installed in {} ({e}).", dir.display());
        std::fs::create_dir_all(dir).map_err(text)?;
        let part = dir.join("uuob.part");
        std::fs::write(&part, &program).map_err(text)?;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755)).map_err(text)?;
        // The version is written last: a program without it is never started.
        let _ = std::fs::remove_file(dir.join("version"));
        std::fs::rename(&part, dir.join("uuob")).map_err(text)?;
        std::fs::write(dir.join("version"), version).map_err(text)?;
        Ok(json!({ "restart": dir.join("uuob"), "version": version }))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use super::*;

    pub fn install(_: Vec<u8>, _: &str, _: &Json) -> Result<Json, String> {
        Err("On Android, UUOB updates through F-Droid or its download page.".into())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::platform;
    use serde_json::json;

    #[test]
    fn linux_installs_the_program_and_then_its_version() {
        let dir = tempfile::TempDir::new().unwrap();
        let bin = dir.path().join("bin");
        let done = platform::install(b"#!/bin/sh\necho new\n".to_vec(), "0.6.0", &json!({ "dir": bin })).unwrap();
        assert_eq!(done["restart"], json!(bin.join("uuob")));
        assert_eq!(std::fs::read_to_string(bin.join("version")).unwrap(), "0.6.0");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(bin.join("uuob")).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(!bin.join("uuob.part").exists());
        // The window (no folder given) doesn't update itself.
        assert!(platform::install(vec![], "0.6.0", &json!({})).is_err());
    }
}
