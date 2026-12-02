//! `streamview update`, and the notice that a newer version is available.
//!
//! Both ask GitHub for the number of the latest release. The request is a plain GET of the
//! "latest release" address, which answers with a redirect to the release's own page; the
//! version is the end of that address. Nothing about this computer or its events is sent.
//! The program has no HTTP client of its own, so it runs `curl`, as the install script does.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "event-catalog/streamview";
/// How long a version check stays good. The notice asks GitHub at most this often.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);

/// GitHub, unless a test points somewhere else.
fn site() -> String {
    std::env::var("STREAMVIEW_GITHUB").unwrap_or_else(|_| "https://github.com".into())
}

/// "0.12.3" or "v0.12.3" as numbers, so that 0.10.0 is newer than 0.9.0.
pub fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|part| part.parse::<u64>().ok());
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) => Some((major, minor, patch)),
        _ => None,
    }
}

pub fn is_newer(candidate: &str, than: &str) -> bool {
    matches!((parse(candidate), parse(than)), (Some(candidate), Some(than)) if candidate > than)
}

/// The version at the end of ".../releases/tag/v0.2.0".
fn version_in(address: &str) -> Option<String> {
    let version = address.trim().rsplit_once("/releases/tag/")?.1.trim_start_matches('v');
    parse(version).map(|_| version.to_string())
}

/// Asks GitHub for the latest release. `None` if there is no network, no `curl`, or no release.
fn latest(seconds: u32) -> Option<String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", &seconds.to_string(), "-o", "/dev/null", "-w", "%{url_effective}"])
        .arg(format!("{}/{REPO}/releases/latest", site()))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    version_in(&String::from_utf8_lossy(&output.stdout))
}

// ---- the notice --------------------------------------------------------------------

fn cache_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".cache").join("streamview").join("latest-version"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0)
}

/// The result of the last check, if it is recent: "<seconds since 1970> <version>".
fn remembered() -> Option<String> {
    let text = std::fs::read_to_string(cache_file()?).ok()?;
    let (at, version) = text.trim().split_once(' ')?;
    let age = now().checked_sub(at.parse().ok()?)?;
    (age < CHECK_EVERY.as_secs() && parse(version).is_some()).then(|| version.to_string())
}

fn remember(version: &str) {
    if let Some(file) = cache_file() {
        if let Some(directory) = file.parent() {
            let _ = std::fs::create_dir_all(directory);
        }
        let _ = std::fs::write(file, format!("{} {version}\n", now()));
    }
}

/// Is the check turned off? `STREAMVIEW_NO_UPDATE_CHECK` set to anything but "" or "0",
/// or a CI system, where nobody reads the line.
fn turned_off() -> bool {
    let set = |name: &str| std::env::var(name).map(|value| !value.is_empty() && value != "0").unwrap_or(false);
    set("STREAMVIEW_NO_UPDATE_CHECK") || set("CI")
}

/// Starts the check in the background, so that it never delays the start of the server.
/// It prints one line if a newer version exists, and nothing in every other case.
pub fn notice_in_background() {
    if turned_off() {
        return;
    }
    std::thread::spawn(|| {
        let latest = remembered().or_else(|| {
            let found = latest(3)?;
            remember(&found);
            Some(found)
        });
        if let Some(latest) = latest.filter(|latest| is_newer(latest, CURRENT)) {
            eprintln!("streamview {latest} is available (you have {CURRENT}). To get it, run:  streamview update");
        }
    });
}

// ---- streamview update -----------------------------------------------------------------

pub fn run() -> Result<(), String> {
    let exe = std::env::current_exe().and_then(|path| path.canonicalize()).map_err(|error| format!("cannot find the streamview program: {error}"))?;
    let directory = exe.parent().ok_or("cannot find the directory of the streamview program")?;
    if std::path::Path::new("/.dockerenv").exists() {
        return Err("this is a container. To update, pull the image again:  docker pull ghcr.io/event-catalog/streamview".into());
    }

    let latest = latest(15).ok_or("cannot get the latest version from GitHub. Make sure that you have a network connection and that `curl` is installed")?;
    remember(&latest);
    if !is_newer(&latest, CURRENT) {
        println!("streamview {CURRENT} is the latest version.");
        return Ok(());
    }
    println!("Updating streamview {CURRENT} to {latest}");

    // The install script of that release does the work: it downloads the program for this
    // computer, checks it, and puts it in place of this one.
    let script = std::env::temp_dir().join(format!("streamview-install-{}.sh", std::process::id()));
    let downloaded = Command::new("curl")
        .args(["-fsSL", "--max-time", "60", "-o"])
        .arg(&script)
        .arg(format!("{}/{REPO}/releases/download/v{latest}/install.sh", site()))
        .status()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    if !downloaded.success() {
        return Err("cannot download the install script of the new version".into());
    }
    let installed = Command::new("sh")
        .arg(&script)
        .env("STREAMVIEW_VERSION", &latest)
        .env("STREAMVIEW_INSTALL_DIR", directory)
        .env("STREAMVIEW_QUIET", "1")
        .status();
    let _ = std::fs::remove_file(&script);
    match installed {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(format!("the update did not finish. streamview {CURRENT} is still installed")),
        Err(error) => Err(format!("cannot run the install script: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn a_version_that_is_not_three_numbers_is_never_newer() {
        assert!(!is_newer("latest", "0.1.0"));
        assert!(!is_newer("1.0", "0.1.0"));
        assert!(!is_newer("1.0.0-beta", "0.1.0"));
        assert!(!is_newer("", "0.1.0"));
    }

    #[test]
    fn the_version_is_the_end_of_the_release_address() {
        assert_eq!(version_in("https://github.com/event-catalog/streamview/releases/tag/v0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(version_in("https://github.com/event-catalog/streamview/releases/tag/v0.2.0\n").as_deref(), Some("0.2.0"));
        // With no release, GitHub sends you to the list of releases.
        assert_eq!(version_in("https://github.com/event-catalog/streamview/releases"), None);
        assert_eq!(version_in("https://github.com/login?return_to=x"), None);
    }
}
