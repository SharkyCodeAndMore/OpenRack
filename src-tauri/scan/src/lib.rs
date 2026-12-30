//! Finds the games installed on this computer.
//!
//! Each launcher has its own module. Parsers take plain paths or text, so the
//! Linux ones can be tested on Windows and the other way around.

pub mod epic;
pub mod linux;
pub mod steam;
pub mod vdf;
pub mod xbox;
#[cfg(windows)]
pub mod icon;
#[cfg(windows)]
pub mod store;
#[cfg(windows)]
pub mod windows;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Launch {
    /// A link that the launcher itself handles, such as `steam://rungameid/1`.
    Uri(String),
    Exe { path: PathBuf, args: Vec<String> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    /// Launcher key: steam, epic, xbox, riot, ea, ubisoft, gog, battlenet, rockstar, heroic, lutris, other, manual.
    pub source: String,
    pub launch: Launch,
    pub dir: Option<PathBuf>,
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    /// Unix seconds.
    pub last_played: Option<u64>,
    /// Minutes.
    pub playtime: Option<u64>,
    pub size: Option<u64>,
    /// Hidden by the person in the launcher itself.
    pub hidden: bool,
    /// Unlocked and total.
    pub achievements: Option<(u32, u32)>,
    /// Platform and id used to look for art online.
    pub lookup: Option<(String, String)>,
}

/// A newer version of a game, as its launcher tells it.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub state: UpdateState,
    /// Bytes to download, when the launcher says how many.
    pub total: Option<u64>,
    pub done: u64,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum UpdateState {
    Pending,
    Running,
    Paused,
}

impl Game {
    pub fn new(source: &str, key: &str, name: &str, launch: Launch) -> Self {
        Game {
            id: format!("{source}:{key}"),
            name: clean_name(name),
            source: source.into(),
            launch,
            dir: None,
            cover: None,
            hero: None,
            logo: None,
            icon: None,
            last_played: None,
            playtime: None,
            size: None,
            hidden: false,
            achievements: None,
            lookup: None,
        }
    }
}

/// Removes trademark signs and repeated spaces.
pub fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Same folder, ignoring case, slashes and a trailing separator.
pub fn dir_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) { s.to_lowercase() } else { s.to_string() }
}

/// Every game found, without repeats. `icons` is where extracted icons are kept.
pub fn scan(icons: &Path) -> Vec<Game> {
    #[cfg(windows)]
    let found = windows::scan(icons);
    #[cfg(not(windows))]
    let found = {
        let _ = icons;
        linux::scan()
    };
    dedupe(found)
}

/// Keeps the first game for each folder: launchers are scanned from most to least specific.
pub fn dedupe(games: Vec<Game>) -> Vec<Game> {
    let mut out: Vec<Game> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    for g in games {
        if out.iter().any(|o| o.id == g.id) {
            continue;
        }
        if let Some(d) = &g.dir {
            let k = dir_key(d);
            if dirs.iter().any(|x| *x == k || k.starts_with(&format!("{x}/"))) {
                continue;
            }
            dirs.push(k);
        }
        out.push(g);
    }
    out
}

pub(crate) fn read(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    let s = String::from_utf8_lossy(&b);
    Some(s.trim_start_matches('\u{feff}').to_string())
}

pub(crate) fn list(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

pub(crate) fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}
