//! Steam, the same on Windows and Linux once its folder is known.

use crate::{file_name, list, read, vdf, Game, Launch, Update, UpdateState};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Things Steam installs that are not games.
const NOT_GAMES: &[&str] = &[
    "228980",  // Steamworks Common Redistributables
    "250820",  // SteamVR
    "431960",  // Wallpaper Engine
    "365670",  // Blender
    "431730",  // Aseprite
    "629520",  // Soundpad
    "993090",  // Lossless Scaling
    "1905180", // OBS Studio
    "388080",  // Borderless Gaming
    "607380",  // Borderless Gaming, old id
    "274920",  // FaceRig
    "616720",  // Live2D
    "404790",  // Godot
    "280680",  // Krita
];

fn is_tool(id: &str, name: &str) -> bool {
    NOT_GAMES.contains(&id)
        || name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks")
        || name.ends_with("Dedicated Server")
        || name.ends_with(" SDK")
}

fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = vec![root.to_path_buf()];
    if let Some(t) = read(&root.join("steamapps/libraryfolders.vdf")) {
        let n = vdf::parse(&t);
        for (_, lib) in n.get("libraryfolders").map(|n| n.entries()).unwrap_or(&[]) {
            if let Some(p) = lib.text("path") {
                let p = PathBuf::from(p);
                if !libs.iter().any(|l| crate::dir_key(l) == crate::dir_key(&p)) {
                    libs.push(p);
                }
            }
        }
    }
    libs
}

/// The files that describe each installed game, with the folder they are in.
fn manifests(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for lib in libraries(root) {
        let apps = lib.join("steamapps");
        for f in list(&apps) {
            let n = file_name(&f);
            if n.starts_with("appmanifest_") && n.ends_with(".acf") {
                out.extend(read(&f).map(|t| (apps.clone(), t)));
            }
        }
    }
    out
}

/// Games that Steam wants to update, or is updating, by their id here. `awake` is whether Steam is running.
pub fn updates(root: &Path, awake: bool) -> Vec<(String, Update)> {
    manifests(root).iter().filter_map(|(_, t)| update(t, awake)).collect()
}

fn update(text: &str, awake: bool) -> Option<(String, Update)> {
    const REQUIRED: u32 = 2;
    const INSTALLED: u32 = 4;
    const RUNNING: u32 = 256;
    const PAUSED: u32 = 512;
    const STARTED: u32 = 1024;
    let n = vdf::parse(text);
    let n = n.get("AppState")?;
    let number = |k: &str| n.text(k).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let flags = number("StateFlags") as u32;
    if flags & INSTALLED == 0 || flags & REQUIRED == 0 {
        return None;
    }
    let state = match () {
        _ if flags & PAUSED != 0 => UpdateState::Paused,
        // The file keeps saying that it started even after Steam closes halfway.
        _ if flags & (RUNNING | STARTED) != 0 => if awake { UpdateState::Running } else { UpdateState::Paused },
        _ => UpdateState::Pending,
    };
    // Until an update starts, these numbers are the ones of the previous download.
    let total = (flags & (RUNNING | STARTED) != 0).then(|| number("BytesToDownload")).filter(|t| *t > 0);
    Some((format!("steam:{}", n.text("appid")?), Update { state, total, done: total.map_or(0, |t| number("BytesDownloaded").min(t)) }))
}

pub fn scan(root: &Path, user: Option<&str>) -> Vec<Game> {
    let user = settings_of(root, user);
    let played = user.as_deref().map(playtimes).unwrap_or_default();
    let hidden = user.as_deref().map(hidden).unwrap_or_default();
    let mut out = Vec::new();
    for (apps, text) in manifests(root) {
        let Some(mut g) = manifest(&text, &apps) else { continue };
        let id = g.id.trim_start_matches("steam:").to_string();
        if let Some((minutes, last)) = played.get(&id) {
            g.playtime = (*minutes > 0).then_some(*minutes);
            g.last_played = g.last_played.max((*last > 0).then_some(*last));
        }
        g.hidden = hidden.contains(&id);
        g.achievements = user.as_deref().and_then(|u| unlocked(root, u, &id));
        art(root, &id, &mut g);
        out.push(g);
    }
    out
}

/// One `appmanifest_<id>.acf`. None when it is a tool or is not fully installed.
pub fn manifest(text: &str, apps: &Path) -> Option<Game> {
    let n = vdf::parse(text);
    let n = n.get("AppState")?;
    let (id, name) = (n.text("appid")?, n.text("name")?);
    let flags: u32 = n.text("StateFlags").and_then(|s| s.parse().ok()).unwrap_or(4);
    // Bit 4 = fully installed. It stays on while an update is pending.
    if flags & 4 == 0 || is_tool(id, name) {
        return None;
    }
    let mut g = Game::new("steam", id, name, Launch::Uri(format!("steam://rungameid/{id}")));
    g.dir = n.text("installdir").map(|d| apps.join("common").join(d));
    g.last_played = n.text("LastPlayed").and_then(|s| s.parse().ok()).filter(|t| *t > 0);
    g.size = n.text("SizeOnDisk").and_then(|s| s.parse().ok()).filter(|t| *t > 0);
    g.lookup = Some(("steam".into(), id.into()));
    Some(g)
}

/// The settings folder of a profile, or of the last one used when Steam is closed.
fn settings_of(root: &Path, user: Option<&str>) -> Option<PathBuf> {
    user.filter(|u| !u.is_empty() && u.chars().all(|c| c.is_ascii_digit())).map(|u| root.join("userdata").join(u).join("config")).filter(|p| p.is_dir()).or_else(|| last_user(root))
}

/// The settings folder of the account used most recently.
fn last_user(root: &Path) -> Option<PathBuf> {
    list(&root.join("userdata"))
        .into_iter()
        .map(|d| d.join("config"))
        .filter_map(|p| Some((std::fs::metadata(p.join("localconfig.vdf")).ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
}

/// Games in Steam's Hidden collection. The second file has changes that Steam has not uploaded yet.
fn hidden(config: &Path) -> HashSet<String> {
    ["cloud-storage-namespace-1.modified.json", "cloud-storage-namespace-1.json"]
        .iter()
        .filter_map(|f| read(&config.join("cloudstorage").join(f)))
        .find_map(|t| hidden_collection(&t))
        .unwrap_or_default()
}

/// The file is a list of `[key, { value }]`, and that value is JSON inside a text.
fn hidden_collection(text: &str) -> Option<HashSet<String>> {
    let all: Value = serde_json::from_str(text).ok()?;
    let entry = all.as_array()?.iter().find(|e| e[0] == "user-collections.hidden")?;
    let inner: Value = serde_json::from_str(entry[1]["value"].as_str().unwrap_or("{}")).ok()?;
    let ids = |k: &str| inner[k].as_array().into_iter().flatten().map(|v| v.to_string()).collect::<HashSet<_>>();
    let removed = ids("removed");
    Some(ids("added").into_iter().filter(|i| !removed.contains(i)).collect())
}

/// Minutes played and last time.
fn playtimes(config: &Path) -> HashMap<String, (u64, u64)> {
    let Some(text) = read(&config.join("localconfig.vdf")) else { return HashMap::new() };
    let n = vdf::parse(&text);
    let Some(apps) = n.at(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]) else {
        return HashMap::new();
    };
    let num = |n: &vdf::Node, k: &str| n.text(k).and_then(|s| s.parse().ok()).unwrap_or(0);
    apps.entries().iter().map(|(id, n)| (id.clone(), (num(n, "Playtime"), num(n, "LastPlayed")))).collect()
}

/// Achievements unlocked and in total for one game, or None when it has none or was never played.
pub fn achievements(root: &Path, user: Option<&str>, id: &str) -> Option<(u32, u32)> {
    unlocked(root, &settings_of(root, user)?, id)
}

/// Steam keeps one file with what the game has and another with what each account did, written after playing.
fn unlocked(root: &Path, config: &Path, id: &str) -> Option<(u32, u32)> {
    let account = file_name(config.parent()?);
    let open = |n: String| vdf::binary(&std::fs::read(root.join("appcache/stats").join(n)).ok()?);
    count(&open(format!("UserGameStatsSchema_{id}.bin"))?, &open(format!("UserGameStats_{account}_{id}.bin"))?)
}

/// Achievements come in groups of up to 32, one bit each.
fn count(schema: &vdf::Node, user: &vdf::Node) -> Option<(u32, u32)> {
    let (_, schema) = schema.entries().first()?;
    let (_, user) = user.entries().first()?;
    let (mut done, mut total) = (0, 0);
    for (group, n) in schema.get("stats")?.entries() {
        let Some(bits) = n.get("bits") else { continue };
        // Saved as a signed number.
        let data = user.get(group).and_then(|u| u.text("data")).and_then(|d| d.parse::<i64>().ok()).unwrap_or(0) as u32;
        for bit in bits.entries().iter().filter_map(|(b, _)| b.parse::<u32>().ok()).filter(|b| *b < 32) {
            total += 1;
            done += data >> bit & 1;
        }
    }
    (total > 0).then_some((done, total))
}

/// Art that Steam already downloaded. Older games have fixed names in one folder;
/// newer ones have a folder per picture and a language suffix.
fn art(root: &Path, id: &str, g: &mut Game) {
    let mut files = Vec::new();
    for p in list(&root.join("appcache/librarycache").join(id)) {
        if p.is_dir() { files.extend(list(&p)) } else { files.push(p) }
    }
    let pick = |test: &dyn Fn(&str) -> bool| {
        files
            .iter()
            .filter(|p| test(&file_name(p)))
            .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
            .cloned()
    };
    g.cover = pick(&|n| n.starts_with("library_600x900") || n.starts_with("library_capsule"));
    g.hero = pick(&|n| n.starts_with("library_hero") && !n.contains("blur"));
    g.logo = pick(&|n| n.starts_with("logo") && n.ends_with(".png"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_achievements() {
        let schema = vdf::parse(r#""1" { "stats" { "1" { "bits" { "0" {} "1" {} "31" {} } } "2" { "type" "1" } "3" { "bits" { "0" {} } } } }"#);
        // Bit 5 is not an achievement of the game.
        let user = vdf::parse(r#""cache" { "1" { "data" "-2147483615" } "2" { "data" "7" } }"#);
        assert_eq!(count(&schema, &user), Some((2, 4)));
        assert_eq!(count(&schema, &vdf::parse(r#""cache" {}"#)), Some((0, 4)));
        assert_eq!(count(&vdf::parse(r#""1" { "stats" { "2" { "type" "1" } } }"#), &user), None);
    }

    fn acf(id: &str, name: &str, flags: u32) -> String {
        format!("\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"StateFlags\" \"{flags}\" \"installdir\" \"X\" }}")
    }

    #[test]
    fn installed_game() {
        let g = manifest(&acf("553850", "HELLDIVERS™ 2", 4), Path::new("/s")).unwrap();
        assert_eq!((g.id.as_str(), g.name.as_str()), ("steam:553850", "HELLDIVERS 2"));
        assert_eq!(g.launch, Launch::Uri("steam://rungameid/553850".into()));
    }

    #[test]
    fn tells_updates_apart() {
        let see = |flags: u32, awake| {
            let t = format!("\"AppState\" {{ \"appid\" \"7\" \"StateFlags\" \"{flags}\" \"BytesToDownload\" \"200\" \"BytesDownloaded\" \"50\" }}");
            update(&t, awake).map(|(id, u)| (id == "steam:7", u.state, u.total, u.done))
        };
        assert_eq!(see(4, true), None);
        assert_eq!(see(4 | 64, true), None); // being played
        assert_eq!(see(2 | 1024, true), None); // a first download, not an update
        assert_eq!(see(6, true), Some((true, UpdateState::Pending, None, 0)));
        assert_eq!(see(6 | 1024, true), Some((true, UpdateState::Running, Some(200), 50)));
        assert_eq!(see(6 | 1024, false), Some((true, UpdateState::Paused, Some(200), 50)));
        assert_eq!(see(6 | 512 | 1024, true), Some((true, UpdateState::Paused, Some(200), 50)));
    }

    #[test]
    fn uses_the_open_profile() {
        let root = std::env::temp_dir().join(format!("openrack-users-{}", std::process::id()));
        for u in ["11", "22"] {
            let c = root.join("userdata").join(u).join("config");
            std::fs::create_dir_all(&c).unwrap();
            std::fs::write(c.join("localconfig.vdf"), "").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let see = |u| settings_of(&root, u).map(|p| file_name(p.parent().unwrap())).unwrap();
        assert_eq!((see(Some("11")), see(None), see(Some("")), see(Some("33")), see(Some(".."))), ("11".into(), "22".into(), "22".into(), "22".into(), "22".into()));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_the_hidden_collection() {
        let t = r#"[["other",{"value":"1"}],["user-collections.hidden",{"key":"user-collections.hidden","value":"{\"id\":\"hidden\",\"added\":[1222670,570],\"removed\":[570]}"}]]"#;
        assert_eq!(hidden_collection(t), Some(HashSet::from(["1222670".to_string()])));
        assert_eq!(hidden_collection("[]"), None);
        assert_eq!(hidden_collection("{broken"), None);
    }

    #[test]
    fn skips_tools_and_unfinished_downloads() {
        for (id, name, f) in [("228980", "Steamworks Common Redistributables", 4), ("1", "Proton 10.0", 4), ("2", "Game", 1026)] {
            assert!(manifest(&acf(id, name, f), Path::new("/s")).is_none(), "{name}");
        }
        assert!(manifest(&acf("2", "Updating", 1030), Path::new("/s")).is_some());
    }
}
