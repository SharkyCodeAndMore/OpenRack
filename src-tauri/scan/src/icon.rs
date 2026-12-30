//! Copies the first icon of an .exe to an .ico file, without decoding it.

use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::*;

const RT_ICON: *const u16 = 3 as _;
const RT_GROUP_ICON: *const u16 = 14 as _;

/// Reuses the file from an earlier run while the program has not changed.
pub fn cached(exe: &Path, folder: &Path) -> Option<PathBuf> {
    keep(exe, folder, "ico", extract)
}

/// The same for a picture that is already a file.
pub fn copied(picture: &Path, folder: &Path) -> Option<PathBuf> {
    keep(picture, folder, "png", |p| std::fs::read(p).ok())
}

fn keep(from: &Path, folder: &Path, ext: &str, get: impl Fn(&Path) -> Option<Vec<u8>>) -> Option<PathBuf> {
    let m = std::fs::metadata(from).ok()?;
    let mut h = 0xcbf29ce484222325u64;
    let stamp = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    for b in crate::dir_key(from).bytes().chain(stamp.to_le_bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    let out = folder.join(format!("{h:016x}.{ext}"));
    if !out.is_file() {
        std::fs::create_dir_all(folder).ok()?;
        std::fs::write(&out, get(from)?).ok()?;
    }
    Some(out)
}

fn extract(exe: &Path) -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        // As data: nothing in the program runs.
        let m = LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE);
        if m.is_null() {
            return None;
        }
        let mut ico: Option<Vec<u8>> = None;
        EnumResourceNamesW(m, RT_GROUP_ICON, Some(first), &mut ico as *mut _ as isize);
        FreeLibrary(m);
        ico
    }
}

unsafe extern "system" fn first(m: HMODULE, _t: *const u16, name: *const u16, out: isize) -> i32 {
    *(out as *mut Option<Vec<u8>>) = build(m, name);
    0 // stop after the first group, which is the one Windows shows
}

unsafe fn resource<'a>(m: HMODULE, name: *const u16, kind: *const u16) -> Option<&'a [u8]> {
    let r = FindResourceW(m, name, kind);
    if r.is_null() {
        return None;
    }
    let p = LockResource(LoadResource(m, r));
    if p.is_null() { None } else { Some(std::slice::from_raw_parts(p as *const u8, SizeofResource(m, r) as usize)) }
}

unsafe fn build(m: HMODULE, name: *const u16) -> Option<Vec<u8>> {
    let g = resource(m, name, RT_GROUP_ICON)?;
    let n = u16::from_le_bytes([*g.get(4)?, *g.get(5)?]) as usize;
    // The group stores a resource number where the file stores an offset.
    let mut images = Vec::new();
    for e in g.get(6..6 + n * 14)?.chunks_exact(14) {
        let id = u16::from_le_bytes([e[12], e[13]]);
        images.push((&e[..8], resource(m, id as usize as *const u16, RT_ICON)?));
    }
    let mut out = g[..6].to_vec();
    let mut at = 6 + n * 16;
    for (head, data) in &images {
        out.extend_from_slice(head);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    images.iter().for_each(|(_, d)| out.extend_from_slice(d));
    Some(out)
}
