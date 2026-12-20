//! Channel-aware update behavior on top of NSH's updater.
//!
//! Direct installs use NSH's updater. Scoop installs only read the release
//! manifest and show a localized notice; NSH's installer is disabled for them.

use std::path::{Path, PathBuf};

use nsh_core::element::{AlertDialogRequest, DialogButton, DialogButtonStyle, blocking};
use nsh_core::image::loader::AssetBase;
use winc_config::update::{APP_ID, Channel};

/// The release manifest written by `scripts/update-manifest.sh`.
const LATEST_MANIFEST_URL: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/latest/download/latest.json"
);
const MANIFEST_TIMEOUT: u64 = 15;
const MANIFEST_LIMIT: u64 = 128 * 1024;

/// The bundled `nsh/assets` directory for `exe`, when one exists.
pub fn assets_dir(exe: &Path) -> Option<PathBuf> {
    let resolved = exe.canonicalize().ok();
    let exe = resolved.as_deref().unwrap_or(exe);
    #[cfg(target_os = "macos")]
    let dir = exe.parent()?.parent()?.join("Resources");
    #[cfg(not(target_os = "macos"))]
    let dir = exe.parent()?.to_path_buf();
    let assets = dir.join("nsh/assets");
    assets.is_dir().then_some(assets)
}

/// The asset base passed to NSH. Scoop and development builds have none, so
/// NSH's installer is disabled for them.
pub fn asset_base(exe: &Path, channel: Channel) -> Option<AssetBase> {
    if channel != Channel::Direct {
        return None;
    }
    assets_dir(exe).map(AssetBase::Directory)
}

/// Checks the Scoop release manifest read-only and shows a localized notice.
pub async fn check_scoop_update() {
    let found = blocking(|| {
        check_scoop_manifest(
            |url| {
                winc_app::fetch_url(url, MANIFEST_TIMEOUT, Some(MANIFEST_LIMIT))
                    .and_then(|bytes| String::from_utf8(bytes).map_err(|error| error.to_string()))
            },
            env!("CARGO_PKG_VERSION"),
        )
    })
    .await;
    if let Ok(Ok(Some(version))) = found {
        notify_update(&version).await;
    }
}

fn check_scoop_manifest(
    fetch: impl FnOnce(&str) -> Result<String, String>,
    current: &str,
) -> Result<Option<String>, String> {
    let manifest = fetch(LATEST_MANIFEST_URL)?;
    Ok(scoop_update_version(&manifest, current))
}

fn scoop_update_version(manifest: &str, current: &str) -> Option<String> {
    let json = winc_config::Json::parse(manifest)?;
    if json.get("id").and_then(winc_config::Json::as_str) != Some(APP_ID) {
        return None;
    }
    let platforms = json.get("platforms")?.as_object()?;
    let windows = platforms.get("windows-x86_64")?.as_object()?;
    let url = windows.get("url").and_then(winc_config::Json::as_str)?;
    if url.is_empty() {
        return None;
    }
    let version = json.get("version").and_then(winc_config::Json::as_str)?;
    (date_version(version)? > date_version(current)?).then(|| version.to_owned())
}

/// Parses `YYYY.MDD.REV` as numeric `(year, month * 100 + day, revision)`.
fn date_version(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let year = parts.next()?;
    let month_day = parts.next()?;
    let revision = parts.next()?;
    if parts.next().is_some()
        || year.len() != 4
        || !year.bytes().all(|byte| byte.is_ascii_digit())
        || !month_day.bytes().all(|byte| byte.is_ascii_digit())
        || revision.is_empty()
        || !revision.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let (month, day) = match month_day.len() {
        3 => (&month_day[..1], &month_day[1..]),
        4 => (&month_day[..2], &month_day[2..]),
        _ => return None,
    };
    if month.starts_with('0') {
        return None;
    }
    let month: u64 = month.parse().ok()?;
    let day: u64 = day.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((
        year.parse().ok()?,
        month * 100 + day,
        revision.parse().ok()?,
    ))
}

async fn notify_update(version: &str) {
    let request = AlertDialogRequest {
        id: 0,
        title: Some(winc_config::update::update_available_title()),
        message: Some(winc_config::update::update_available_message(version)),
        buttons: vec![DialogButton {
            text: winc_config::update::update_available_close(),
            style: DialogButtonStyle::Default,
        }],
        cancelable: true,
        sheet: false,
        input: None,
    };
    let _ = nsh_core::element::dialog(request).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use winc_config::update::{self, Platform, prompt_automatic};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "nibloom-update-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn package_at(nsh: &Path) {
        std::fs::create_dir_all(nsh.join("assets")).unwrap();
        std::fs::write(nsh.join("app.json"), r#"{"id":"dev.nibloom.app"}"#).unwrap();
        std::fs::write(
            nsh.join("assets/nsh-updater.json"),
            r#"{"id":"dev.nibloom.app","version":"1.0.0","github":"4fuu/nibloom"}"#,
        )
        .unwrap();
    }

    #[test]
    fn detects_scoop_and_direct_channels() {
        let temp = TempDir::new("channels");

        let scoop = temp.path().join("scoop/apps/nibloom/current");
        package_at(&scoop.join("nsh"));
        std::fs::write(scoop.join("scoop-install.json"), "{}").unwrap();
        let exe = scoop.join("nibloom.exe");
        assert_eq!(update::detect(Platform::Windows, &exe), Channel::Scoop);
        assert!(asset_base(&exe, Channel::Scoop).is_none());

        let old_scoop = temp.path().join("old-scoop/current");
        package_at(&old_scoop.join("nsh"));
        std::fs::write(old_scoop.join("install.json"), "{}").unwrap();
        std::fs::write(old_scoop.join("manifest.json"), "{}").unwrap();
        let exe = old_scoop.join("nibloom.exe");
        assert_eq!(update::detect(Platform::Windows, &exe), Channel::Scoop);

        let windows = temp.path().join("windows");
        package_at(&windows.join("nsh"));
        let exe = windows.join("nibloom.exe");
        assert_eq!(update::detect(Platform::Windows, &exe), Channel::Direct);
        #[cfg(windows)]
        assert!(asset_base(&exe, Channel::Direct).is_some());

        let linux = temp.path().join("linux");
        package_at(&linux.join("nsh"));
        let exe = linux.join("nibloom");
        assert_eq!(update::detect(Platform::Linux, &exe), Channel::Direct);
        #[cfg(target_os = "linux")]
        assert!(asset_base(&exe, Channel::Direct).is_some());

        let app = temp.path().join("Nibloom.app");
        let exe = app.join("Contents/MacOS/nibloom");
        package_at(&app.join("Contents/Resources/nsh"));
        assert_eq!(update::detect(Platform::MacOs, &exe), Channel::Direct);
        #[cfg(target_os = "macos")]
        assert!(asset_base(&exe, Channel::Direct).is_some());
        #[cfg(unix)]
        {
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, "").unwrap();
            let bin = temp.path().join("homebrew/bin");
            std::fs::create_dir_all(&bin).unwrap();
            let cli = bin.join("nibloom");
            std::os::unix::fs::symlink(&exe, &cli).unwrap();
            assert_eq!(update::detect(Platform::MacOs, &cli), Channel::Direct);
        }

        let dev = temp.path().join("target/debug/nibloom");
        assert_eq!(update::detect(Platform::Linux, &dev), Channel::Development);
        assert!(asset_base(&dev, Channel::Development).is_none());
    }

    fn manifest(id: &str, version: &str, platforms: &str) -> String {
        format!(r#"{{"id":"{id}","version":"{version}","platforms":{platforms}}}"#)
    }

    const WINDOWS: &str = r#"{"windows-x86_64":{"url":"https://example.invalid/nibloom.zip","sha256":"abc","size":3}}"#;

    #[test]
    fn scoop_manifest_checks_id_platform_and_numeric_version() {
        let current = "2026.1220.1";
        let valid = manifest(APP_ID, "2026.1221.0", WINDOWS);
        assert_eq!(
            scoop_update_version(&valid, current),
            Some("2026.1221.0".to_owned())
        );
        assert_eq!(scoop_update_version(&valid, "2026.1221.0"), None);
        assert_eq!(
            scoop_update_version(&manifest(APP_ID, "2026.1219.9", WINDOWS), current),
            None
        );
        assert_eq!(
            scoop_update_version(&manifest("other.app", "2026.1221.0", WINDOWS), current),
            None
        );
        assert_eq!(
            scoop_update_version(
                &manifest(APP_ID, "2026.1221.0", r#"{"linux-x86_64":{}}"#),
                current
            ),
            None
        );
        assert_eq!(
            scoop_update_version(
                &manifest(APP_ID, "2026.1221.0", r#"{"windows-x86_64":{}}"#),
                current
            ),
            None
        );
        assert_eq!(
            scoop_update_version(&manifest(APP_ID, "2026.1221", WINDOWS), current),
            None
        );

        let cross_month = manifest(APP_ID, "2026.1001.0", WINDOWS);
        assert_eq!(
            scoop_update_version(&cross_month, "2026.930.1"),
            Some("2026.1001.0".to_owned())
        );
        assert_eq!(
            scoop_update_version(&manifest(APP_ID, "2026.930.1", WINDOWS), "2026.1001.0"),
            None
        );
        assert_eq!(
            scoop_update_version(&manifest(APP_ID, "2027.101.0", WINDOWS), "2026.1231.0"),
            Some("2027.101.0".to_owned())
        );
    }

    #[test]
    fn scoop_check_only_fetches_latest_manifest_and_leaves_preferences() {
        let temp = TempDir::new("scoop");
        let prompt = temp.path().join("updates/prompt.json");
        std::fs::create_dir_all(prompt.parent().unwrap()).unwrap();
        let original = br#"{"automatic":true,"skipped":"1.0.0"}"#;
        std::fs::write(&prompt, original).unwrap();

        let mut requested = Vec::new();
        let result = check_scoop_manifest(
            |url| {
                requested.push(url.to_owned());
                Ok(manifest(APP_ID, "2026.1221.0", WINDOWS))
            },
            "2026.1220.1",
        );
        assert_eq!(result, Ok(Some("2026.1221.0".to_owned())));
        assert_eq!(requested, vec![LATEST_MANIFEST_URL]);
        assert!(LATEST_MANIFEST_URL.ends_with("/releases/latest/download/latest.json"));
        assert_eq!(std::fs::read(&prompt).unwrap(), original.as_slice());
        assert!(prompt_automatic(&prompt));
    }

    #[test]
    fn auto_update_setting_persists_in_config() {
        let temp = TempDir::new("config");
        let path = temp.path().join("config.json");
        let base = winc_config::Config::default();
        let mut config = base.clone();
        config.update_auto_check = Some(false);
        config.update_auto_update = Some(true);
        config.save_to(&path, &base).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"autoUpdate\": true"), "{text}");
        assert!(text.contains("\"autoCheck\": false"), "{text}");
        let (reloaded, problems) = winc_config::Config::load_from(&path);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(reloaded.update_auto_check, Some(false));
        assert_eq!(reloaded.update_auto_update, Some(true));
    }

    #[test]
    fn sync_prompt_preferences_safely_disables_auto_update() {
        let temp = TempDir::new("prompt");
        let path = temp.path().join("updates/prompt.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = br#"{"automatic":true,"skipped":"1.0.0"}"#;
        std::fs::write(&path, original).unwrap();

        let mut config = winc_config::Config::default();
        assert!(update::sync_prompt_preferences(&config, &path));
        assert_eq!(std::fs::read(&path).unwrap(), original.as_slice());

        config.update_auto_update = Some(false);
        assert!(update::sync_prompt_preferences(&config, &path));
        assert!(!prompt_automatic(&path));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"skipped\": \"1.0.0\""), "{text}");

        config.update_auto_update = Some(true);
        assert!(update::sync_prompt_preferences(&config, &path));
        assert!(prompt_automatic(&path));

        config.update_auto_update = Some(false);
        let invalid_path = path.join("prompt.json");
        assert!(!update::sync_prompt_preferences(&config, &invalid_path));
        assert!(prompt_automatic(&path));
    }

    #[test]
    fn scoop_notice_contains_version_and_command() {
        let message = update::update_available_message("2026.1221.0");
        assert!(message.contains("2026.1221.0"), "{message}");
        assert!(message.contains("scoop update nibloom"), "{message}");
    }
}
