//! Epic Games: the list of the 2026 launcher, the manifests of the previous one and, as a fallback,
//! the Windows uninstall entries, which Epic removes and writes again on its own.

use crate::{list, read, Game, Launch};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn game(ns: &str, item: &str, app: &str, name: &str, dir: &str) -> Game {
    let uri = format!("com.epicgames.launcher://apps/{ns}%3A{item}%3A{app}?action=launch&silent=true");
    let mut g = Game::new("epic", app, name, Launch::Uri(uri));
    g.dir = Some(PathBuf::from(dir));
    g.lookup = Some(("epic".into(), app.into()));
    g
}

/// The launcher rewritten in 2026 keeps a log, one JSON per line, where the last line of each installation counts.
pub fn installations(folder: &Path) -> Vec<Game> {
    let names = read(&folder.join("cache/prod/catalog-cache.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    read(&folder.join("installations.jsonl")).map(|t| installation_log(&t, &names)).unwrap_or_default()
}

fn installation_log(text: &str, catalog: &Value) -> Vec<Game> {
    let mut last: Vec<(String, Value)> = Vec::new();
    for v in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let Some(id) = v["installationId"].as_str().map(String::from) else { continue };
        last.retain(|(i, _)| *i != id);
        last.push((id, v));
    }
    last.iter()
        .filter_map(|(_, v)| {
            let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty());
            // While it updates it is not complete, but it still has the version that was installed.
            if v["deleted"] == true || !(v["complete"] == true || s("version").is_some()) {
                return None;
            }
            let (item, dir) = (s("itemId")?, s("dir")?);
            let folder = dir.rsplit(['\\', '/']).next().unwrap_or(dir);
            let name = catalog["items"][item]["item"]["title"].as_str().unwrap_or(folder);
            Some(game(s("namespace")?, item, s("artifactId")?, name, dir))
        })
        .collect()
}

pub fn manifests(folder: &Path) -> Vec<Game> {
    list(folder)
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "item"))
        .filter_map(|p| manifest(&read(p)?))
        .collect()
}

pub fn manifest(text: &str) -> Option<Game> {
    let v: Value = serde_json::from_str(text).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    let has = |c: &str| v["AppCategories"].as_array().is_some_and(|a| a.iter().any(|x| x == c));
    // DLC points to a different main game; engines and plugins are not games.
    let dlc = !s("MainGameAppName").is_empty() && s("MainGameAppName") != s("AppName");
    if s("AppName").is_empty() || dlc || v["bIsIncompleteInstall"] == true || (v["AppCategories"].is_array() && !has("games")) {
        return None;
    }
    let mut g = game(s("CatalogNamespace"), s("CatalogItemId"), s("AppName"), s("DisplayName"), s("InstallLocation"));
    g.size = v["InstallSize"].as_u64().filter(|n| *n > 0);
    Some(g)
}

/// `"...EpicGamesLauncher.exe" "com.epicgames.launcher://apps/ns:item:app?action=uninstall"`
pub fn from_uninstall(command: &str, name: &str, dir: &str) -> Option<Game> {
    let rest = command.split("com.epicgames.launcher://apps/").nth(1)?;
    let ids = rest.split(['?', '"']).next()?.replace("%3A", ":");
    let mut it = ids.split(':');
    let (ns, item, app) = (it.next()?, it.next()?, it.next()?);
    Some(game(ns, item, app, name, dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_entry() {
        let g = from_uninstall("\"C:\\E.exe\" \"com.epicgames.launcher://apps/aa:bb:Sugar?action=uninstall\"", "Rocket League®", "D:\\rl").unwrap();
        assert_eq!(g.id, "epic:Sugar");
        assert_eq!(g.launch, Launch::Uri("com.epicgames.launcher://apps/aa%3Abb%3ASugar?action=launch&silent=true".into()));
    }

    #[test]
    fn installation_log_keeps_the_last_state() {
        let line = |id: &str, extra: &str| format!(r#"{{"installationId":"{id}","namespace":"n","itemId":"i{id}","artifactId":"A{id}","dir":"D:\\Epic\\game{id}",{extra}}}"#);
        let log = [
            r#"{"version":1,"entries":4}"#.to_string(),
            line("1", r#""complete":true,"version":"1""#),
            line("1", r#""complete":false,"version":"1","pendingVersion":"2""#),
            line("2", r#""complete":true,"version":"1""#),
            r#"{"installationId":"2","deleted":true}"#.to_string(),
            line("3", r#""complete":false"#),
            line("4", r#""complete":true,"version":"9""#),
            "half a li".to_string(),
        ];
        let catalog = serde_json::json!({ "items": { "i1": { "item": { "title": "Rocket League®" } } } });
        let g = installation_log(&log.join("\n"), &catalog);
        assert_eq!(g.iter().map(|g| (g.id.as_str(), g.name.as_str())).collect::<Vec<_>>(), [("epic:A1", "Rocket League"), ("epic:A4", "game4")]);
    }

    #[test]
    fn manifest_rules() {
        let m = |main: &str, cat: &str| {
            format!(r#"{{"AppName":"Fortnite","DisplayName":"Fortnite","CatalogNamespace":"fn","CatalogItemId":"i","InstallLocation":"D:\\F","MainGameAppName":"{main}","AppCategories":["{cat}"],"InstallSize":5}}"#)
        };
        assert_eq!(manifest(&m("Fortnite", "games")).unwrap().size, Some(5));
        assert!(manifest(&m("Other", "games")).is_none());
        assert!(manifest(&m("Fortnite", "engines")).is_none());
    }
}
