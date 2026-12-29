//! Persistent state (position, data cache) and flag cache in %LOCALAPPDATA%\BslTop10.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::http;
use crate::model::{Race, Region, Snapshot};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Not saved: the widget always starts in World.
    #[serde(skip)]
    pub region: Region,
    /// Race filter (None = all). Not saved either.
    #[serde(skip)]
    pub race: Option<Race>,
    /// Time (Unix) of the next automatic download.
    pub next_fetch: u64,
    /// Time (Unix) of the last successful query, to show "checked HH:MM UTC".
    pub last_check: u64,
    pub snapshot: Option<Snapshot>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("BslTop10")
}

/// Profile of the hidden WebView2.
pub fn webview_dir() -> PathBuf {
    dir().join("webview2")
}

fn state_path() -> PathBuf {
    dir().join("state.json")
}

pub fn load() -> State {
    fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(state: &State) {
    let _ = fs::create_dir_all(dir());
    if let Ok(bytes) = serde_json::to_vec(state) {
        let tmp = state_path().with_extension("tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(tmp, state_path());
        }
    }
}

/// The code comes from the internet: only letters and hyphens are accepted, to stay inside the folder.
fn valid_code(code: &str) -> bool {
    !code.is_empty() && code.len() <= 8 && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

pub fn flag_path(code: &str) -> Option<PathBuf> {
    valid_code(code).then(|| dir().join("flags").join(format!("{code}.png")))
}

/// Downloads the missing flags (40×30 px, flagcdn.com). Called from the download thread.
pub fn download_flags(snapshot: &Snapshot) {
    let _ = fs::create_dir_all(dir().join("flags"));
    // Only the flags that can be seen: the first 10 of each region with each race filter.
    let races = [None, Some(Race::Protoss), Some(Race::Terran), Some(Race::Zerg)];
    let visible = Region::ALL.iter().flat_map(|&g| races.iter().flat_map(move |&r| snapshot.top(g, r)));
    for player in visible {
        let Some(path) = flag_path(&player.flag) else { continue };
        if path.exists() {
            continue;
        }
        if let Ok(response) = http::get(&format!("https://flagcdn.com/w40/{}.png", player.flag)) {
            if response.status == 200 && response.body.starts_with(&[0x89, b'P', b'N', b'G']) {
                let _ = fs::write(&path, &response.body);
            }
        }
    }
}
