//! Themes shared by OpenRack, OpenCapture and OpenClips. The format is in docs/themes.md.
//!
//! A theme is only data. Everything here is checked before it is used, and a file that does not
//! follow the rules is skipped.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::ipc::{InvokeBody, Request, Response};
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
/// Pixels per side, for the pictures of a theme and for one that is about to be made smaller.
const MAX_SIDE: usize = 4096;
const MAX_PICKED: usize = 16384;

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

/// Pictures of a theme, or the ones that the person puts over any theme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Images {
    #[serde(skip_serializing_if = "Option::is_none")]
    background: Option<Background>,
    #[serde(skip_serializing_if = "Option::is_none")]
    character: Option<Character>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<Notice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Background {
    file: String,
    #[serde(default = "dim")]
    dim: f32,
    #[serde(default)]
    blur: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Character {
    file: String,
    #[serde(default)]
    side: Side,
    #[serde(default = "size")]
    size: f32,
    #[serde(default = "one")]
    opacity: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Notice {
    file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Side {
    Left,
    #[default]
    Right,
}

fn dim() -> f32 {
    0.6
}
fn size() -> f32 {
    0.8
}
fn one() -> f32 {
    1.
}

impl Images {
    fn file(&self, slot: &str) -> Option<&str> {
        match slot {
            "background" => self.background.as_ref().map(|b| b.file.as_str()),
            "character" => self.character.as_ref().map(|c| c.file.as_str()),
            "notice" => self.notice.as_ref().map(|n| n.file.as_str()),
            _ => None,
        }
    }
    fn files(&self) -> impl Iterator<Item = &str> {
        ["background", "character", "notice"].into_iter().filter_map(|s| self.file(s))
    }
    fn check(&self, folder: &str) -> bool {
        self.files().all(|f| valid_picture(f, folder))
            && self.background.as_ref().is_none_or(|b| within(b.dim, 0., 1.) && within(b.blur, 0., 40.))
            && self.character.as_ref().is_none_or(|c| within(c.size, 0.3, 1.) && within(c.opacity, 0.1, 1.))
    }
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
    images: Images,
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
    matches!(name, "theme.json" | "images/") || valid_picture(name, "images/")
}

fn within(v: f32, min: f32, max: f32) -> bool {
    v >= min && v <= max
}

fn valid_picture(name: &str, folder: &str) -> bool {
    let Some((stem, ext)) = name.strip_prefix(folder).and_then(|n| n.rsplit_once('.')) else { return false };
    (1..=64).contains(&stem.len())
        && stem.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
        && matches!(ext, "png" | "jpg" | "jpeg" | "webp")
}

impl Theme {
    fn check(&self) -> bool {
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
            && self.images.check("images/")
            && shelf
    }
}

/// A picture that is really a PNG, JPEG or WebP, and not too large to draw.
fn real_picture(bytes: &[u8], side: usize) -> bool {
    use imagesize::ImageType::{Jpeg, Png, Webp};
    matches!(imagesize::image_type(bytes), Ok(Jpeg | Png | Webp))
        && imagesize::blob_size(bytes).is_ok_and(|s| (1..=side).contains(&s.width) && (1..=side).contains(&s.height))
}

fn read_limited(source: impl Read, max: u64) -> Result<Vec<u8>, Bad> {
    let mut out = Vec::new();
    // One byte over the limit is enough to know, whatever size the file says it has.
    source.take(max + 1).read_to_end(&mut out).map_err(|_| Bad::Invalid)?;
    if out.len() as u64 > max { Err(Bad::Invalid) } else { Ok(out) }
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
    let text = read_limited(zip.by_name("theme.json").map_err(bad)?, MAX_JSON)?;
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    let json: serde_json::Value = serde_json::from_slice(text).map_err(|_| Bad::Invalid)?;
    match json["format"].as_u64() {
        Some(FORMAT) => {}
        Some(n) if n > FORMAT => return Err(Bad::Newer),
        _ => return Err(Bad::Invalid),
    }
    let theme: Theme = serde_json::from_value(json).map_err(|_| Bad::Invalid)?;
    let there = theme.images.files().all(|f| zip.index_for_name(f).is_some());
    if theme.check() && there { Ok(theme) } else { Err(Bad::Invalid) }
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

/// One picture of an installed theme.
fn theme_picture(dir: &Path, id: &str, slot: &str) -> Result<Vec<u8>, Bad> {
    if !valid_id(id) {
        return Err(Bad::Invalid);
    }
    let bytes = read_limited(std::fs::File::open(dir.join(format!("{id}.{EXT}"))).map_err(|_| Bad::Io)?, MAX_FILE)?;
    let theme = read(Cursor::new(&bytes))?;
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|_| Bad::Invalid)?;
    let picture = read_limited(zip.by_name(theme.images.file(slot).ok_or(Bad::Invalid)?).map_err(|_| Bad::Invalid)?, MAX_IMAGE)?;
    if real_picture(&picture, MAX_SIDE) { Ok(picture) } else { Err(Bad::Invalid) }
}

/// The person's own pictures: mine.json, and the files in mine/. They go over any theme.
fn mine(dir: &Path) -> Images {
    let read = || -> Option<Images> {
        let text = read_limited(std::fs::File::open(dir.join("mine.json")).ok()?, MAX_JSON).ok()?;
        let v: serde_json::Value = serde_json::from_slice(text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text)).ok()?;
        serde_json::from_value(v["images"].clone()).ok()
    };
    read().filter(|i| i.check("mine/")).unwrap_or_default()
}

fn mine_picture(dir: &Path, slot: &str) -> Result<Vec<u8>, Bad> {
    let images = mine(dir);
    let file = std::fs::File::open(dir.join(images.file(slot).ok_or(Bad::Invalid)?)).map_err(|_| Bad::Io)?;
    let picture = read_limited(file, MAX_IMAGE)?;
    if real_picture(&picture, MAX_SIDE) { Ok(picture) } else { Err(Bad::Invalid) }
}

/// Saves a picture and returns its name, to be used in mine.json. A new name each time, so nobody reads half of it.
fn save(dir: &Path, slot: &str, bytes: &[u8]) -> Result<String, Bad> {
    if !matches!(slot, "background" | "character" | "notice") || bytes.len() as u64 > MAX_IMAGE || !real_picture(bytes, MAX_SIDE) {
        return Err(Bad::Invalid);
    }
    let ext = match imagesize::image_type(bytes) {
        Ok(imagesize::ImageType::Png) => "png",
        Ok(imagesize::ImageType::Jpeg) => "jpg",
        _ => "webp",
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let name = format!("{slot}-{now}.{ext}");
    write(&dir.join("mine"), &name, bytes)?;
    Ok(format!("mine/{name}"))
}

fn keep(dir: &Path, images: &Images) -> Result<(), Bad> {
    if !images.check("mine/") || !images.files().all(|f| dir.join(f).is_file()) {
        return Err(Bad::Invalid);
    }
    let old = mine(dir);
    write(dir, "mine.json", serde_json::json!({ "format": FORMAT, "images": images }).to_string().as_bytes())?;
    // The copies that were replaced or taken off. The person's original file is somewhere else.
    for f in old.files().filter(|f| !images.files().any(|n| n == *f)) {
        let _ = std::fs::remove_file(dir.join(f));
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Themes {
    installed: Vec<Theme>,
    active: Option<String>,
    mine: Images,
}

type Res<T> = Result<T, String>;
fn dir() -> Res<PathBuf> {
    folder().ok_or_else(|| Bad::Io.to_string())
}

#[tauri::command(async)]
pub fn themes() -> Res<Themes> {
    let d = dir()?;
    Ok(Themes { installed: installed(&d), active: active(&d), mine: mine(&d) })
}

/// The bytes of a picture: of a theme, or the person's own when there is no theme.
#[tauri::command(async)]
pub fn picture(theme: Option<String>, slot: String) -> Res<Response> {
    let d = dir()?;
    let p = theme.map_or_else(|| mine_picture(&d, &slot), |id| theme_picture(&d, &id, &slot));
    p.map(Response::new).map_err(|e| e.to_string())
}

/// Reads the picture that the person picked. The window makes it smaller and sends it to `save_picture`.
#[tauri::command(async)]
pub fn pick_picture(path: PathBuf) -> Res<Response> {
    let read = || -> Result<Vec<u8>, Bad> {
        let bytes = read_limited(std::fs::File::open(&path).map_err(|_| Bad::Io)?, 2 * MAX_FILE)?;
        if real_picture(&bytes, MAX_PICKED) { Ok(bytes) } else { Err(Bad::Invalid) }
    };
    read().map(Response::new).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn save_picture(request: Request<'_>) -> Res<String> {
    let slot = request.headers().get("slot").and_then(|s| s.to_str().ok()).unwrap_or_default();
    let InvokeBody::Raw(bytes) = request.body() else { return Err(Bad::Invalid.to_string()) };
    save(&dir()?, slot, bytes).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn set_mine(images: Images) -> Res<()> {
    keep(&dir()?, &images).map_err(|e| e.to_string())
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
        files(&d).into_iter().chain([d.join("active.json"), d.join("mine.json")]).filter_map(|p| {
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
        assert!(json(&GOOD.replace("\"scheme\"", "\"sounds\":{\"open\":\"a\"},\"scheme\"")).is_ok());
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
        // Windows can go on listing for a moment a file that is already gone.
        let left = || std::fs::read_dir(&to).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "tmp"));
        assert!((0..20).any(|_| !left() || { std::thread::sleep(std::time::Duration::from_millis(50)); false }));
        let _ = std::fs::remove_dir_all(from);
        let _ = std::fs::remove_dir_all(to.parent().unwrap());
    }

    /// The smallest header that says "PNG of this size".
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    #[test]
    fn pictures_of_a_theme() {
        let d = temp("pics");
        let with = |images: &str| GOOD.replace("\"scheme\"", &format!("\"images\":{images},\"scheme\""));
        let put = |images: &str, picture: &[u8]| {
            std::fs::write(d.join("luna.opentheme"), pack(&[("theme.json", with(images).as_bytes()), ("images/a.png", picture)])).unwrap();
        };
        put(r#"{"background":{"file":"images/a.png","dim":0.3},"character":{"file":"images/a.png","side":"left"}}"#, &png(800, 600));
        let t = &installed(&d)[0];
        assert_eq!((t.images.background.as_ref().unwrap().dim, &t.images.character.as_ref().unwrap().side), (0.3, &Side::Left));
        assert_eq!(theme_picture(&d, "luna", "background").unwrap(), png(800, 600));
        assert!(theme_picture(&d, "luna", "notice").is_err() && theme_picture(&d, "../luna", "background").is_err());
        for picture in [&b"MZ not a picture"[..], b"<svg xmlns='http://www.w3.org/2000/svg'/>", b"GIF89a\x01\0\x01\0", &png(30_000, 30_000), &png(0, 5)] {
            put(r#"{"background":{"file":"images/a.png"}}"#, picture);
            assert_eq!(theme_picture(&d, "luna", "background"), Err(Bad::Invalid));
        }
        for bad in [r#"{"background":{"file":"images/no.png"}}"#, r#"{"background":{"file":"../a.png"}}"#, r#"{"background":{"file":"theme.json"}}"#, r#"{"background":{"file":"images/a.png","dim":7}}"#, r#"{"character":{"file":"images/a.png","size":9}}"#, r#"{"character":{"file":"images/a.png","side":"up"}}"#] {
            put(bad, &png(8, 8));
            assert!(installed(&d).is_empty(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pictures_of_the_person() {
        let d = temp("mine");
        assert_eq!(mine(&d), Images::default());
        let of = |file: &str| Images { background: Some(Background { file: file.into(), dim: 0.5, blur: 0. }), ..Default::default() };
        let one = save(&d, "background", &png(100, 50)).unwrap();
        keep(&d, &of(&one)).unwrap();
        assert_eq!(mine(&d), of(&one));
        assert_eq!(mine_picture(&d, "background").unwrap(), png(100, 50));
        std::thread::sleep(Duration::from_millis(5));
        let two = save(&d, "background", &png(200, 50)).unwrap();
        keep(&d, &of(&two)).unwrap();
        assert!(!d.join(&one).exists() && d.join(&two).exists());
        assert_eq!(keep(&d, &of("mine/../../x.png")), Err(Bad::Invalid));
        assert_eq!(keep(&d, &of("mine/gone.png")), Err(Bad::Invalid));
        assert!(save(&d, "../x", &png(5, 5)).is_err() && save(&d, "background", b"text").is_err());
        std::fs::write(d.join("mine.json"), r#"{"format":1,"images":{"background":{"file":"C:/x.png"}}}"#).unwrap();
        assert_eq!(mine(&d), Images::default());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn official_themes_follow_the_format() {
        for id in OFFICIAL {
            let f = std::fs::File::open(format!("{}/../themes/{id}.{EXT}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert_eq!(read(f).unwrap().id, id);
        }
    }
}
