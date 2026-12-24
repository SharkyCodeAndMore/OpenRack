//! Steam, the same on Windows and Linux once its folder is known.

use crate::{file_name, list, read, vdf, Game, Launch};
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

pub fn scan(root: &Path) -> Vec<Game> {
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
    let user = last_user(root);
    let played = user.as_deref().map(playtimes).unwrap_or_default();
    let hidden = user.as_deref().map(hidden).unwrap_or_default();
    let mut out = Vec::new();
    for lib in libs {
        let apps = lib.join("steamapps");
        for f in list(&apps) {
            let n = file_name(&f);
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            if let Some(mut g) = read(&f).and_then(|t| manifest(&t, &apps)) {
                let id = g.id.trim_start_matches("steam:").to_string();
                if let Some((minutes, last)) = played.get(&id) {
                    g.playtime = (*minutes > 0).then_some(*minutes);
                    g.last_played = g.last_played.max((*last > 0).then_some(*last));
                }
                g.hidden = hidden.contains(&id);
                art(root, &id, &mut g);
                out.push(g);
            }
        }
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
