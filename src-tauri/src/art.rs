//! Covers: the user's own pictures, and the ones found in GOG's public games database.
//! Only the game's name or its launcher id is sent.

use openrack_scan::Game;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

type Error = Box<dyn std::error::Error + Send + Sync>;
const API: &str = "https://gamesdb.gog.com";
const IMAGES: &str = "https://images.gog.com/";
const RETRY: Duration = Duration::from_secs(7 * 24 * 3600);

fn key(id: &str) -> String {
    let h = id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

pub fn apply_saved(folder: &Path, g: &mut Game) {
    let saved = |kind: &str| Some(folder.join(format!("{}-{kind}.webp", key(&g.id)))).filter(|p| p.is_file());
    let (cover, hero) = (saved("cover"), saved("hero"));
    g.cover = g.cover.take().or(cover);
    g.hero = g.hero.take().or(hero);
}

/// Before 0.8.3 the pictures had a number for a name, and backgrounds had this in it.
const HERO: &str = "-hero-";

/// One change at a time: the list is read, changed and written.
static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Clone, Default, Serialize, Deserialize)]
struct Slot {
    file: Option<String>,
    /// How many pictures it has had.
    n: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Pair {
    cover: Slot,
    hero: Slot,
}

impl Pair {
    fn slot(&mut self, hero: bool) -> &mut Slot {
        if hero { &mut self.hero } else { &mut self.cover }
    }
}

/// The pictures that the person chose. They have the name of their game, and a list says whose they are.
pub struct Images {
    folder: PathBuf,
    of: BTreeMap<String, Pair>,
    /// Still with the names from before.
    old: Vec<PathBuf>,
}

impl Images {
    pub fn load(folder: &Path) -> Self {
        let of = std::fs::read(list_file(folder)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let old = |p: &PathBuf| p.file_stem().is_some_and(|s| s.to_string_lossy().split_once('-').is_some_and(|(k, _)| k.len() == 16 && k.bytes().all(|b| b.is_ascii_hexdigit())));
        let old = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(old).collect();
        Images { folder: folder.into(), of, old }
    }

    /// The background or the cover of a game.
    pub fn get(&self, id: &str, hero: bool) -> Option<PathBuf> {
        let named = self.of.get(id).and_then(|p| if hero { &p.hero } else { &p.cover }.file.as_ref());
        // Only a name: the list cannot point anywhere else.
        named.and_then(|f| Path::new(f).file_name()).map(|f| self.folder.join(f)).filter(|p| p.is_file()).or_else(|| self.before(id, hero))
    }

    fn before(&self, id: &str, hero: bool) -> Option<PathBuf> {
        let k = key(id);
        self.old.iter().find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().strip_prefix(&k).is_some_and(|rest| rest.starts_with(HERO) == hero))).cloned()
    }

    /// Keeps a copy with the name of the game. Until the list is saved, the one from before stays.
    fn put(&mut self, id: &str, hero: bool, from: &Path, name: &str, label: &str, ext: &str) -> Result<(), Error> {
        let slot = self.of.entry(id.into()).or_default().slot(hero);
        let name = format!("{} - {}", plain_name(name), plain_name(label));
        // A new name every time, so the window does not show the previous one from its cache.
        let to = loop {
            slot.n += 1;
            let p = self.folder.join(if slot.n == 1 { format!("{name}.{ext}") } else { format!("{name} {}.{ext}", slot.n) });
            if !p.exists() {
                break p;
            }
        };
        slot.file = to.file_name().map(|f| f.to_string_lossy().into());
        std::fs::copy(from, to)?;
        self.save()
    }

    fn save(&self) -> Result<(), Error> {
        let (to, tmp) = (list_file(&self.folder), self.folder.with_file_name("images.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.of)?)?;
        Ok(std::fs::rename(tmp, to)?)
    }
}

/// Beside the folder, so that only pictures are inside.
fn list_file(folder: &Path) -> PathBuf {
    folder.with_file_name("images.json")
}

/// A name that any system takes for a file.
fn plain_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    s.trim_matches([' ', '.']).into()
}

/// Uses a picture as the cover or the background of a game, or goes back to the original when there is none.
pub fn set_custom(folder: &Path, id: &str, hero: bool, path: Option<&Path>, name: &str, label: &str) -> Result<(), Error> {
    let _one = CHANGING.lock();
    let mut images = Images::load(folder);
    let old = images.get(id, hero);
    if let Some(p) = path {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        if !["png", "jpg", "jpeg", "webp", "gif", "avif"].contains(&ext.as_str()) {
            return Err("not a picture".into());
        }
        if std::fs::metadata(p)?.len() > 64 << 20 {
            return Err("too large".into());
        }
        std::fs::create_dir_all(folder)?;
        images.put(id, hero, p, name, label, &ext)?;
    } else if let Some(pair) = images.of.get_mut(id) {
        pair.slot(hero).file = None;
        images.save()?;
    }
    if let Some(o) = old {
        std::fs::remove_file(o)?;
    }
    Ok(())
}

/// Gives the pictures from earlier versions the name of their game.
pub fn rename_old(folder: &Path, games: &[Game], labels: &[String; 2]) {
    let _one = CHANGING.lock();
    let mut images = Images::load(folder);
    if images.old.is_empty() {
        return;
    }
    for g in games {
        for (hero, label) in [false, true].into_iter().zip(labels) {
            let Some(old) = images.before(&g.id, hero) else { continue };
            let ext = old.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
            if images.put(&g.id, hero, &old, &g.name, label, &ext).is_ok() {
                let _ = std::fs::remove_file(old);
            }
        }
    }
}

/// Downloads what is missing. A game that was not found is not asked for again for a week.
pub fn download(folder: &Path, g: &Game) -> Result<(), Error> {
    let none = folder.join(format!("{}.none", key(&g.id)));
    if none.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < RETRY) {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
    let mut found = false;
    if let Some(info) = lookup(&agent, g)? {
        for (kind, field, format) in [("cover", "vertical_cover", "_glx_vertical_cover"), ("hero", "background", "")] {
            let has = if kind == "cover" { g.cover.is_some() } else { g.hero.is_some() };
            let Some(url) = info[field]["url_format"].as_str().filter(|u| !has && u.starts_with(IMAGES)) else { continue };
            let url = url.replace("{formatter}", format).replace("{ext}", "webp");
            let bytes = agent.get(&url).call()?.body_mut().with_config().limit(15 << 20).read_to_vec()?;
            if bytes.starts_with(b"RIFF") {
                let p = folder.join(format!("{}-{kind}.webp", key(&g.id)));
                std::fs::write(p.with_extension("tmp"), bytes)?;
                std::fs::rename(p.with_extension("tmp"), p)?;
                found = true;
            }
        }
    }
    if !found {
        std::fs::write(none, "")?;
    }
    Ok(())
}

fn get(agent: &ureq::Agent, url: &str, query: Option<&str>) -> Result<Option<Value>, Error> {
    let mut r = agent.get(url);
    if let Some(q) = query {
        r = r.query("title", q);
    }
    match r.call() {
        Ok(mut r) => Ok(Some(serde_json::from_slice(&r.body_mut().with_config().limit(5 << 20).read_to_vec()?)?)),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn lookup(agent: &ureq::Agent, g: &Game) -> Result<Option<Value>, Error> {
    let safe = |id: &str| id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if let Some((platform, id)) = g.lookup.as_ref().filter(|(_, id)| safe(id)) {
        if let Some(v) = get(agent, &format!("{API}/platforms/{platform}/external_releases/{id}"), None)? {
            if v["game"]["vertical_cover"].is_object() {
                return Ok(Some(v["game"].clone()));
            }
        }
    }
    let found = get(agent, &format!("{API}/games"), Some(&g.name))?.unwrap_or_default();
    // Only the same name: a wrong cover is worse than none.
    Ok(found["items"].as_array().into_iter().flatten().find(|i| i["title"]["*"].as_str().is_some_and(|t| plain(t) == plain(&g.name)) && i["vertical_cover"].is_object()).cloned())
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("openrack-art-{tag}-{}", std::process::id())).join("covers");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    }

    #[test]
    fn cover_and_background_are_apart() {
        let d = folder("set");
        let read = |id: &str, hero| Images::load(&d).get(id, hero).map(|p| std::fs::read_to_string(p).unwrap());
        let picture = |text: &str| {
            let p = d.with_file_name("mine.PNG");
            std::fs::write(&p, text).unwrap();
            p
        };
        let set = |id: &str, hero: bool, p: Option<&Path>| set_custom(&d, id, hero, p, "Halo: Reach?", if hero { "fondo" } else { "portada" });
        set("a", false, Some(&picture("cover"))).unwrap();
        assert_eq!((read("a", false).as_deref(), read("a", true)), (Some("cover"), None));
        set("a", true, Some(&picture("wide"))).unwrap();
        assert_eq!(names(&d), ["Halo Reach - fondo.png", "Halo Reach - portada.png"]);
        // A new picture has a new name, also after going back to the original.
        set("a", true, Some(&picture("other"))).unwrap();
        assert_eq!((read("a", false).as_deref(), read("a", true).as_deref()), (Some("cover"), Some("other")));
        set("a", false, None).unwrap();
        assert_eq!((read("a", false), names(&d)), (None, vec!["Halo Reach - fondo 2.png".to_string()]));
        set("a", false, Some(&picture("again"))).unwrap();
        assert!(names(&d).contains(&"Halo Reach - portada 2.png".into()));
        // Another game with the same name.
        set("b", true, Some(&picture("b"))).unwrap();
        assert_eq!((read("a", true).as_deref(), read("b", true).as_deref()), (Some("other"), Some("b")));
        assert!(set("a", true, Some(Path::new("x.exe"))).is_err() && read("a", true).is_some());
        // A list that points somewhere else.
        std::fs::write(list_file(&d), r#"{"a":{"cover":{"file":"../mine.PNG","n":1},"hero":{"file":null,"n":0}}}"#).unwrap();
        assert_eq!(read("a", false), None);
        std::fs::write(list_file(&d), "{broken").unwrap();
        assert_eq!(read("a", false), None);
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }

    #[test]
    fn pictures_from_before_get_a_name() {
        let d = folder("old");
        let game = |id: &str, name: &str| {
            let mut g = Game::new("other", id, name, openrack_scan::Launch::Uri(String::new()));
            g.id = id.into();
            g
        };
        for (id, kind) in [("a", "-1"), ("a", "-hero-2"), ("gone", "-3")] {
            std::fs::write(d.join(format!("{}{kind}.jpg", key(id))), kind).unwrap();
        }
        let read = |id: &str, hero| Images::load(&d).get(id, hero).map(|p| std::fs::read_to_string(p).unwrap());
        // They work before having a name.
        assert_eq!((read("a", false).as_deref(), read("a", true).as_deref()), (Some("-1"), Some("-hero-2")));
        for _ in 0..2 {
            rename_old(&d, &[game("a", "OpenCapture Beta"), game("b", "Other")], &["portada".into(), "fondo".into()]);
            assert_eq!((read("a", false).as_deref(), read("a", true).as_deref()), (Some("-1"), Some("-hero-2")));
            // The game that is not installed now keeps its picture for when it comes back.
            assert_eq!(names(&d), [format!("{}-3.jpg", key("gone")), "OpenCapture Beta - fondo.jpg".into(), "OpenCapture Beta - portada.jpg".into()]);
        }
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
}
