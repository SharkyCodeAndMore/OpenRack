//! Starts games and opens folders with what the system has.

use openrack_scan::Launch;
#[cfg(windows)]
use openrack_scan::windows;
use std::io;
use std::path::Path;

#[cfg(windows)]
fn shell(target: &std::ffi::OsStr, args: &[String], cwd: Option<&Path>) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (file, params) = (wide(target), wide(args.join(" ").as_ref()));
    let cwd = cwd.map(|c| wide(c.as_os_str()));
    // ShellExecute, unlike CreateProcess, asks for permission when a game needs administrator rights.
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), std::ptr::null(), file.as_ptr(), params.as_ptr(), cwd.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()), SW_SHOWNORMAL)
    } as isize;
    if r > 32 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(windows)]
fn installed(program: Option<String>) -> Option<String> {
    program.filter(|p| Path::new(p).is_file())
}

#[cfg(windows)]
pub fn launch(l: &Launch) -> io::Result<()> {
    match l {
        Launch::Uri(u) => {
            // Asked like this, Steam and Epic stay in the background instead of opening their window.
            if let (Some(id), Some(exe)) = (u.strip_prefix("steam://rungameid/"), installed(windows::steam_program())) {
                return shell(exe.as_ref(), &["-silent".into(), "-applaunch".into(), id.into()], None);
            }
            if u.starts_with("com.epicgames.launcher://") && !u.contains('"') {
                if let Some(exe) = installed(windows::epic_program()) {
                    return shell(exe.as_ref(), &["-silent".into(), format!("\"{u}\"")], None);
                }
            }
            shell(u.as_ref(), &[], None)
        }
        Launch::Exe { path, args } => shell(path.as_os_str(), args, path.parent()),
    }
}

/// `id` is the one of OpenRack, `steam:` and a number.
#[cfg(windows)]
pub fn update(id: &str) -> io::Result<()> {
    let number = id.strip_prefix("steam:").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).ok_or(io::ErrorKind::InvalidInput)?;
    let exe = installed(windows::steam_program()).ok_or(io::ErrorKind::NotFound)?;
    shell(exe.as_ref(), &["-silent".into(), format!("steam://validate/{number}")], None)
}

#[cfg(windows)]
pub fn folder(dir: &Path) -> io::Result<()> {
    shell(dir.as_os_str(), &[], None)
}

/// Opens the folder of these files, with them selected. They have to be in the same one.
#[cfg(windows)]
pub fn files(paths: &[std::path::PathBuf]) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{System::Com::*, UI::Shell::*};
    let folder = paths.first().and_then(|p| p.parent()).ok_or(io::ErrorKind::NotFound)?;
    let place = |p: &Path| unsafe { ILCreateFromPathW(p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>().as_ptr()) };
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let all: Vec<_> = std::iter::once(folder).chain(paths.iter().map(|p| p.as_path())).map(place).collect();
        let r = if all.iter().any(|p| p.is_null()) {
            Err(io::ErrorKind::NotFound.into())
        } else {
            let items: Vec<_> = all[1..].iter().map(|p| ILFindLastID(*p) as *const _).collect();
            match SHOpenFolderAndSelectItems(all[0], items.len() as u32, items.as_ptr(), 0) {
                0 => Ok(()),
                e => Err(io::Error::from_raw_os_error(e)),
            }
        };
        all.into_iter().filter(|p| !p.is_null()).for_each(|p| ILFree(p));
        if com {
            CoUninitialize();
        }
        r
    }
}

#[cfg(not(windows))]
pub fn files(paths: &[std::path::PathBuf]) -> io::Result<()> {
    folder(paths.first().and_then(|p| p.parent()).ok_or(io::ErrorKind::NotFound)?)
}

#[cfg(not(windows))]
fn spawn(mut c: std::process::Command) -> io::Result<()> {
    use std::process::Stdio;
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(not(windows))]
pub fn launch(l: &Launch) -> io::Result<()> {
    match l {
        Launch::Uri(u) => {
            let mut c = std::process::Command::new("xdg-open");
            c.arg(u);
            spawn(c)
        }
        Launch::Exe { path, args } => {
            let mut c = std::process::Command::new(path);
            c.args(args);
            if let Some(d) = path.parent().filter(|d| d.is_dir()) {
                c.current_dir(d);
            }
            spawn(c)
        }
    }
}

#[cfg(not(windows))]
pub fn folder(dir: &Path) -> io::Result<()> {
    let mut c = std::process::Command::new("xdg-open");
    c.arg(dir);
    spawn(c)
}
