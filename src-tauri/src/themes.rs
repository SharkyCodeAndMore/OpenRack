//! Themes shared by OpenRack, OpenCapture and OpenClips. The format is in docs/themes.md.
//!
//! A theme is only data. Everything here is checked before it is used, and a file that does not
//! follow the rules is skipped.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// They come with every app, so a file cannot take their place.
const OFFICIAL: [&str; 6] = ["vitrina", "nogal", "papel", "arcade", "cenote", "cartucho"];
const FORMAT: u64 = 1;
const EXT: &str = "opentheme";
const MAX_FILE: u64 = 32 << 20;
const MAX_IMAGE: u64 = 16 << 20;
const MAX_JSON: u64 = 64 << 10;
const MAX_ENTRIES: usize = 32;
const MAX_THEMES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(try_from = "String")]
struct Color(String);

impl TryFrom<String> for Color {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let ok = matches!(s.len(), 7 | 9) && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if ok { Ok(Color(s.to_ascii_lowercase())) } else { Err("not a color") }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Colors {
    background: Color,
    surface: Color,
    raised: Color,
    hover: Color,
    text: Color,
    muted: Color,
    line: Color,
    accent: Color,
    on_accent: Color,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scheme {
    Dark,
    Light,
}

/// The shelf. What is missing is worked out from the colors, in ui/theme.js.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Shelf {
    top: Option<Color>,
    front: Option<Color>,
    front_ink: Option<Color>,
    edge: Option<Color>,
    spine: Option<Color>,
    shadow: Option<Color>,
    glow: Option<Color>,
    case_radius: Option<f32>,
    cover_filter: Option<Filter>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Filter {
    grayscale: f32,
    contrast: f32,
    sepia: f32,
    hue_rotate: f32,
    saturate: f32,
    brightness: f32,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { grayscale: 0., contrast: 1., sepia: 0., hue_rotate: 0., saturate: 1., brightness: 1. }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Apps {
    openrack: Option<Shelf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    id: String,
    name: BTreeMap<String, String>,
    #[serde(default)]
    author: String,
    #[serde(default)]
    version: String,
    scheme: Scheme,
    colors: Colors,
    #[serde(default)]
    apps: Apps,
}

/// The text goes to the interface, which says it in the person's language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bad {
    Invalid,
    /// Made for a later version of the format.
    Newer,
    Official,
    /// The disk did not let us.
    Io,
}

impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Bad::Invalid => "invalid",
            Bad::Newer => "newer",
            Bad::Official => "official",
            Bad::Io => "io",
        })
    }
}

fn valid_id(id: &str) -> bool {
    let device = matches!(id, "con" | "prn" | "aux" | "nul")
        || (id.len() == 4 && (id.starts_with("com") || id.starts_with("lpt")) && id.as_bytes()[3].is_ascii_digit());
    (1..=40).contains(&id.len()) && !device && !id.starts_with('-') && id.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

fn valid_text(s: &str, max: usize) -> bool {
    s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn valid_entry(name: &str) -> bool {
    if matches!(name, "theme.json" | "images/") {
        return true;
    }
    let Some((stem, ext)) = name.strip_prefix("images/").and_then(|n| n.rsplit_once('.')) else { return false };
    (1..=64).contains(&stem.len())
        && stem.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        && matches!(ext, "png" | "jpg" | "jpeg" | "webp")
}

impl Theme {
    fn check(&self) -> bool {
        let within = |v: f32, min: f32, max: f32| v >= min && v <= max;
        let shelf = self.apps.openrack.as_ref().is_none_or(|s| {
            s.case_radius.is_none_or(|r| within(r, 0., 16.))
                && s.cover_filter.as_ref().is_none_or(|f| {
                    within(f.grayscale, 0., 1.) && within(f.contrast, 0., 3.) && within(f.sepia, 0., 1.)
                        && within(f.hue_rotate, -360., 360.) && within(f.saturate, 0., 4.) && within(f.brightness, 0., 2.)
                })
        });
        valid_id(&self.id)
            && self.name.get("en").is_some_and(|n| !n.trim().is_empty())
            && self.name.len() <= 40
            && self.name.iter().all(|(k, n)| valid_text(k, 16) && valid_text(n, 40))
            && valid_text(&self.author, 80)
            && valid_text(&self.version, 20)
            && shelf
    }
}

fn read(source: impl Read + Seek) -> Result<Theme, Bad> {
    let bad = |_| Bad::Invalid;
    let mut zip = zip::ZipArchive::new(source).map_err(bad)?;
    if zip.len() > MAX_ENTRIES {
        return Err(Bad::Invalid);
    }
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).map_err(bad)?;
        // The exact bytes of the name, before any clean up.
        let name = std::str::from_utf8(e.name_raw()).map_err(|_| Bad::Invalid)?;
        if !valid_entry(name) || e.is_symlink() || e.encrypted() || e.size() > MAX_IMAGE {
            return Err(Bad::Invalid);
        }
    }
    let mut text = Vec::new();
    // One byte over the limit is enough to know, whatever size the file says it has.
    zip.by_name("theme.json").map_err(bad)?.take(MAX_JSON + 1).read_to_end(&mut text).map_err(|_| Bad::Invalid)?;
    if text.len() as u64 > MAX_JSON {
        return Err(Bad::Invalid);
    }
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    let json: serde_json::Value = serde_json::from_slice(text).map_err(|_| Bad::Invalid)?;
    match json["format"].as_u64() {
        Some(FORMAT) => {}
        Some(n) if n > FORMAT => return Err(Bad::Newer),
        _ => return Err(Bad::Invalid),
    }
    let theme: Theme = serde_json::from_value(json).map_err(|_| Bad::Invalid)?;
    if theme.check() { Ok(theme) } else { Err(Bad::Invalid) }
}

/// The folder that the three apps share.
fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    return Some(PathBuf::from(std::env::var_os("APPDATA")?).join("OpenThemes"));
    #[cfg(not(windows))]
    return Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share/openthemes"));
}

/// Names of the theme files, in order.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == EXT))
        .collect();
    out.sort();
    out.truncate(MAX_THEMES);
    out
}

fn installed(dir: &Path) -> Vec<Theme> {
    let mut seen = HashSet::new();
    files(dir)
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            if !m.is_file() || m.len() > MAX_FILE {
                return None;
            }
            let t = read(std::io::BufReader::new(std::fs::File::open(&p).ok()?)).ok()?;
            let named = p.file_stem().is_some_and(|s| s == t.id.as_str());
            (named && !OFFICIAL.contains(&t.id.as_str()) && seen.insert(t.id.clone())).then_some(t)
        })
        .collect()
}

/// Written aside and renamed, so another app never reads half a file.
fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), Bad> {
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&tmp, bytes))
        .and_then(|_| std::fs::rename(&tmp, dir.join(name)))
        .map_err(|_| {
            let _ = std::fs::remove_file(&tmp);
            Bad::Io
        })
}

fn install(dir: &Path, file: &Path) -> Result<Theme, Bad> {
    let m = std::fs::metadata(file).map_err(|_| Bad::Io)?;
    if !m.is_file() || m.len() > MAX_FILE {
        return Err(Bad::Invalid);
    }
    let bytes = std::fs::read(file).map_err(|_| Bad::Io)?;
    let theme = read(Cursor::new(&bytes))?;
    if OFFICIAL.contains(&theme.id.as_str()) {
        return Err(Bad::Official);
    }
    write(dir, &format!("{}.{EXT}", theme.id), &bytes)?;
    Ok(theme)
}

/// The theme that the apps share, when they share one.
fn active(dir: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(dir.join("active.json")).ok()?.take(4096).read_to_string(&mut text).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    v["id"].as_str().filter(|id| valid_id(id)).map(String::from)
}

fn share(dir: &Path, id: Option<&str>) -> Result<(), Bad> {
    match id {
        Some(id) if valid_id(id) => write(dir, "active.json", serde_json::json!({ "format": FORMAT, "id": id }).to_string().as_bytes()),
        Some(_) => Err(Bad::Invalid),
        None => match std::fs::remove_file(dir.join("active.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Bad::Io),
            _ => Ok(()),
        },
    }
}

#[derive(Serialize)]
pub struct Themes {
    installed: Vec<Theme>,
    active: Option<String>,
}

type Res<T> = Result<T, String>;
fn dir() -> Res<PathBuf> {
    folder().ok_or_else(|| Bad::Io.to_string())
}

#[tauri::command(async)]
pub fn themes() -> Res<Themes> {
    let d = dir()?;
    Ok(Themes { installed: installed(&d), active: active(&d) })
}

#[tauri::command(async)]
pub fn install_theme(path: PathBuf) -> Res<Theme> {
    install(&dir()?, &path).map_err(|e| e.to_string())
}

/// Sets the theme of the three apps, or stops sharing it when there is none.
#[tauri::command(async)]
pub fn share_theme(id: Option<String>) -> Res<()> {
    share(&dir()?, id.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn open_themes() -> Res<()> {
    let d = dir()?;
    std::fs::create_dir_all(&d).and_then(|_| crate::open::folder(&d)).map_err(|e| e.to_string())
}

/// Tells the window when something changes in the shared folder, from any of the apps.
pub fn watch(app: AppHandle) {
    let Some(d) = folder() else { return };
    let state = move || -> Vec<_> {
        files(&d).into_iter().chain([d.join("active.json")]).filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            Some((p, m.modified().ok()?, m.len()))
        }).collect()
    };
    std::thread::spawn(move || {
        let mut last = state();
        loop {
            std::thread::sleep(Duration::from_millis(1500));
            let now = state();
            if now != last {
                last = now;
                let _ = app.emit("themes", ());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const GOOD: &str = r##"{"format":1,"id":"luna","name":{"en":"Moon"},"scheme":"dark","colors":{"background":"#101113","surface":"#191b1e","raised":"#1b1d20","hover":"#282b2f","text":"#F4F5F5","muted":"#9a9fa5","line":"#2b2e3280","accent":"#f4f5f5","onAccent":"#101113"}}"##;

    fn pack(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, b) in entries {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    fn json(text: &str) -> Result<Theme, Bad> {
        read(Cursor::new(pack(&[("theme.json", text.as_bytes())])))
    }
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("openrack-themes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_a_theme() {
        let t = json(GOOD).unwrap();
        assert_eq!((t.id.as_str(), t.colors.text.0.as_str(), t.colors.line.0.as_str()), ("luna", "#f4f5f5", "#2b2e3280"));
        // What a later version adds is ignored.
        assert!(json(&GOOD.replace("\"scheme\"", "\"images\":{\"background\":\"images/a.png\"},\"scheme\"")).is_ok());
        assert!(json(&format!("\u{feff}{GOOD}")).is_ok());
        assert!(read(Cursor::new(pack(&[("theme.json", GOOD.as_bytes()), ("images/fondo_1.webp", b"x")]))).is_ok());
    }

    #[test]
    fn refuses_what_breaks_the_rules() {
        for (a, b) in [
            ("#101113", "red"), ("#101113", "#1011"), ("#101113", "#10111g"), ("#101113", "#101113;}"), ("#101113", "#ñ0111"),
            ("\"luna\"", "\"../luna\""), ("\"luna\"", "\"Luna\""), ("\"luna\"", "\"con\""), ("\"luna\"", "\"\""), ("\"luna\"", "7"),
            ("\"dark\"", "\"blue\""), ("\"format\":1", "\"format\":0"), ("\"format\":1,", ""), ("{\"en\":\"Moon\"}", "{\"es\":\"Luna\"}"),
            ("Moon", "Mo\\non"), ("\"hover\"", "\"hoover\""),
            ("\"scheme\"", "\"apps\":{\"openrack\":{\"top\":\"url(x)\"}},\"scheme\""),
            ("\"scheme\"", "\"apps\":{\"openrack\":{\"caseRadius\":900}},\"scheme\""),
            ("\"scheme\"", "\"apps\":{\"openrack\":{\"coverFilter\":{\"brightness\":99}}},\"scheme\""),
        ] {
            assert!(GOOD.contains(a), "{a}");
            assert_eq!(json(&GOOD.replacen(a, b, 1)).err(), Some(Bad::Invalid), "{a} -> {b}");
        }
        assert_eq!(json(&GOOD.replace("\"format\":1", "\"format\":2")).err(), Some(Bad::Newer));
        assert_eq!(json(&format!("{GOOD}{}", " ".repeat(70_000))).err(), Some(Bad::Invalid));
        assert!(read(Cursor::new(b"not a zip")).is_err());
        assert!(read(Cursor::new(pack(&[("other.json", GOOD.as_bytes())]))).is_err());
        let whole = pack(&[("theme.json", GOOD.as_bytes())]);
        assert!(read(Cursor::new(&whole[..whole.len() / 2])).is_err());
    }

    #[test]
    fn refuses_strange_names_inside() {
        for n in ["../evil.png", "images/../evil.png", "images/a/b.png", "/theme.png", "images\\a.png", "C:/a.png", "images/a.exe", "images/a.svg", "style.css", "images/.png", "images/A.png"] {
            assert_eq!(read(Cursor::new(pack(&[("theme.json", GOOD.as_bytes()), (n, b"x")]))).err(), Some(Bad::Invalid), "{n}");
        }
        let many: Vec<String> = (0..40).map(|i| format!("images/{i}.png")).collect();
        let mut e: Vec<(&str, &[u8])> = many.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        e.push(("theme.json", GOOD.as_bytes()));
        assert!(read(Cursor::new(pack(&e))).is_err());
        let big = vec![0u8; MAX_IMAGE as usize + 1];
        assert!(read(Cursor::new(pack(&[("theme.json", GOOD.as_bytes()), ("images/a.png", &big)]))).is_err());
    }

    #[test]
    fn installs_and_shares() {
        let (from, to) = (temp("from"), temp("to").join("new"));
        assert!(installed(&to).is_empty() && active(&to).is_none());
        let f = from.join("whatever name.zip");
        std::fs::write(&f, pack(&[("theme.json", GOOD.as_bytes())])).unwrap();
        install(&to, &f).unwrap();
        // Broken, misnamed or official files are skipped, and the good one stays.
        std::fs::write(to.join("rota.opentheme"), b"x").unwrap();
        std::fs::copy(&f, to.join("otra.opentheme")).unwrap();
        let fake = pack(&[("theme.json", GOOD.replace("luna", "nogal").as_bytes())]);
        std::fs::write(to.join("nogal.opentheme"), &fake).unwrap();
        assert_eq!(installed(&to).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["luna"]);
        std::fs::write(&f, &fake).unwrap();
        assert_eq!(install(&to, &f).err(), Some(Bad::Official));

        share(&to, Some("luna")).unwrap();
        assert_eq!(active(&to).as_deref(), Some("luna"));
        assert_eq!(share(&to, Some("../x")), Err(Bad::Invalid));
        for t in ["", "{", "[]", r#"{"id":"../x"}"#, r#"{"id":5}"#] {
            std::fs::write(to.join("active.json"), t).unwrap();
            assert_eq!(active(&to), None, "{t}");
        }
        share(&to, None).unwrap();
        share(&to, None).unwrap();
        assert!(!to.join("active.json").exists());
        assert!(!std::fs::read_dir(&to).unwrap().any(|e| e.unwrap().path().extension().is_some_and(|x| x == "tmp")));
        let _ = std::fs::remove_dir_all(from);
        let _ = std::fs::remove_dir_all(to.parent().unwrap());
    }

    #[test]
    fn official_themes_follow_the_format() {
        for id in OFFICIAL {
            let f = std::fs::File::open(format!("{}/../themes/{id}.{EXT}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert_eq!(read(f).unwrap().id, id);
        }
    }
}
