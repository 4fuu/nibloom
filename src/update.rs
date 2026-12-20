//! Channel-aware update behavior on top of NSH's updater.
//!
//! Nibloom uses NSH to check GitHub Releases and, on channels that can update
//! themselves, to download and install the update when the app quits. Scoop and
//! Homebrew installs get a read-only update configuration: NSH still checks
//! the release, but the installed layout never counts as an installation it
//! may replace, and the presenter only shows the new version and the package
//! manager command.

use std::path::{Path, PathBuf};

use nsh_core::element::{AlertDialogRequest, DialogButton, DialogButtonStyle};
use nsh_core::image::loader::AssetBase;
use nsh_core::prelude::spawn;
use nsh_core::runtime::{UpdatePromptOptions, prompt_for_update};
use winc_config::update::{Channel, PromptPreferences};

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

/// The asset base passed to NSH for this channel.
///
/// Package-managed channels get a shadow `nsh-updater.json` whose bytes differ
/// from the installed package's copy. NSH compares the bytes to decide whether
/// the running app is an installation it can replace, so this makes
/// `can_install` false: no download, no install, no restart and no automatic
/// install even when an old preference says so.
pub fn asset_base(exe: &Path, channel: Channel) -> Option<AssetBase> {
    if channel == Channel::Development {
        return None;
    }
    let assets = assets_dir(exe)?;
    if !channel.notify_only() {
        return Some(AssetBase::Directory(assets));
    }
    let cache = winc_config::files::cache_dir()?;
    let shadow = cache
        .join("update-assets")
        .join(match channel {
            Channel::Scoop => "scoop",
            Channel::Homebrew => "homebrew",
            _ => "managed",
        });
    match shadow_asset_base(&assets, &shadow) {
        Ok(base) => base,
        Err(error) => {
            eprintln!("nibloom: cannot prepare read-only update configuration: {error}");
            None
        }
    }
}

/// Writes a shadow update configuration that differs from the installed one
/// by a trailing newline and puts it before the bundled assets.
pub fn shadow_asset_base(assets: &Path, shadow: &Path) -> std::io::Result<Option<AssetBase>> {
    let config = match std::fs::read(assets.join("nsh-updater.json")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    std::fs::create_dir_all(shadow)?;
    let mut shadow_config = config;
    shadow_config.push(b'\n');
    std::fs::write(shadow.join("nsh-updater.json"), shadow_config)?;
    Ok(Some(AssetBase::Directories(vec![
        shadow.to_path_buf(),
        assets.to_path_buf(),
    ])))
}

/// Runs NSH's quiet update check for a channel that may only notify.
///
/// A historical `automatic: true` in NSH's `prompt.json` is disabled for the
/// duration of the check and restored afterwards. Together with the shadow
/// update configuration this keeps `can_install` false, so NSH cannot take
/// the automatic download and install-on-quit path even if the shadow file
/// disappears.
pub async fn prompt_for_update_notify_only() {
    let _restore = suppress_prompt_automatic(winc_config::update::nsh_prompt_path());
    prompt_for_update(UpdatePromptOptions::default().quiet(true)).await;
}

fn suppress_prompt_automatic(path: Option<PathBuf>) -> RestorePrompt {
    let saved = path
        .filter(|path| PromptPreferences::load(path).automatic)
        .and_then(|path| std::fs::read(&path).ok().map(|bytes| (path, bytes)));
    if let Some((path, _)) = &saved {
        let _ = winc_config::update::set_prompt_automatic(path, false);
    }
    RestorePrompt(saved)
}

struct RestorePrompt(Option<(PathBuf, Vec<u8>)>);

impl Drop for RestorePrompt {
    fn drop(&mut self) {
        if let Some((path, bytes)) = &self.0 {
            let _ = std::fs::write(path, bytes);
        }
    }
}

/// Shows a localized notice for channels that cannot update themselves. It
/// never calls `download`, `install_*` or `open_url`.
pub fn install_presenter(channel: Channel) {
    nsh_core::runtime::set_update_presenter(move |prompt| {
        let title = winc_config::update::update_available_title();
        let message = winc_config::update::update_available_message(channel, &prompt.version);
        let close = winc_config::update::update_available_close();
        let request = AlertDialogRequest {
            id: 0,
            title: Some(title),
            message: Some(message),
            buttons: vec![DialogButton {
                text: close,
                style: DialogButtonStyle::Default,
            }],
            cancelable: true,
            sheet: false,
            input: None,
        };
        let answer = nsh_core::element::dialog(request);
        spawn(async move {
            let _ = answer.await;
        });
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use winc_config::update::{self, Platform, PromptPreferences};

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
    fn detects_scoop_and_other_channels() {
        let temp = TempDir::new("channels");

        let scoop = temp.path().join("scoop/apps/nibloom/current");
        package_at(&scoop.join("nsh"));
        std::fs::write(scoop.join("scoop-install.json"), "{}").unwrap();
        let exe = scoop.join("nibloom.exe");
        assert_eq!(
            update::detect(Platform::Windows, &exe, None, None),
            Channel::Scoop
        );

        let old_scoop = temp.path().join("old-scoop/current");
        package_at(&old_scoop.join("nsh"));
        std::fs::write(old_scoop.join("install.json"), "{}").unwrap();
        std::fs::write(old_scoop.join("manifest.json"), "{}").unwrap();
        let exe = old_scoop.join("nibloom.exe");
        assert_eq!(
            update::detect(Platform::Windows, &exe, None, None),
            Channel::Scoop
        );

        let standalone = temp.path().join("standalone");
        package_at(&standalone.join("nsh"));
        let exe = standalone.join("nibloom.exe");
        assert_eq!(
            update::detect(Platform::Windows, &exe, None, None),
            Channel::Standalone
        );

        let home = temp.path().join("home");
        let v1 = home.join(".local/opt/nibloom/v1");
        package_at(&v1.join("nsh"));
        let exe = v1.join("nibloom");
        assert_eq!(
            update::detect(Platform::Linux, &exe, Some(&home), None),
            Channel::LinuxInstaller
        );
        let linux_standalone = temp.path().join("linux-standalone");
        package_at(&linux_standalone.join("nsh"));
        let exe = linux_standalone.join("nibloom");
        assert_eq!(
            update::detect(Platform::Linux, &exe, Some(&home), None),
            Channel::Standalone
        );

        let app = temp.path().join("Nibloom.app");
        let exe = app.join("Contents/MacOS/nibloom");
        package_at(&app.join("Contents/Resources/nsh"));
        assert_eq!(
            update::detect(Platform::MacOs, &exe, Some(&home), None),
            Channel::Standalone
        );
        let prefix = temp.path().join("homebrew");
        std::fs::create_dir_all(prefix.join("Caskroom/nibloom/1.0.0")).unwrap();
        assert_eq!(
            update::detect(Platform::MacOs, &exe, Some(&home), Some(&prefix)),
            Channel::Homebrew
        );
        #[cfg(unix)]
        {
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, "").unwrap();
            let bin = temp.path().join("homebrew/bin");
            std::fs::create_dir_all(&bin).unwrap();
            let cli = bin.join("nibloom");
            std::os::unix::fs::symlink(&exe, &cli).unwrap();
            assert_eq!(
                update::detect(Platform::MacOs, &cli, Some(&home), Some(&prefix)),
                Channel::Homebrew
            );
        }

        let dev = temp.path().join("target/debug/nibloom");
        assert_eq!(
            update::detect(Platform::Linux, &dev, Some(&home), None),
            Channel::Development
        );
        assert!(asset_base(&dev, Channel::Development).is_none());
    }

    #[test]
    fn managed_channels_reject_auto_update_and_history() {
        let temp = TempDir::new("policy");
        let prompt = temp.path().join("updates/prompt.json");
        std::fs::create_dir_all(prompt.parent().unwrap()).unwrap();
        std::fs::write(&prompt, r#"{"skipped":"1.0.0","automatic":true}"#).unwrap();

        let mut config = winc_config::Config::default();
        for channel in [Channel::Scoop, Channel::Homebrew] {
            assert!(!channel.supports_auto_update());
            assert!(channel.notify_only());
            update::sync_prompt_preferences(&config, channel, &prompt);
            assert!(PromptPreferences::load(&prompt).automatic);
            assert!(!update::auto_update(&config, channel, Some(&prompt)));
            config.update_auto_update = Some(true);
            update::sync_prompt_preferences(&config, channel, &prompt);
            assert!(!update::auto_update(&config, channel, Some(&prompt)));
        }

        let mut config = winc_config::Config::default();
        for channel in [Channel::Standalone, Channel::LinuxInstaller] {
            assert!(update::auto_update(&config, channel, Some(&prompt)));
            config.update_auto_update = Some(false);
            update::sync_prompt_preferences(&config, channel, &prompt);
            let prefs = PromptPreferences::load(&prompt);
            assert!(!prefs.automatic);
            assert_eq!(prefs.skipped.as_deref(), Some("1.0.0"));
            assert!(!update::auto_update(&config, channel, Some(&prompt)));
            config.update_auto_update = Some(true);
            update::sync_prompt_preferences(&config, channel, &prompt);
            assert!(PromptPreferences::load(&prompt).automatic);
            assert!(update::auto_update(&config, channel, Some(&prompt)));
        }
    }

    #[test]
    fn shadow_config_changes_only_the_install_identity() {
        let temp = TempDir::new("shadow");
        let assets = temp.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let original = br#"{"id":"dev.nibloom.app","version":"1.0.0","github":"4fuu/nibloom"}"#;
        std::fs::write(assets.join("nsh-updater.json"), original).unwrap();
        std::fs::write(assets.join("icon.svg"), "<svg/>").unwrap();
        let shadow = temp.path().join("shadow");

        let base = shadow_asset_base(&assets, &shadow).unwrap().unwrap();
        let AssetBase::Directories(dirs) = &base else {
            panic!("expected directories");
        };
        assert_eq!(dirs, &[shadow.clone(), assets.clone()]);
        assert_eq!(base.file("nsh-updater.json"), Some(shadow.join("nsh-updater.json")));
        assert_eq!(base.file("icon.svg"), Some(assets.join("icon.svg")));
        // The shadow config parses as JSON with the same values, but differs
        // in bytes from the installed copy NSH compares against.
        let shadow_bytes = std::fs::read(shadow.join("nsh-updater.json")).unwrap();
        assert_ne!(shadow_bytes, original);
        assert!(winc_config::Json::parse(std::str::from_utf8(&shadow_bytes).unwrap()).is_some());
        assert_eq!(
            winc_config::Json::parse(std::str::from_utf8(&shadow_bytes).unwrap())
                .unwrap()
                .get("id")
                .and_then(winc_config::Json::as_str),
            Some("dev.nibloom.app")
        );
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
    fn notify_only_prompt_disables_and_restores_history() {
        let temp = TempDir::new("prompt");
        let path = temp.path().join("updates/prompt.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = br#"{"automatic":true,"skipped":"1.0.0"}"#;
        std::fs::write(&path, original).unwrap();

        {
            let _restore = suppress_prompt_automatic(Some(path.clone()));
            let prefs = PromptPreferences::load(&path);
            assert!(!prefs.automatic);
            assert_eq!(prefs.skipped.as_deref(), Some("1.0.0"));
        }
        assert_eq!(std::fs::read(&path).unwrap(), original.as_slice());

        std::fs::write(&path, br#"{"automatic":false}"#).unwrap();
        let _restore = suppress_prompt_automatic(Some(path.clone()));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            br#"{"automatic":false}"#.as_slice()
        );
    }

    #[test]
    fn managed_notices_include_version_and_command() {
        let scoop = update::update_available_message(Channel::Scoop, "2026.1220.2");
        assert!(scoop.contains("2026.1220.2"), "{scoop}");
        assert!(scoop.contains("scoop update nibloom"), "{scoop}");
        let brew = update::update_available_message(Channel::Homebrew, "2026.1220.2");
        assert!(brew.contains("2026.1220.2"), "{brew}");
        assert!(brew.contains("brew upgrade --cask nibloom"), "{brew}");
        assert!(!update::update_available_title().is_empty());
        assert!(!update::update_available_close().is_empty());
    }

    #[test]
    fn new_messages_exist_in_all_three_languages() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (locale, auto, desc, title, brew) in [
            (
                "en-US",
                "Install Updates Automatically",
                "Download updates in the background and install them when Nibloom quits",
                "Update Available",
                "brew upgrade --cask nibloom",
            ),
            (
                "zh-CN",
                "自动安装更新",
                "在后台下载更新，退出 Nibloom 时安装",
                "有可用更新",
                "brew upgrade --cask nibloom",
            ),
            (
                "zh-Hant",
                "自動安裝更新",
                "在下載背景更新，結束 Nibloom 時安裝",
                "有可用更新",
                "brew upgrade --cask nibloom",
            ),
        ] {
            let path = root.join(format!(
                ".upstream/crates/winc-i18n/locales/{locale}/settings.ftl"
            ));
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("settings-auto-update = {auto}\n")), "{locale}");
            assert!(text.contains(&format!("settings-auto-update-desc = {desc}\n")), "{locale}");
            assert!(text.contains(&format!("settings-updates-title = {title}\n")), "{locale}");
            assert!(text.contains("settings-updates-found-brew = "), "{locale}");
            assert!(text.contains(brew), "{locale}");
        }
    }
}
