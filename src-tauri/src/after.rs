//! Keeps Steam out of the way when OpenRack was the one that opened it: hides the minimized window
//! that it leaves on the taskbar and, if wanted, closes Steam when the game ends.
//!
//! It runs as a second, windowless copy of the program, so it works even if OpenRack is closed
//! while playing. It ends by itself.

use crate::direct::win;
use openrack_scan::{dir_key, windows::{steam_game_running, steam_program}, Game};
use std::path::Path;
use std::time::{Duration, Instant};

const FLAG: &str = "--steam-in-background";
const CLOSE: &str = "close";

pub fn watch(g: &Game, close: bool) {
    if let (Some(dir), Ok(me)) = (&g.dir, std::env::current_exe()) {
        let _ = std::process::Command::new(me).arg(FLAG).arg(dir).args(close.then_some(CLOSE)).spawn();
    }
}

/// True when this copy was started only to wait, and has finished.
pub fn handled() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|a| a != FLAG) {
        return false;
    }
    if let Some(dir) = args.next() {
        let hiding = std::thread::spawn(hide_at_start);
        if args.next().is_some_and(|a| a == CLOSE) {
            wait(Path::new(&dir));
        } else {
            let _ = hiding.join();
        }
    }
    true
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Close,
    /// Nothing to do: Steam is gone, or the game never started.
    Leave,
}

/// What to do, from what has been seen so far. Kept apart from Windows so it can be tested.
#[derive(Default)]
struct Watch {
    steam_seen: bool,
    played: bool,
    idle_since: Option<Duration>,
}

impl Watch {
    fn step(&mut self, now: Duration, steam: bool, playing: bool) -> Step {
        self.steam_seen |= steam;
        self.played |= playing;
        if !steam && (self.steam_seen || now > Duration::from_secs(60)) {
            return Step::Leave;
        }
        if playing {
            self.idle_since = None;
            return Step::Wait;
        }
        if !self.played {
            // Long enough for an update before the game.
            return if now > Duration::from_secs(1800) { Step::Leave } else { Step::Wait };
        }
        // Some seconds for the cloud save, or for a game that restarts itself.
        if now - *self.idle_since.get_or_insert(now) >= Duration::from_secs(15) { Step::Close } else { Step::Wait }
    }
}

/// Started with `-silent`, Steam still leaves its main window minimized, with a button on the taskbar.
/// Only the first minute, so that a window the person minimizes later stays where they left it.
fn hide_at_start() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        win::hide_minimized(&["steam.exe", "steamwebhelper.exe"]);
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn wait(dir: &Path) {
    let inside = format!("{}/", dir_key(dir));
    let (start, mut w) = (Instant::now(), Watch::default());
    loop {
        std::thread::sleep(Duration::from_secs(3));
        let all = win::processes();
        let steam = all.iter().any(|p| p.name == "steam.exe");
        // Steam says when any of its games is running; the folder covers the ones it misses.
        let playing = steam_game_running() || all.iter().any(|p| win::path(p.id).is_some_and(|x| dir_key(&x).starts_with(&inside)));
        match w.step(start.elapsed(), steam, playing) {
            Step::Wait => {}
            Step::Leave => return,
            Step::Close => {
                let ids: Vec<u32> = all.iter().filter(|p| p.name.starts_with("steam")).map(|p| p.id).collect();
                // An open window means that the person is using Steam.
                if !win::open_window(&ids) {
                    if let Some(s) = steam_program() {
                        let _ = std::process::Command::new(s).arg("-shutdown").spawn();
                    }
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds (second, steam, playing) and returns the last step.
    fn run(seen: &[(u64, bool, bool)]) -> Step {
        let mut w = Watch::default();
        seen.iter().map(|(t, s, p)| w.step(Duration::from_secs(*t), *s, *p)).last().unwrap()
    }

    #[test]
    fn closes_only_after_the_game_ends() {
        assert_eq!(run(&[(3, false, false), (9, true, false), (20, true, true), (900, true, true)]), Step::Wait);
        assert_eq!(run(&[(9, true, true), (100, true, false), (112, true, false)]), Step::Wait);
        assert_eq!(run(&[(9, true, true), (100, true, false), (115, true, false)]), Step::Close);
        // A second game before the time is up starts the wait again.
        assert_eq!(run(&[(9, true, true), (100, true, false), (110, true, true), (116, true, false)]), Step::Wait);
    }

    #[test]
    fn gives_up_quietly() {
        assert_eq!(run(&[(9, true, true), (50, false, false)]), Step::Leave);
        assert_eq!(run(&[(61, false, false)]), Step::Leave);
        assert_eq!(run(&[(9, true, false), (1700, true, false)]), Step::Wait);
        assert_eq!(run(&[(9, true, false), (1801, true, false)]), Step::Leave);
    }
}
