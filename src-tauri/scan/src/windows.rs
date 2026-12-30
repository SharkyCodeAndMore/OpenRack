//! Windows: registry entries of each launcher, then any other installed program that looks like a game.

use crate::{dir_key, epic, file_name, icon, list, read, steam, store, xbox, Game, Launch, Update, UpdateState};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use winreg::{enums::*, RegKey, HKEY};

const STEAM: &str = r"Software\Valve\Steam";

struct Program {
    key: String,
    name: String,
    publisher: String,
    location: Option<PathBuf>,
    icon: Option<PathBuf>,
    uninstall: String,
}

/// Programs that are not recognizable as games from their files, but belong on the shelf.
const ALWAYS: &[&str] = &["OpenCapture", "YuKatáán", "Minecraft Launcher"];

const NEVER: &[&str] = &[
    "steam", "epic games launcher", "battle.net", "ea app", "ubisoft connect", "gog galaxy", "riot client",
    "riot vanguard", "rockstar games launcher", "rockstar games sdk", "openrack", "openclips", "unity hub", "epic online services",
];

pub fn scan(icons: &Path) -> Vec<Game> {
    let programs = programs();
    let mut out = Vec::new();
    if let Some(p) = steam_root() {
        out.extend(steam::scan(&p, steam_active().as_deref()));
    }
    let data = program_data();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.extend(epic::installations(&Path::new(&local).join("com.epicgames.eglv2")));
    }
    out.extend(epic::manifests(&data.join(r"Epic\EpicGamesLauncher\Data\Manifests")));
    for p in &programs {
        if let Some(d) = &p.location {
            out.extend(epic::from_uninstall(&p.uninstall, &p.name, &d.to_string_lossy()));
        }
    }
    for c in 'A'..='Z' {
        let drive = PathBuf::from(format!("{c}:\\"));
        if drive.is_dir() {
            out.extend(xbox::scan(&xbox::library(&drive)));
        }
    }
    riot(&data, &programs, &mut out);
    ubisoft(&programs, &mut out);
    gog(&mut out);
    let mut out: Vec<Game> = out.into_iter().filter(|g| g.dir.as_ref().is_none_or(|d| d.exists())).collect();
    others(&programs, &mut out);
    out.extend(store::scan(icons));
    for g in out.iter_mut().filter(|g| g.icon.is_none() && g.source != "steam") {
        let exe = match &g.launch {
            Launch::Exe { path, .. } => Some(path.clone()),
            _ => g.dir.as_deref().and_then(main_exe),
        };
        g.icon = exe.and_then(|e| icon::cached(&e, icons));
    }
    out
}

/// Steam's folder.
fn steam_root() -> Option<PathBuf> {
    text(HKEY_CURRENT_USER, STEAM, "SteamPath").map(PathBuf::from)
}

/// The profile open in Steam right now, by the name of its folder. None when Steam is closed.
fn steam_active() -> Option<String> {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!(r"{STEAM}\ActiveProcess")).ok()?;
    k.get_value::<u32, _>("ActiveUser").ok().filter(|u| *u != 0).map(|u| u.to_string())
}

pub fn steam_program() -> Option<String> {
    text(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamExe").map(|p| p.replace('/', "\\"))
}

pub fn epic_program() -> Option<String> {
    handler("com.epicgames.launcher", "epicgameslauncher.exe")
}

/// The program that handles a launcher's links, only if it is the expected one.
fn handler(scheme: &str, name: &str) -> Option<String> {
    let c = text(HKEY_CLASSES_ROOT, &format!(r"{scheme}\shell\open\command"), "")?;
    handled_by(&c, name)
}

/// From `"C:\...\EpicGamesLauncher.exe" "%1"`, or the same without quotes.
fn handled_by(command: &str, name: &str) -> Option<String> {
    let c = command.trim();
    let p = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => &c[..c.to_ascii_lowercase().find(".exe")? + 4],
    };
    p.to_lowercase().ends_with(&format!("\\{name}")).then(|| p.to_string())
}

/// How to open a launcher with its own window, or None when it is not installed.
pub fn launcher(source: &str) -> Option<Launch> {
    let local = |path: &str, value: &str| text(HKEY_LOCAL_MACHINE, path, value).map(PathBuf::from);
    let program = match source {
        "steam" => {
            // It may be running without a window: this link shows it, and starting it again does not always.
            return steam_program().filter(|p| Path::new(p).is_file()).map(|_| Launch::Uri("steam://open/games".into()));
        }
        "xbox" => {
            let app = text(HKEY_CLASSES_ROOT, "msxbox", "URL Protocol").is_some();
            return app.then(|| Launch::Uri(r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App".into()));
        }
        "epic" => epic_program()?.into(),
        "riot" => riot_client(&program_data())?,
        "battlenet" => handler("battlenet", "battle.net.exe")?.into(),
        "ea" => handler("origin2", "ealauncher.exe")?.into(),
        "ubisoft" => handler("uplay", "ubisoftconnect.exe").or_else(|| handler("uplay", "upc.exe"))?.into(),
        "gog" => local(r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths", "client")?.join("GalaxyClient.exe"),
        "rockstar" => local(r"SOFTWARE\WOW6432Node\Rockstar Games\Launcher", "InstallFolder")?.join("Launcher.exe"),
        _ => return None,
    };
    program.is_file().then(|| Launch::Exe { path: program, args: vec![] })
}

fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into())
}

/// Whether Steam says that one of its games is running.
pub fn steam_game_running() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").and_then(|k| k.get_value::<u32, _>("RunningAppID")).unwrap_or(0) != 0
}

/// Whether the taskbar is light. Windows keeps it apart from the color of the apps.
pub fn light_taskbar() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme")).unwrap_or(0) != 0
}

fn text(root: HKEY, path: &str, value: &str) -> Option<String> {
    RegKey::predef(root).open_subkey(path).ok()?.get_value(value).ok()
}

/// An icon entry can be quoted and can end in `,0`.
fn icon_path(s: &str) -> PathBuf {
    let s = s.trim().trim_matches('"');
    let s = match s.rsplit_once(',') {
        Some((p, n)) if n.trim().parse::<i32>().is_ok() => p,
        _ => s,
    };
    PathBuf::from(s.trim_matches('"'))
}

fn programs() -> Vec<Program> {
    const U: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    for (root, flag) in [(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, 0)] {
        let Ok(k) = RegKey::predef(root).open_subkey_with_flags(U, KEY_READ | flag) else { continue };
        for key in k.enum_keys().flatten() {
            let Ok(e) = k.open_subkey(&key) else { continue };
            let s = |n: &str| e.get_value::<String, _>(n).unwrap_or_default();
            if s("DisplayName").is_empty() || e.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                continue;
            }
            let icon = Some(s("DisplayIcon")).filter(|s| !s.is_empty()).map(|s| icon_path(&s));
            let loc = s("InstallLocation");
            let loc = loc.trim().trim_matches('"');
            let location = if loc.is_empty() {
                icon.as_ref().filter(|i| is_program(i)).and_then(|i| i.parent()).map(Path::to_path_buf)
            } else {
                Some(PathBuf::from(loc.replace('/', "\\").trim_end_matches('\\')))
            };
            out.push(Program { key, name: s("DisplayName"), publisher: s("Publisher"), location, icon, uninstall: s("UninstallString") });
        }
    }
    out
}

/// An .exe that is not an installer or a helper.
fn is_program(p: &Path) -> bool {
    let n = file_name(p).to_lowercase();
    n.ends_with(".exe") && !["unins", "setup", "install", "crash", "redist", "update", "helper", "service"].iter().any(|w| n.contains(w))
}

fn main_exe(dir: &Path) -> Option<PathBuf> {
    list(dir).into_iter().filter(|p| is_program(p)).max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
}

fn riot_client(data: &Path) -> Option<PathBuf> {
    read(&data.join(r"Riot Games\RiotClientInstalls.json"))
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["rc_default"].as_str().or(v["rc_live"].as_str()).map(|s| PathBuf::from(s.replace('/', "\\"))))
        .filter(|p| p.is_file())
}

fn riot(data: &Path, programs: &[Program], out: &mut Vec<Game>) {
    let Some(client) = riot_client(data) else { return };
    for d in list(&data.join(r"Riot Games\Metadata")) {
        let full = file_name(&d);
        let Some((product, line)) = full.split_once('.') else { continue };
        let Some(dir) = read(&d.join(format!("{full}.product_settings.yaml"))).and_then(|t| riot_folder(&t)) else { continue };
        let name = programs.iter().find(|p| p.key == format!("Riot Game {full}")).map(|p| p.name.clone()).unwrap_or_else(|| product.replace('_', " "));
        let args = vec![format!("--launch-product={product}"), format!("--launch-patchline={line}")];
        let mut g = Game::new("riot", &full, &name, Launch::Exe { path: client.clone(), args });
        g.dir = Some(dir);
        g.icon = Some(d.join(format!("{full}.ico"))).filter(|p| p.is_file());
        g.lookup = Some(("riot".into(), product.into()));
        out.push(g);
    }
}

/// The achievements of a Steam game right now.
pub fn achievements(id: &str) -> Option<(u32, u32)> {
    steam::achievements(&steam_root()?, steam_active().as_deref(), id.strip_prefix("steam:")?)
}

/// Games with a newer version, for the launchers that write it down: Steam and Riot.
pub fn updates(steam_awake: bool) -> Vec<(String, Update)> {
    let mut out = steam_root().map(|p| steam::updates(&p, steam_awake)).unwrap_or_default();
    for d in list(&program_data().join(r"Riot Games\Metadata")) {
        let full = file_name(&d);
        if read(&d.join(format!("{full}.update-status.json"))).is_some_and(|t| riot_update(&t)) {
            out.push((format!("riot:{full}"), Update { state: UpdateState::Pending, total: None, done: 0 }));
        }
    }
    out
}

fn riot_update(text: &str) -> bool {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    v["status"]["updateAvailable"] == true || v["status"]["updateRequired"] == true
}

fn riot_folder(yaml: &str) -> Option<PathBuf> {
    let v = yaml.lines().find_map(|l| l.strip_prefix("product_install_full_path:"))?;
    let v = v.trim().trim_matches('"').replace('/', "\\");
    (!v.is_empty()).then(|| PathBuf::from(v))
}

fn ubisoft(programs: &[Program], out: &mut Vec<Game>) {
    let path = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { return };
    for id in k.enum_keys().flatten() {
        let Some(dir) = text(HKEY_LOCAL_MACHINE, &format!("{path}\\{id}"), "InstallDir") else { continue };
        let dir = PathBuf::from(dir.replace('/', "\\").trim_end_matches('\\'));
        let name = programs.iter().find(|p| p.key == format!("Uplay Install {id}")).map(|p| p.name.clone()).unwrap_or_else(|| file_name(&dir));
        let mut g = Game::new("ubisoft", &id, &name, Launch::Uri(format!("uplay://launch/{id}/0")));
        g.lookup = Some(("uplay".into(), id));
        g.dir = Some(dir);
        out.push(g);
    }
}

fn gog(out: &mut Vec<Game>) {
    let path = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { return };
    for id in k.enum_keys().flatten() {
        let get = |v: &str| text(HKEY_LOCAL_MACHINE, &format!("{path}\\{id}"), v).filter(|s| !s.is_empty());
        let (Some(name), Some(exe)) = (get("gameName"), get("exe")) else { continue };
        if get("dependsOn").is_some() {
            continue; // DLC
        }
        let mut g = Game::new("gog", &id, &name, Launch::Exe { path: exe.into(), args: vec![] });
        g.dir = get("path").map(PathBuf::from);
        g.lookup = Some(("gog".into(), id));
        out.push(g);
    }
}

fn others(programs: &[Program], out: &mut Vec<Game>) {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).map(|p| dir_key(&p)).unwrap_or_default();
    let known: Vec<String> = out.iter().filter_map(|g| g.dir.as_deref()).map(dir_key).collect();
    for p in programs {
        let Some(dir) = p.location.clone().filter(|d| d.is_dir()) else { continue };
        let k = dir_key(&dir);
        let low = p.name.to_lowercase();
        let always = ALWAYS.iter().any(|n| p.name.starts_with(n));
        let shared = k == home || k.len() <= 3 || k.ends_with("/program files") || k.ends_with("/program files (x86)");
        let taken = known.iter().any(|x| *x == k || k.starts_with(&format!("{x}/")) || x.starts_with(&format!("{k}/")));
        if shared || taken || p.key.starts_with("Steam App") || NEVER.iter().any(|n| low == *n || low.starts_with(&format!("{n} "))) {
            continue;
        }
        if !always && !looks_like_game(&dir) {
            continue;
        }
        let Some(exe) = p.icon.clone().filter(|i| is_program(i) && i.is_file()).or_else(|| main_exe(&dir)) else { continue };
        let pb = p.publisher.to_lowercase();
        let source = match () {
            _ if pb.contains("electronic arts") => "ea",
            _ if pb.contains("blizzard") => "battlenet",
            _ if pb.contains("rockstar") => "rockstar",
            _ => "other",
        };
        // Some installers put the version in the name: "OpenCapture 0.8.0".
        let name = match p.name.rsplit_once(' ') {
            Some((n, v)) if v.contains('.') && v.chars().all(|c| c.is_ascii_digit() || c == '.') => n,
            _ => &p.name,
        };
        let mut g = Game::new(source, &p.key, name, Launch::Exe { path: exe, args: vec![] });
        g.dir = Some(dir);
        out.push(g);
    }
}

/// Looks for files that game engines and anti-cheats leave, a few folders deep.
fn looks_like_game(dir: &Path) -> bool {
    const FILES: &[&str] = &["unityplayer.dll", "gameassembly.dll", "steam_api.dll", "steam_api64.dll", "data.win", "ace-service64.exe", "easyanticheat_eos.sys", "beservice_x64.exe", "beservice.exe"];
    let mut queue = VecDeque::from([(dir.to_path_buf(), 0)]);
    let mut left = 2500;
    while let Some((d, depth)) = queue.pop_front() {
        let Ok(r) = std::fs::read_dir(&d) else { continue };
        for e in r.flatten() {
            left -= 1;
            if left == 0 {
                return false;
            }
            let n = e.file_name().to_string_lossy().to_lowercase();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < 5 {
                    queue.push_back((e.path(), depth + 1));
                }
            } else if FILES.contains(&n.as_str()) || n.ends_with("-shipping.exe") {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_entries() {
        assert_eq!(icon_path("\"C:\\A b\\x.exe\",0"), PathBuf::from("C:\\A b\\x.exe"));
        assert_eq!(icon_path("C:\\a,b\\x.exe"), PathBuf::from("C:\\a,b\\x.exe"));
    }

    #[test]
    fn link_handlers() {
        let epic = |c: &str| handled_by(c, "epicgameslauncher.exe");
        assert_eq!(epic(r#""C:\A b\EpicGamesLauncher.exe" "%1""#).as_deref(), Some(r"C:\A b\EpicGamesLauncher.exe"));
        assert_eq!(epic(r#"C:\A b\EpicGamesLauncher.exe "%1""#).as_deref(), Some(r"C:\A b\EpicGamesLauncher.exe"));
        assert_eq!((epic(r#""C:\x\other.exe" "%1""#), epic("nothing"), epic("")), (None, None, None));
    }

    #[test]
    fn riot_updates() {
        assert!(!riot_update(r#"{"status":{"updateAvailable":false,"updateRequired":false}}"#));
        assert!(riot_update(r#"{"status":{"updateAvailable":true,"updateRequired":false}}"#));
        assert!(!riot_update("") && !riot_update("{broken"));
    }

    #[test]
    fn riot_yaml() {
        assert_eq!(riot_folder("a: 1\nproduct_install_full_path: \"D:/Riot Games/VALORANT/live\"\n"), Some("D:\\Riot Games\\VALORANT\\live".into()));
    }
}
