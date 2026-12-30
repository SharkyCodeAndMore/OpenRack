//! OpenRack's folders are called OpenRack, and not like the long identifier that the installer uses.

/// The name that the folders get, from the identifier. Another build, such as a test, has its own.
fn name(identifier: &str) -> Option<String> {
    let (_, build) = identifier.rsplit_once("openrack")?;
    Some(format!("OpenRack{}", build.replace('.', "-")))
}

/// The identifier to run with, which names the folders. The first time, it moves what an earlier version
/// left in the old ones. If that is not possible, everything goes on in the old ones until next time.
pub fn identifier(old: &str) -> String {
    let Some(new) = name(old) else { return old.into() };
    #[cfg(windows)]
    {
        let folder = |v: &str| std::env::var_os(v).map(std::path::PathBuf::from);
        if let (Some(data), Some(cache)) = (folder("APPDATA"), folder("LOCALAPPDATA")) {
            if !settle(&data, &cache, old, &new, alone) {
                return old.into();
            }
        }
    }
    new
}

/// Whether no other copy of this program is running, which could be using the old folders.
#[cfg(windows)]
fn alone() -> bool {
    let me = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()));
    me.is_some_and(|me| crate::direct::win::processes().iter().filter(|p| p.name == me).count() == 1)
}

#[cfg(windows)]
fn settle(data: &std::path::Path, cache: &std::path::Path, old: &str, new: &str, alone: impl Fn() -> bool) -> bool {
    use std::fs;
    let (from, to) = (data.join(old), data.join(new));
    // One rename: either everything moves or nothing does.
    if from.is_dir() && !to.exists() && !(alone() && fs::rename(&from, &to).is_ok()) {
        return false;
    }
    let (from, to) = (cache.join(old), cache.join(new));
    if from.is_dir() && alone() && fs::create_dir_all(&to).is_ok() {
        for kept in ["art", "icons"] {
            if !to.join(kept).exists() {
                let _ = fs::rename(from.join(kept), to.join(kept));
            }
        }
        // The rest is what the window makes again by itself.
        let _ = fs::remove_dir_all(from);
    }
    true
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    const OLD: &str = "io.github.sharkycodeandmore.openrack";

    #[test]
    fn names() {
        assert_eq!(name(OLD).as_deref(), Some("OpenRack"));
        assert_eq!(name(&format!("{OLD}.prueba")).as_deref(), Some("OpenRack-prueba"));
        assert_eq!(name("something.else"), None);
    }

    #[test]
    fn moves_everything_once() {
        let d = std::env::temp_dir().join(format!("openrack-home-{}", std::process::id()));
        let (data, cache) = (d.join("Roaming"), d.join("Local"));
        let put = |p: std::path::PathBuf, t: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        let read = |p: &str| fs::read_to_string(d.join(p)).ok();
        put(data.join(OLD).join("config.json"), "mine");
        put(data.join(OLD).join("covers/a.jpg"), "cover");
        put(cache.join(OLD).join("art/a.webp"), "art");
        put(cache.join(OLD).join("EBWebView/x"), "x");
        // The program itself is installed here.
        put(cache.join("OpenRack/openrack.exe"), "exe");
        // Another copy is open: nothing moves.
        assert!(!settle(&data, &cache, OLD, "OpenRack", || false));
        assert!(data.join(OLD).join("config.json").is_file() && !data.join("OpenRack").exists());
        assert!(settle(&data, &cache, OLD, "OpenRack", || true));
        assert_eq!((read("Roaming/OpenRack/config.json").as_deref(), read("Roaming/OpenRack/covers/a.jpg").as_deref()), (Some("mine"), Some("cover")));
        assert_eq!((read("Local/OpenRack/art/a.webp").as_deref(), read("Local/OpenRack/openrack.exe").as_deref()), (Some("art"), Some("exe")));
        assert!(!data.join(OLD).exists() && !cache.join(OLD).exists());
        // What an old version leaves later does not replace anything.
        put(data.join(OLD).join("config.json"), "older");
        assert!(settle(&data, &cache, OLD, "OpenRack", || true));
        assert_eq!(read("Roaming/OpenRack/config.json").as_deref(), Some("mine"));
        // Someone new.
        assert!(settle(&d.join("a"), &d.join("b"), OLD, "OpenRack", || true) && !d.join("a").exists());
        fs::remove_dir_all(d).unwrap();
    }
}
