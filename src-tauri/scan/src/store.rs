//! Apps installed from the Microsoft Store that belong on the shelf. They are not in the list of
//! programs to uninstall, but Windows keeps the installed packages in the registry.

use crate::{dir_key, icon, Game, Launch};
use std::path::{Path, PathBuf};
use winreg::{enums::*, RegKey};

pub struct App {
    pub name: &'static str,
    /// The package's name and publisher. Unlike its folder, it is the same in every version.
    pub family: &'static str,
    /// The `Id` of the application in `AppxManifest.xml`.
    pub id: &'static str,
    /// Inside the package's folder.
    pub program: &'static str,
    pub icon: &'static str,
}

/// To add another app, add it here.
const KNOWN: &[App] = &[App {
    name: "OpenCapture",
    family: "SharkyCodeAndMore.OpenCapture_msa7f41nc4wfy",
    id: "OpenCapture",
    program: r"app\OpenCapture.exe",
    icon: r"assets\Square44x44Logo.targetsize-256_altform-unplated.png",
}];

const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

pub fn scan(icons: &Path) -> Vec<Game> {
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(PACKAGES) else { return vec![] };
    let names: Vec<String> = k.enum_keys().flatten().collect();
    // An old entry can stay behind without its folder.
    let folder = |full: &str| k.open_subkey(full).ok()?.get_value::<String, _>("PackageRootFolder").ok().map(PathBuf::from).filter(|d| d.is_dir());
    KNOWN.iter().filter_map(|a| Some(a.game(newest(a, &names, folder)?, icons))).collect()
}

/// The folder of the newest version that is really there.
fn newest(a: &App, names: &[String], folder: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let mut found: Vec<_> = names.iter().filter_map(|n| package(n).filter(|(f, _)| f.eq_ignore_ascii_case(a.family)).map(|(_, v)| (v, n))).collect();
    found.sort();
    found.into_iter().rev().find_map(|(_, n)| folder(n))
}

/// The family and the version, from `Name_1.2.3.0_x64__publisher`. Packages with only languages or
/// pictures have something between the last two.
fn package(full: &str) -> Option<(String, Vec<u32>)> {
    let p: Vec<&str> = full.split('_').collect();
    let [name, version, _, "", publisher] = p[..] else { return None };
    Some((format!("{name}_{publisher}"), version.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?))
}

impl App {
    fn game(&self, dir: PathBuf, icons: &Path) -> Game {
        let mut g = Game::new("other", self.family, self.name, Launch::Uri(format!("shell:AppsFolder\\{}!{}", self.family, self.id)));
        // A copy, because the folder goes away with each update.
        g.icon = icon::copied(&dir.join(self.icon), icons).or_else(|| icon::cached(&dir.join(self.program), icons));
        g.dir = Some(dir);
        g
    }

    /// Whether a running program is this app, in any of its versions.
    pub fn runs(&self, program: &Path) -> bool {
        let p = dir_key(program);
        p.ends_with(&format!("/{}", dir_key(Path::new(self.program)))) && p.split('/').any(|d| package(d).is_some_and(|(f, _)| f.eq_ignore_ascii_case(self.family)))
    }
}

/// The app that this is, if it came from here.
pub fn app(g: &Game) -> Option<&'static App> {
    let family = g.id.strip_prefix("other:")?;
    KNOWN.iter().find(|a| a.family == family)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "SharkyCodeAndMore.OpenCapture_1.1.0.0_x64__msa7f41nc4wfy";

    #[test]
    fn package_names() {
        assert_eq!(package(FULL), Some((KNOWN[0].family.into(), vec![1, 1, 0, 0])));
        for no in ["SharkyCodeAndMore.OpenCapture_1.1.0.0_neutral_split.language-es_msa7f41nc4wfy", "OpenCapture", "a_x_x64__b", ""] {
            assert_eq!(package(no), None, "{no}");
        }
    }

    #[test]
    fn newest_version_with_a_folder() {
        let names: Vec<String> = ["1.9.0.0", "1.10.0.0", "1.11.0.0"].iter().map(|v| FULL.replace("1.1.0.0", v)).chain(["Other.OpenCapture_9.0.0.0_x64__msa7f41nc4wfy".into()]).collect();
        // 1.11 was left behind without its folder.
        let folder = |n: &str| (!n.contains("1.11")).then(|| PathBuf::from(n));
        assert_eq!(newest(&KNOWN[0], &names, folder), Some(names[1].clone().into()));
        assert_eq!(newest(&KNOWN[0], &names, |_| None), None);
        assert_eq!(newest(&KNOWN[0], &[], folder), None);
    }

    #[test]
    fn same_app_after_an_update() {
        let a = &KNOWN[0];
        let g = |v: &str| a.game(PathBuf::from(r"C:\nowhere").join(FULL.replace("1.1.0.0", v)), Path::new(r"C:\nowhere"));
        assert_eq!(g("1.1.0.0").id, "other:SharkyCodeAndMore.OpenCapture_msa7f41nc4wfy");
        assert_eq!((g("1.1.0.0").id, g("1.1.0.0").launch), (g("2.0.0.0").id, g("2.0.0.0").launch));
        assert_eq!(app(&g("2.0.0.0")).map(|a| a.name), Some("OpenCapture"));
        assert!(app(&Game::new("other", "e6609369", "OpenCapture Beta", Launch::Uri(String::new()))).is_none());
        assert!(a.runs(Path::new(&format!(r"C:\Program Files\WindowsApps\{}\app\OpenCapture.exe", FULL.replace("1.1.0.0", "2.0.0.0")))));
        assert!(!a.runs(Path::new(r"C:\Users\x\AppData\Local\Programs\opencapture\OpenCapture.exe")));
    }
}
