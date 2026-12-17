// GitHub-release auto-update check. One HTTP call on startup, in a thread,
// never blocks the UI. If a newer tag exists, store it in UPDATE so the UI
// can show a banner with a link. We don't download/install — one click opens
// the release page in the browser, user runs the installer.

use serde::Deserialize;
use std::sync::OnceLock;
use std::sync::Mutex;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "Black-Parrot-Official/rtm-windows";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
}

static UPDATE: OnceLock<Mutex<Option<UpdateInfo>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<UpdateInfo>> {
    UPDATE.get_or_init(|| Mutex::new(None))
}

pub fn available() -> Option<UpdateInfo> {
    slot().lock().ok().and_then(|g| g.clone())
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

pub fn check_in_background() {
    std::thread::spawn(|| {
        if let Some(info) = fetch_latest() {
            if is_newer(&info.version, CURRENT_VERSION) {
                if let Ok(mut g) = slot().lock() {
                    *g = Some(info);
                }
            }
        }
    });
}

fn fetch_latest() -> Option<UpdateInfo> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let resp = ureq::get(&url)
        .set("User-Agent", &format!("rtm/{CURRENT_VERSION}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .ok()?;
    let rel: Release = resp.into_json().ok()?;
    if rel.draft || rel.prerelease { return None; }
    let v = rel.tag_name.trim_start_matches('v').to_string();
    Some(UpdateInfo { version: v, url: rel.html_url })
}

/// Semver-ish compare: "a" > "b" if any left-aligned numeric component is
/// greater. Non-numeric parts compared lexicographically.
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
