//! Covers: the user's own pictures, and the ones found in GOG's public games database.
//! Only the game's name or its launcher id is sent.

use openrack_scan::Game;
use serde_json::Value;
use std::path::{Path, PathBuf};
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

pub fn custom(folder: &Path, id: &str) -> Option<PathBuf> {
    let k = key(id);
    std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with(&k)))
}

pub fn set_custom(folder: &Path, id: &str, path: Option<&Path>) -> Result<(), Error> {
    let old = custom(folder, id);
    if let Some(p) = path {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        if !["png", "jpg", "jpeg", "webp", "gif", "avif"].contains(&ext.as_str()) {
            return Err("not a picture".into());
        }
        std::fs::create_dir_all(folder)?;
        // A new name every time, so the window does not show the previous one from its cache.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
        std::fs::copy(p, folder.join(format!("{}-{now}.{ext}", key(id))))?;
    }
    if let Some(o) = old {
        std::fs::remove_file(o)?;
    }
    Ok(())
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
