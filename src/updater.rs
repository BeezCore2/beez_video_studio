//! Self-update from GitHub Releases.
//!
//! On start-up the app asks GitHub for the newest release (in the background). When it is
//! newer than this build, the UI offers "Update now": the matching release asset is downloaded,
//! the running executable is replaced in place, and the app restarts.
//!
//! Release requirements (the GitHub Actions workflow in `.github/workflows/release.yml`
//! produces exactly this):
//!   * tag `vX.Y.Z` matching `version` in Cargo.toml,
//!   * an asset whose name contains the target triple, e.g.
//!     `Beez-Video-Studio-v0.2.0-x86_64-pc-windows-msvc.zip`,
//!   * `beez_video_studio.exe` at the root of that zip.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use self_update::backends::github::Update;
use self_update::update::UpdateStrategy;
use self_update::version::bump_is_greater;

pub const REPO_OWNER: &str = "BeezCore2";
pub const REPO_NAME: &str = "beez_video_studio";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const BIN_NAME: &str = "beez_video_studio";

/// Set this environment variable to skip the automatic check (useful while developing).
pub const DISABLE_ENV: &str = "BEEZVIDEO_NO_UPDATE_CHECK";

#[derive(Clone, Debug)]
pub struct Available {
    pub version: String,
    pub tag: String,
    pub notes_url: String,
}

pub fn releases_page() -> String {
    format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/latest")
}

fn updater(timeout_secs: u64) -> Result<Update> {
    Update::configure()
        .repo_owner(REPO_OWNER)
        .repo_name(REPO_NAME)
        .bin_name(BIN_NAME)
        .current_version(CURRENT_VERSION)
        .update_strategy(UpdateStrategy::Latest)
        .timeout(Duration::from_secs(timeout_secs))
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .build()
        .context("Could not set up the updater")
}

/// Ask GitHub whether a newer release exists. `Ok(None)` = already up to date.
pub fn check() -> Result<Option<Available>> {
    let u = updater(10)?;
    let target = self_update::get_target();
    let allow_pre = CURRENT_VERSION.contains('-');
    let newer = u
        .get_newer_releases()
        .context("Could not reach GitHub to check for updates")?;
    let mut best: Option<self_update::update::Release> = None;
    for r in newer.into_vec() {
        let ver = r.version().trim_start_matches('v');
        if !allow_pre && ver.contains('-') {
            continue;
        }
        if r.asset_for(target, None).is_none() {
            continue;
        }
        let replace = match &best {
            None => true,
            Some(prev) => {
                bump_is_greater(prev.version().trim_start_matches('v'), ver).unwrap_or(false)
            }
        };
        if replace {
            best = Some(r);
        }
    }
    Ok(best.map(|r| {
        let version = r.version().trim_start_matches('v').to_string();
        let tag = format!("v{version}");
        Available {
            version,
            tag,
            notes_url: r
                .release_notes_url()
                .map(str::to_string)
                .unwrap_or_else(releases_page),
        }
    }))
}

/// Download the selected release tag and replace the running executable. Returns the new version.
pub fn install(target_tag: &str) -> Result<String> {
    let status = Update::configure()
        .repo_owner(REPO_OWNER)
        .repo_name(REPO_NAME)
        .bin_name(BIN_NAME)
        .current_version(CURRENT_VERSION)
        .update_strategy(UpdateStrategy::Latest)
        .release_tag(target_tag)
        .timeout(Duration::from_secs(120))
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .build()
        .context("Could not set up the updater")?
        .update()
        .context("The update could not be installed")?;
    if !status.is_updated() {
        bail!("No newer release was available to install.");
    }
    Ok(status.version().trim_start_matches('v').to_string())
}

/// Start the (now replaced) executable again; the caller should then close the window.
pub fn relaunch() -> Result<()> {
    let exe = std::env::current_exe().context("Could not find the app's location")?;
    std::process::Command::new(exe)
        .env_remove("BEEZVIDEO_RENDERER")
        .env_remove("BEEZVIDEO_FIRST_RENDERER_ERROR")
        .spawn()
        .context("Could not restart the app")?;
    Ok(())
}
