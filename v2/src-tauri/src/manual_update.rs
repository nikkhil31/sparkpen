//! Manual update check for installs the Tauri updater cannot update (the Linux .deb).
//!
//! It runs only when the user presses "Check for updates", and asks the same GitHub release
//! as the Mac updater for `downloads.json`. Nothing is sent but the request itself.

use serde::{Deserialize, Serialize};
use std::time::Duration;

const TAURI_CONF: &str = include_str!("../tauri.conf.json");
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ManualUpdate {
    pub latest: String,
    pub current: String,
    pub newer: bool,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
}

/// The updater endpoint from tauri.conf.json, so the host is never hard-coded here.
fn endpoint() -> Result<String, String> {
    let json: serde_json::Value = serde_json::from_str(TAURI_CONF).map_err(|e| e.to_string())?;
    json["plugins"]["updater"]["endpoints"][0]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "no update endpoint configured".to_string())
}

fn host_of(url: &str) -> Option<&str> {
    url.strip_prefix("https://")?.split(['/', '?', '#']).next().filter(|h| !h.is_empty() && !h.contains('@'))
}

/// `latest.json` sits next to `downloads.json`. Query and fragment are dropped; anything that
/// does not end in `/latest.json` is refused.
fn manifest_url(endpoint: &str) -> Result<String, String> {
    host_of(endpoint).ok_or_else(|| "update endpoint is not https".to_string())?;
    let path = endpoint.split(['?', '#']).next().unwrap_or("");
    let dir = path.strip_suffix("/latest.json").ok_or("update endpoint does not end in /latest.json")?;
    Ok(format!("{dir}/downloads.json"))
}

/// Numeric parts and whether a pre-release suffix was present. None for junk.
fn parse(v: &str) -> Option<(Vec<u64>, bool)> {
    let v = v.trim().trim_start_matches('v');
    let v = v.split('+').next().unwrap_or(""); // build metadata first, so `1.0.0+build-5` is plain
    let (core, pre) = match v.split_once('-') {
        Some((c, rest)) => (c, !rest.is_empty()),
        None => (v, false),
    };
    let parts: Vec<u64> = core.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    Some((parts, pre))
}

/// True when `latest` is a newer release than `current`. Compares each dot part as a number;
/// a pre-release suffix sorts before the same plain version (two pre-releases of the same core
/// compare equal). Junk is never newer.
pub fn is_newer(current: &str, latest: &str) -> bool {
    let (Some((mut c, c_pre)), Some((mut l, l_pre))) = (parse(current), parse(latest)) else {
        return false;
    };
    let n = c.len().max(l.len());
    c.resize(n, 0);
    l.resize(n, 0);
    match l.cmp(&c) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => c_pre && !l_pre,
    }
}

fn evaluate(body: &str, current: &str) -> Result<ManualUpdate, String> {
    let m: Manifest = serde_json::from_str(body).map_err(|_| "The release list could not be read.".to_string())?;
    Ok(ManualUpdate { newer: is_newer(current, &m.version), latest: m.version, current: current.to_string() })
}

fn check(current: &str) -> Result<ManualUpdate, String> {
    let endpoint = endpoint()?;
    let url = manifest_url(&endpoint)?;
    let resp = crate::http::get(&url, TIMEOUT).map_err(|e| match e {
        crate::http::HttpError::Timeout => "The update server did not answer in time.".to_string(),
        crate::http::HttpError::Transport(_) => "Could not reach the update server.".to_string(),
    })?;
    if resp.status != 200 {
        return Err(format!("The update server answered {}.", resp.status));
    }
    evaluate(&resp.body, current)
}

#[tauri::command]
pub async fn check_manual_update(app: tauri::AppHandle) -> Result<ManualUpdate, String> {
    let current = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || check(&current)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numerically_per_part() {
        assert!(is_newer("0.2.3", "0.2.10"));
        assert!(!is_newer("0.2.10", "0.2.3"));
        assert!(!is_newer("0.2.3", "0.2.3"));
        assert!(is_newer("0.9.9", "1.0.0"));
        assert!(!is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.2", "0.2.1"));
    }

    #[test]
    fn junk_is_never_newer() {
        assert!(!is_newer("0.2.3", "banana"));
        assert!(!is_newer("0.2.3", ""));
        assert!(!is_newer("junk", "0.2.4"));
        assert!(!is_newer("0.2.3", "0.2.x"));
    }

    #[test]
    fn prerelease_sorts_before_the_plain_version() {
        assert!(!is_newer("0.2.4", "0.2.4-rc.1"));
        assert!(is_newer("0.2.4-rc.1", "0.2.4"));
        assert!(is_newer("0.2.3", "0.2.4-rc.1"));
        assert!(!is_newer("0.2.4-rc.1", "0.2.4-rc.1"));
    }

    #[test]
    fn endpoint_comes_from_the_config_and_is_https() {
        let e = endpoint().unwrap();
        assert!(host_of(&e).is_some());
        assert!(manifest_url(&e).unwrap().ends_with("/releases/latest/download/downloads.json"));
        assert!(manifest_url("http://x.test/a/latest.json").is_err());
    }

    #[test]
    fn manifest_url_drops_query_and_requires_latest_json() {
        let u = manifest_url("https://h.test/storage/stable/latest.json?x=1#f").unwrap();
        assert_eq!(u, "https://h.test/storage/stable/downloads.json");
        assert!(manifest_url("https://h.test/stable/other.json").is_err());
    }

    #[test]
    fn build_metadata_is_not_a_prerelease() {
        assert!(!is_newer("1.0.0", "1.0.0+build-5"));
        assert!(!is_newer("1.0.0+build-5", "1.0.0"));
    }

    #[test]
    fn evaluate_reads_only_the_version() {
        let r = evaluate(r#"{"version":"0.2.10","files":{"x":"y"}}"#, "0.2.3").unwrap();
        assert!(r.newer);
        assert_eq!(r.latest, "0.2.10");
        assert!(!evaluate(r#"{"version":"0.2.3"}"#, "0.2.3").unwrap().newer);
        assert!(evaluate("not json", "0.2.3").is_err());
    }
}
