//! Opens a game without its launcher when the game allows it.
//!
//! Nothing is bypassed: the game's own program is started and watched for a moment. If it closes,
//! shows an error or calls its launcher, the launcher is used from then on. Games with an
//! anti-cheat are never tried.

use openrack_scan::{dir_key, Game};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// It is running on its own.
    Direct,
    /// It needs its launcher. `started` means that the game already called it.
    Needs { started: bool },
}

const ANTICHEAT: &[&str] = &["easyanticheat", "start_protected_game", "battleye", "beservice", "gameguard", "gamemon", "anticheat", "equ8", "vanguard"];

/// The program to start, or None when the game should not or cannot be tried.
pub fn program(g: &Game) -> Option<PathBuf> {
    let dir = g.dir.as_deref()?;
    if protected(dir, 3) {
        return None;
    }
    let folder = dir.file_name()?.to_string_lossy().to_string();
    let names = [plain(&g.name), plain(&folder)];
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).collect();
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // The one named like the game, or the one Unity pairs with a "<name>_Data" folder.
    let i = found.iter().position(|p| names.contains(&plain(&stem(p)))).or_else(|| found.iter().position(|p| dir.join(format!("{}_Data", stem(p))).is_dir()))?;
    Some(found.swap_remove(i))
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn protected(dir: &Path, depth: u8) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        ANTICHEAT.iter().any(|a| n.contains(a)) || (depth > 0 && e.file_type().is_ok_and(|t| t.is_dir()) && protected(&e.path(), depth - 1))
    })
}

const LAUNCHERS: &[&str] = &["steam.exe", "epicgameslauncher.exe"];

fn launcher_of(g: &Game) -> &'static str {
    if g.source == "epic" { LAUNCHERS[1] } else { LAUNCHERS[0] }
}

pub fn launcher_running(g: &Game) -> bool {
    win::processes().iter().any(|p| p.name == launcher_of(g))
}

/// Starts the program and watches it until it shows a window, for 20 seconds at most.
pub fn attempt(g: &Game, exe: &Path) -> Outcome {
    let Some(dir) = &g.dir else { return Outcome::Needs { started: false } };
    let Ok(mut child) = std::process::Command::new(exe).current_dir(exe.parent().unwrap_or(dir)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return Outcome::Needs { started: false };
    };
    let inside = format!("{}/", dir_key(dir));
    let names = crate::back::programs_in(dir);
    let (start, mut shown) = (Instant::now(), None::<Instant>);
    while start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(250));
        let all = win::processes();
        if all.iter().any(|p| p.name == launcher_of(g)) {
            return Outcome::Needs { started: true };
        }
        // Some games start a second program and close the first one.
        let closed = !matches!(child.try_wait(), Ok(None));
        let mut ours: Vec<u32> = all.iter().filter(|p| names.contains(&p.name) && win::path(p.id).is_some_and(|x| dir_key(&x).starts_with(&inside))).map(|p| p.id).collect();
        if !closed && !ours.contains(&child.id()) {
            ours.push(child.id());
        }
        if ours.is_empty() {
            return Outcome::Needs { started: false };
        }
        match win::window(&ours) {
            Some(win::Window::Message) => {
                // An error box, such as "start this game from Steam". Only what was just started is closed.
                if !closed {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                return Outcome::Needs { started: false };
            }
            // A few more seconds: some games open and then call their launcher.
            Some(win::Window::Normal) if shown.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(4) => return Outcome::Direct,
            _ => {}
        }
    }
    Outcome::Direct
}

pub mod win {
    use std::path::PathBuf;
    use std::collections::HashSet;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::{Diagnostics::ToolHelp::*, Threading::*};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub struct Process {
        pub id: u32,
        pub name: String,
    }

    pub fn processes() -> Vec<Process> {
        let mut out = Vec::new();
        unsafe {
            let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if s == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(s, &mut e);
            while more != 0 {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                out.push(Process { id: e.th32ProcessID, name: String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() });
                more = Process32NextW(s, &mut e);
            }
            CloseHandle(s);
        }
        out
    }

    pub fn path(id: u32) -> Option<PathBuf> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if h.is_null() {
                return None;
            }
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n);
            CloseHandle(h);
            (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    pub enum Window {
        Normal,
        /// The class Windows uses for message boxes.
        Message,
    }

    /// Whether any of these processes has a window on screen that is not minimized.
    pub fn open_window(ids: &[u32]) -> bool {
        let mut s = (ids, false);
        unsafe { EnumWindows(Some(open), &mut s as *mut (&[u32], bool) as isize) };
        s.1
    }

    unsafe extern "system" fn open(w: HWND, data: isize) -> i32 {
        let s = &mut *(data as *mut (&[u32], bool));
        let mut id = 0;
        GetWindowThreadProcessId(w, &mut id);
        if s.0.contains(&id) && IsWindowVisible(w) != 0 && IsIconic(w) == 0 && GetWindowTextLengthW(w) > 0 {
            s.1 = true;
            return 0;
        }
        1
    }

    /// The windows in sight of these programs with exactly this title.
    pub fn titled(programs: &[&str], title: &str) -> Vec<HWND> {
        let title: Vec<u16> = title.encode_utf16().collect();
        let mut s = (title, Vec::<(HWND, u32)>::new());
        unsafe { EnumWindows(Some(with_title), &mut s as *mut (Vec<u16>, Vec<(HWND, u32)>) as isize) };
        if s.1.is_empty() {
            return Vec::new();
        }
        let ids: Vec<u32> = processes().into_iter().filter(|p| programs.contains(&p.name.as_str())).map(|p| p.id).collect();
        s.1.into_iter().filter(|(_, id)| ids.contains(id)).map(|(w, _)| w).collect()
    }

    unsafe extern "system" fn with_title(w: HWND, data: isize) -> i32 {
        let s = &mut *(data as *mut (Vec<u16>, Vec<(HWND, u32)>));
        if IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
            let mut text = [0u16; 64];
            let n = GetWindowTextW(w, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
            if text[..n] == s.0[..] {
                let mut id = 0;
                GetWindowThreadProcessId(w, &mut id);
                s.1.push((w, id));
            }
        }
        1
    }

    pub fn hide(w: HWND) {
        unsafe { ShowWindow(w, SW_HIDE) };
    }

    /// Hides the minimized windows of these programs. They come back when the program shows them again.
    /// Goes by the system's list of processes, so it never opens a process, not even to read its name.
    /// `others` keeps the windows already known to be from other programs: that list is slow to get, and this runs often.
    pub fn hide_minimized(programs: &[&str], others: &mut HashSet<(isize, u32)>) {
        let mut found: Vec<(HWND, u32)> = Vec::new();
        unsafe { EnumWindows(Some(minimized), &mut found as *mut Vec<(HWND, u32)> as isize) };
        found.retain(|(w, id)| !others.contains(&(*w as isize, *id)));
        if found.is_empty() {
            return;
        }
        let ids: Vec<u32> = processes().into_iter().filter(|p| programs.contains(&p.name.as_str())).map(|p| p.id).collect();
        for (w, id) in found {
            if ids.contains(&id) {
                hide(w);
            } else {
                others.insert((w as isize, id));
            }
        }
    }

    unsafe extern "system" fn minimized(w: HWND, data: isize) -> i32 {
        if IsIconic(w) != 0 && IsWindowVisible(w) != 0 {
            let mut id = 0;
            GetWindowThreadProcessId(w, &mut id);
            (*(data as *mut Vec<(HWND, u32)>)).push((w, id));
        }
        1
    }

    /// A program that is open, only to know when it ends.
    pub struct Running(windows_sys::Win32::Foundation::HANDLE);

    impl Running {
        pub fn open(id: u32) -> Option<Self> {
            let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
            (!h.is_null()).then_some(Running(h))
        }

        /// Waits this many milliseconds at most. Windows does the waiting. If it cannot, that counts as ended.
        pub fn ended(&self, ms: u32) -> bool {
            unsafe { WaitForSingleObject(self.0, ms) != windows_sys::Win32::Foundation::WAIT_TIMEOUT }
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Whether any of these windows is still there.
    pub fn on_screen(windows: &[isize]) -> bool {
        windows.iter().any(|w| unsafe { IsWindowVisible(*w as HWND) } != 0)
    }

    /// The windows of these processes that are on screen or minimized. `all` includes menus and dialogs.
    pub fn windows(ids: &[u32], all: bool) -> Vec<isize> {
        let mut s = (ids, all, Vec::new());
        unsafe { EnumWindows(Some(add_window), &mut s as *mut (&[u32], bool, Vec<isize>) as isize) };
        s.2
    }

    unsafe extern "system" fn add_window(w: HWND, data: isize) -> i32 {
        let s = &mut *(data as *mut (&[u32], bool, Vec<isize>));
        let mut id = 0;
        GetWindowThreadProcessId(w, &mut id);
        if s.0.contains(&id) && IsWindowVisible(w) != 0 && (s.1 || GetWindow(w, GW_OWNER).is_null()) {
            s.2.push(w as isize);
        }
        1
    }

    struct Search<'a> {
        ids: &'a [u32],
        found: Option<Window>,
    }

    /// The visible window of any of these processes. A message box wins over the rest.
    pub fn window(ids: &[u32]) -> Option<Window> {
        let mut s = Search { ids, found: None };
        unsafe { EnumWindows(Some(each), &mut s as *mut Search as isize) };
        s.found
    }

    unsafe extern "system" fn each(w: HWND, data: isize) -> i32 {
        let s = &mut *(data as *mut Search);
        let mut id = 0;
        GetWindowThreadProcessId(w, &mut id);
        if s.ids.contains(&id) && IsWindowVisible(w) != 0 {
            let mut b = [0u16; 32];
            let n = GetClassNameW(w, b.as_mut_ptr(), 32).max(0) as usize;
            if String::from_utf16_lossy(&b[..n]) == "#32770" {
                s.found = Some(Window::Message);
                return 0;
            }
            s.found = Some(Window::Normal);
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrack_scan::Launch;

    fn folder(tag: &str, files: &[&str]) -> Game {
        let d = std::env::temp_dir().join(format!("openrack-{tag}-{}", std::process::id())).join("My Game");
        for f in files {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let mut g = Game::new("steam", "1", "My Game: Deluxe", Launch::Uri(String::new()));
        g.dir = Some(d);
        g
    }

    #[test]
    fn picks_the_game_and_not_its_tools() {
        let name = |g: &Game| program(g).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!(name(&folder("a", &["MyGameServer.exe", "MyGame.exe"])).as_deref(), Some("MyGame.exe"));
        assert_eq!(name(&folder("b", &["crash.exe", "mg.exe", "mg_Data/x"])).as_deref(), Some("mg.exe"));
        assert_eq!(name(&folder("c", &["editor.exe"])), None);
        assert_eq!(name(&folder("d", &["MyGame.exe", "bin/EasyAntiCheat/x.dll"])), None);
    }
}

#[cfg(test)]
mod real {
    /// Opens real games: `OPENRACK_TRY="Balatro,Terraria" cargo test real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn try_installed_games() {
        let names = std::env::var("OPENRACK_TRY").unwrap_or_default();
        let games = openrack_scan::scan(&std::env::temp_dir().join("openrack-icons"));
        for n in names.split(',') {
            let Some(g) = games.iter().find(|g| g.name == n) else { println!("{n}: not installed"); continue };
            if super::launcher_running(g) {
                println!("{n}: skipped, launcher open");
                continue;
            }
            let t = std::time::Instant::now();
            let r = super::program(g).map(|p| super::attempt(g, &p));
            println!("{n}: {r:?} in {:.1?}", t.elapsed());
            // Close what this test opened.
            let inside = format!("{}/", openrack_scan::dir_key(g.dir.as_deref().unwrap()));
            for p in super::win::processes() {
                if super::win::path(p.id).is_some_and(|x| openrack_scan::dir_key(&x).starts_with(&inside)) {
                    let _ = std::process::Command::new("taskkill").args(["/F", "/PID", &p.id.to_string()]).output();
                }
            }
            if matches!(r, Some(super::Outcome::Needs { started: true })) {
                if let Some(s) = openrack_scan::windows::steam_program() {
                    std::thread::sleep(std::time::Duration::from_secs(8));
                    let _ = std::process::Command::new(s).arg("-shutdown").spawn();
                    std::thread::sleep(std::time::Duration::from_secs(8));
                }
            }
        }
    }
}
