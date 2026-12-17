// GitHub-release auto-update check. Runs in a thread, never blocks UI.
// We don't download/install — the user clicks through to the release page
// and runs the installer, same experience as any GitHub-released app.

use serde::Deserialize;
use std::sync::{Mutex, OnceLock};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "Black-Parrot-Official/rtm-windows";
pub const REPO_URL: &str = "https://github.com/Black-Parrot-Official/rtm-windows";
pub const RELEASES_URL: &str = "https://github.com/Black-Parrot-Official/rtm-windows/releases";

#[derive(Debug, Clone)]
pub enum Status {
    NeverChecked,
    Checking,
    UpToDate,
    UpdateAvailable(UpdateInfo),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
}

static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();

fn slot() -> &'static Mutex<Status> {
    STATUS.get_or_init(|| Mutex::new(Status::NeverChecked))
}

pub fn status() -> Status {
    slot().lock().map(|g| g.clone()).unwrap_or(Status::NeverChecked)
}

pub fn available() -> Option<UpdateInfo> {
    match status() {
        Status::UpdateAvailable(i) => Some(i),
        _ => None,
    }
}

pub fn check_in_background() {
    // Mark checking only if not already checking — rapid clicks are harmless no-ops.
    {
        let mut g = slot().lock().unwrap();
        if matches!(*g, Status::Checking) { return; }
        *g = Status::Checking;
    }
    std::thread::spawn(|| {
        let next = match fetch_latest() {
            Ok(info) if is_newer(&info.version, CURRENT_VERSION) => Status::UpdateAvailable(info),
            Ok(_) => Status::UpToDate,
            Err(e) => Status::Error(e),
        };
        if let Ok(mut g) = slot().lock() {
            *g = next;
        }
    });
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)] draft: bool,
    #[serde(default)] prerelease: bool,
}

fn fetch_latest() -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let resp = ureq::get(&url)
        .set("User-Agent", &format!("rtm/{CURRENT_VERSION}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("network: {e}"))?;
    let rel: Release = resp.into_json().map_err(|e| format!("parse: {e}"))?;
    if rel.draft || rel.prerelease {
        return Err("latest release is draft/prerelease".into());
    }
    Ok(UpdateInfo {
        version: rel.tag_name.trim_start_matches('v').to_string(),
        url: rel.html_url,
    })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let a = parts(candidate);
    let b = parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y { return x > y; }
    }
    false
}

fn parts(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_compare() {
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("v0.2", "0.1.9"));
    }
}
