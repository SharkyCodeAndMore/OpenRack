//! Linux: Steam, Heroic (Epic, GOG and Amazon), Lutris and desktop entries.

use crate::{file_name, list, read, steam, Game, Launch};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn scan() -> Vec<Game> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let mut out = scan_home(&home);
    let lutris = std::process::Command::new("lutris").args(["-l", "-o", "-j"]).output();
    if let Ok(o) = lutris {
        out.extend(lutris_list(&String::from_utf8_lossy(&o.stdout)));
    }
    let mut dirs = vec![
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    dirs.dedup();
    for f in dirs.iter().flat_map(|d| list(d)).filter(|f| f.extension().is_some_and(|e| e == "desktop")) {
        if let Some(g) = read(&f).and_then(|t| desktop(&t, &file_name(&f))) {
            // Steam and Lutris also write desktop entries for the games they have.
            if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&g.name)) {
                out.push(g);
            }
        }
    }
    out
}

pub fn scan_home(home: &Path) -> Vec<Game> {
    let mut out = Vec::new();
    // The first ones are usually links to the same folder, so one is enough.
    let steam_dirs = [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"];
    let mut seen: Vec<PathBuf> = Vec::new();
    for d in steam_dirs.iter().map(|d| home.join(d)).filter(|d| d.join("steamapps").is_dir()) {
        let real = d.canonicalize().unwrap_or(d);
        if !seen.contains(&real) {
            out.extend(steam::scan(&real, None));
            seen.push(real);
        }
    }
    for base in [".config/heroic", ".var/app/com.heroicgameslauncher.hgl/config/heroic"] {
        out.extend(heroic(&home.join(base)));
    }
    out
}

pub fn heroic(base: &Path) -> Vec<Game> {
    let json = |p: &str| read(&base.join(p)).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let mut out = Vec::new();
    let mut add = |runner: &str, platform: &str, app: &str, name: &str, dir: Option<&str>| {
        let mut g = Game::new("heroic", app, name, Launch::Uri(format!("heroic://launch/{runner}/{app}")));
        g.dir = dir.map(PathBuf::from);
        g.lookup = Some((platform.into(), app.into()));
        out.push(g);
    };
    if let Some(Value::Object(m)) = json("legendaryConfig/legendary/installed.json") {
        for (app, v) in m.iter().filter(|(_, v)| v["is_dlc"] != true) {
            add("legendary", "epic", app, v["title"].as_str().unwrap_or(app), v["install_path"].as_str());
        }
    }
    if let Some(v) = json("gog_store/installed.json") {
        for v in v["installed"].as_array().into_iter().flatten().filter(|v| v["is_dlc"] != true) {
            let (Some(app), dir) = (v["appName"].as_str(), v["install_path"].as_str()) else { continue };
            // This file has no title; the folder carries the game's name.
            let name = dir.map(|d| file_name(Path::new(d))).unwrap_or_else(|| app.to_string());
            add("gog", "gog", app, &name, dir);
        }
    }
    out
}

pub fn lutris_list(text: &str) -> Vec<Game> {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["runner"] != "steam")
        .filter_map(|v| {
            let id = v["id"].as_u64()?;
            let mut g = Game::new("lutris", &id.to_string(), v["name"].as_str()?, Launch::Uri(format!("lutris:rungameid/{id}")));
            g.dir = v["directory"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from);
            Some(g)
        })
        .collect()
}

/// Desktop entries in the Game category, plus OpenCapture, which shows a console's games.
pub fn desktop(text: &str, file: &str) -> Option<Game> {
    let main = text.split("[Desktop Entry]").nth(1)?;
    let main = main.split("\n[").next()?;
    let get = |k: &str| main.lines().find_map(|l| l.strip_prefix(k)?.trim_start().strip_prefix('=').map(|s| s.trim().to_string()));
    let name = get("Name")?;
    let yes = |k: &str| get(k).is_some_and(|v| v == "true");
    let cats = get("Categories").unwrap_or_default();
    let is_game = cats.split(';').any(|c| c == "Game");
    let launcher = ["steam", "lutris", "heroic", "bottles", "openrack"].iter().any(|l| file.to_lowercase().contains(l));
    let own = name == "OpenCapture";
    if yes("NoDisplay") || yes("Hidden") || yes("Terminal") || !(own || (is_game && !launcher)) {
        return None;
    }
    let mut args = split_exec(&get("Exec")?);
    if args.is_empty() || args.iter().any(|a| a.starts_with("steam://")) {
        return None;
    }
    let path = PathBuf::from(args.remove(0));
    let mut g = Game::new("other", file.trim_end_matches(".desktop"), &name, Launch::Exe { path, args });
    g.icon = get("Icon").map(PathBuf::from).filter(|p| p.is_absolute());
    Some(g)
}

/// Splits an Exec line, honoring quotes and dropping field codes such as %U.
fn split_exec(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => { quoted = !quoted; any = true; }
            '\\' if quoted => cur.extend(it.next()),
            '%' => match it.next() { Some('%') => cur.push('%'), _ => {} },
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() { out.push(cur); }
    // Flatpak wraps file arguments as @@u %U @@; both markers are noise without a file.
    out.retain(|a| !a.starts_with("@@"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_home() {
        let home = std::env::temp_dir().join(format!("openrack-home-{}", std::process::id()));
        let w = |p: &str, t: &str| {
            let p = home.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(".local/share/Steam/steamapps/appmanifest_413150.acf", r#""AppState" { "appid" "413150" "name" "Stardew Valley" "StateFlags" "4" "installdir" "Stardew Valley" }"#);
        w(".local/share/Steam/userdata/1/config/localconfig.vdf", r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "413150" { "Playtime" "90" "LastPlayed" "5" } } } } } }"#);
        w(".local/share/Steam/appcache/librarycache/413150/library_600x900.jpg", "x");
        w(".config/heroic/legendaryConfig/legendary/installed.json", r#"{"Sugar":{"title":"Rocket League","install_path":"/g/rl","is_dlc":false}}"#);
        w(".config/heroic/gog_store/installed.json", r#"{"installed":[{"appName":"1207658924","install_path":"/g/The Witcher"}]}"#);
        let g = scan_home(&home);
        std::fs::remove_dir_all(&home).unwrap();
        let names: Vec<_> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Stardew Valley", "Rocket League", "The Witcher"]);
        assert_eq!((g[0].playtime, g[0].last_played), (Some(90), Some(5)));
        assert!(g[0].cover.is_some());
    }

    #[test]
    fn desktop_entries() {
        let d = |n: &str, c: &str, e: &str| desktop(&format!("[Desktop Entry]\nName={n}\nCategories={c}\nExec={e}\n[Desktop Action x]\nName=no\n"), "a.desktop");
        let g = d("SuperTux", "Game;Arcade;", "\"/opt/super tux/run\" --full %U").unwrap();
        assert_eq!(g.launch, Launch::Exe { path: "/opt/super tux/run".into(), args: vec!["--full".into()] });
        assert!(d("OpenCapture", "AudioVideo;", "/opt/OpenCapture/opencapture %U").is_some());
        assert!(d("Editor", "Utility;", "x").is_none());
        assert!(d("Portal", "Game;", "steam steam://rungameid/400").is_none());
    }

    #[test]
    fn lutris_json() {
        let g = lutris_list(r#"[{"id":3,"name":"Osu","runner":"linux","directory":""},{"id":4,"name":"X","runner":"steam"}]"#);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].launch, Launch::Uri("lutris:rungameid/3".into()));
    }
}
