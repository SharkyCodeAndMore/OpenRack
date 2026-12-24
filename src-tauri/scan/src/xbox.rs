//! Xbox app / Game Pass for PC: every game has a `MicrosoftGame.config` in its folder.

use crate::{file_name, list, read, Game, Launch};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The library folder of a drive, from its `.GamingRoot` file or the default name.
pub fn library(drive: &Path) -> PathBuf {
    std::fs::read(drive.join(".GamingRoot")).ok().and_then(|b| gaming_root(&b)).map(|p| drive.join(p)).unwrap_or_else(|| drive.join("XboxGames"))
}

/// "RGBX", a count, and then the relative folder in UTF-16.
fn gaming_root(b: &[u8]) -> Option<String> {
    if b.len() < 8 || &b[..4] != b"RGBX" {
        return None;
    }
    let u: Vec<u16> = b[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    let s = String::from_utf16(&u).ok()?;
    let s = s.trim_matches(['\\', '/']);
    // Stay inside the drive.
    (!s.is_empty() && !s.contains(':') && !s.contains("..")).then(|| s.to_string())
}

pub fn scan(library: &Path) -> Vec<Game> {
    list(library).iter().filter_map(|d| game(d)).collect()
}

fn game(folder: &Path) -> Option<Game> {
    let dir = folder.join("Content");
    let text = read(&dir.join("MicrosoftGame.config"))?;
    let id = tag(&text, "Identity")?;
    let name = attr(id, "Name")?;
    let publisher = attr(id, "Publisher")?;
    let app = tag(&text, "Executable").and_then(|t| attr(t, "Id")).unwrap_or_else(|| "Game".into());
    let vis = tag(&text, "ShellVisuals").unwrap_or("");
    let title = attr(vis, "DefaultDisplayName").filter(|s| !s.starts_with("ms-resource")).unwrap_or_else(|| file_name(folder));
    let aumid = format!("{name}_{}!{app}", publisher_id(&publisher));
    let mut g = Game::new("xbox", &name, &title, Launch::Uri(format!("shell:AppsFolder\\{aumid}")));
    let pic = |k: &str| attr(vis, k).map(|p| dir.join(p)).filter(|p| p.is_file());
    g.icon = pic("Square480x480Logo").or_else(|| pic("Square150x150Logo")).or_else(|| pic("StoreLogo"));
    g.hero = pic("SplashScreenImage");
    g.dir = Some(folder.to_path_buf());
    Some(g)
}

fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open) {
        let start = from + i + open.len();
        if xml[start..].starts_with(|c: char| c.is_whitespace()) {
            return xml[start..].split('>').next();
        }
        from = start;
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    for (i, _) in tag.match_indices(name) {
        let before_ok = tag[..i].ends_with(|c: char| c.is_whitespace());
        let rest = tag[i + name.len()..].trim_start();
        if let (true, Some(v)) = (before_ok, rest.strip_prefix('=')) {
            let v = v.trim_start();
            let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let v = v[1..].split(q).next()?;
            return Some(v.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"));
        }
    }
    None
}

/// Windows' 13-letter publisher id: 64 bits of the SHA-256 of the UTF-16 name, in base 32.
pub fn publisher_id(publisher: &str) -> String {
    let bytes: Vec<u8> = publisher.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let h = Sha256::digest(&bytes);
    let n = u64::from_be_bytes(h[..8].try_into().unwrap()) as u128;
    let n = n << 1; // 65 bits = 13 groups of 5
    (0..13).map(|i| b"0123456789abcdefghjkmnpqrstvwxyz"[((n >> (60 - i * 5)) & 31) as usize] as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_publisher() {
        assert_eq!(publisher_id("CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"), "8wekyb3d8bbwe");
    }

    #[test]
    fn reads_a_game() {
        let lib = std::env::temp_dir().join(format!("openrack-xbox-{}", std::process::id()));
        let c = lib.join("Forza Test/Content");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::create_dir_all(lib.join("GameSave")).unwrap();
        std::fs::write(c.join("MicrosoftGame.config"), r#"<?xml version="1.0"?><Game configVersion="1">
          <Identity Name="Microsoft.Forza" Publisher="CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US" Version="1.0"/>
          <ExecutableList><Executable Name="forza.exe" Id="ForzaApp"/></ExecutableList>
          <ShellVisuals DefaultDisplayName="Forza &amp; Friends" StoreLogo="none.png"/></Game>"#).unwrap();
        let g = scan(&lib);
        std::fs::remove_dir_all(&lib).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "Forza & Friends");
        assert_eq!(g[0].launch, Launch::Uri("shell:AppsFolder\\Microsoft.Forza_8wekyb3d8bbwe!ForzaApp".into()));
    }

    #[test]
    fn gaming_root_file() {
        let mut b = b"RGBX\x01\0\0\0".to_vec();
        b.extend("Juegos\0".encode_utf16().flat_map(|c| c.to_le_bytes()));
        assert_eq!(gaming_root(&b).as_deref(), Some("Juegos"));
        assert_eq!(gaming_root(b"RGBX"), None);
    }
}
