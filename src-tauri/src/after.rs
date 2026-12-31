//! Keeps launchers out of the way. Steam, when OpenRack was the one that opened it: hides the minimized
//! window that it leaves on the taskbar and, if wanted, closes Steam when the game or its update ends. Riot: the person
//! has to press Play in its client, so it is hidden only once the game has started.
//!
//! It runs as a second, windowless copy of the program, so it works even if OpenRack is closed
//! while playing. It ends by itself.

use crate::direct::win;
use openrack_scan::{dir_key, windows::{steam_game_running, steam_program, updates}, Game, UpdateState};
use std::path::Path;
use std::time::{Duration, Instant};

const FLAG: &str = "--steam-in-background";
const CLOSE: &str = "close";
const UPDATE: &str = "--steam-update-in-background";
const STEAM: [&str; 2] = ["steam.exe", "steamwebhelper.exe"];
const RIOT: &str = "--riot-in-background";
const RIOT_CLIENT: &str = "riot client.exe";
/// Teamfight Tactics opens the League of Legends client.
const RIOT_GAMES: [&str; 2] = ["valorant.exe", "leagueclient.exe"];

pub fn watch(g: &Game, close: bool) {
    if let (Some(dir), Ok(me)) = (&g.dir, std::env::current_exe()) {
        let _ = std::process::Command::new(me).arg(FLAG).arg(dir).args(close.then_some(CLOSE)).spawn();
    }
}

/// The same while a game is only updated. Asked for it, Steam brings its main window up, even when it was already
/// open in the background. `close` only when OpenRack was the one that opened Steam.
pub fn watch_update(g: &Game, close: bool) {
    if let Ok(me) = std::env::current_exe() {
        let _ = std::process::Command::new(me).arg(UPDATE).arg(&g.id).args(close.then_some(CLOSE)).spawn();
    }
}

pub fn watch_riot() {
    if let Ok(me) = std::env::current_exe() {
        let _ = std::process::Command::new(me).arg(RIOT).spawn();
    }
}

/// True when this copy was started only to wait, and has finished.
pub fn handled() -> bool {
    let mut args = std::env::args_os().skip(1);
    let mut update = false;
    match args.next() {
        Some(a) if a == FLAG => {}
        Some(a) if a == UPDATE => update = true,
        Some(a) if a == RIOT => {
            riot();
            return true;
        }
        _ => return false,
    }
    if let Some(what) = args.next() {
        let hiding = std::thread::spawn(if update { hide_main_window } else { hide_at_start });
        if args.next().is_some_and(|a| a == CLOSE) {
            if update {
                let id = what.to_string_lossy();
                wait(|w, _| {
                    let now = updates(true).into_iter().find(|(i, _)| *i == id).map(|(_, u)| u.state);
                    // Already done, even if it was too quick to be seen.
                    w.played |= now.is_none();
                    now == Some(UpdateState::Running) || steam_game_running()
                });
            } else {
                let dir = Path::new(&what);
                let (inside, names) = (format!("{}/", dir_key(dir)), crate::back::programs_in(dir));
                // Steam says when any of its games is running; the folder covers the ones it misses.
                wait(|_, all| steam_game_running() || all.iter().any(|p| names.contains(&p.name) && win::path(p.id).is_some_and(|x| dir_key(&x).starts_with(&inside))));
            }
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
    let (start, mut others) = (Instant::now(), Default::default());
    while start.elapsed() < Duration::from_secs(60) {
        win::hide_minimized(&STEAM, &mut others);
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether Steam's main window is in sight. The one to sign in has another title.
pub fn steam_in_sight() -> bool {
    !win::titled(&STEAM, "Steam").is_empty()
}

/// Hides the main window that Steam brings up for an update. It comes back when the person opens Steam.
fn hide_main_window() {
    let (start, mut hidden) = (Instant::now(), None::<Instant>);
    // After the first time only a moment more, so it never fights with someone who opens Steam.
    while hidden.map_or(start.elapsed() < Duration::from_secs(60), |h| h.elapsed() < Duration::from_secs(2)) {
        for w in win::titled(&STEAM, "Steam") {
            win::hide(w);
            hidden.get_or_insert_with(Instant::now);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Debug, PartialEq)]
enum Riot {
    Wait,
    Hide,
    Leave,
}

/// Kept apart from Windows so it can be tested.
#[derive(Default)]
struct RiotWatch {
    client_seen: bool,
    game_since: Option<Duration>,
}

impl RiotWatch {
    fn step(&mut self, now: Duration, client: bool, game: bool) -> Riot {
        self.client_seen |= client;
        if !client && (self.client_seen || now > Duration::from_secs(60)) {
            return Riot::Leave;
        }
        match (game, self.game_since) {
            // Before the game, the window may be asking to sign in, to update or to press Play.
            // Long enough for an update.
            (false, None) => if now > Duration::from_secs(1800) { Riot::Leave } else { Riot::Wait },
            (false, Some(_)) => Riot::Leave,
            // It minimizes itself more than once while the game opens.
            (true, since) => if now - since.unwrap_or(now) > Duration::from_secs(60) {
                Riot::Leave
            } else {
                self.game_since = since.or(Some(now));
                Riot::Hide
            },
        }
    }
}

fn riot() {
    let (start, mut w, mut others) = (Instant::now(), RiotWatch::default(), Default::default());
    loop {
        let all = win::processes();
        let on = |n: &str| all.iter().any(|p| p.name == n);
        let pause = match w.step(start.elapsed(), on(RIOT_CLIENT), RIOT_GAMES.iter().any(|g| on(g))) {
            Riot::Wait => 500,
            Riot::Hide => {
                win::hide_minimized(&[RIOT_CLIENT], &mut others);
                150
            }
            Riot::Leave => return,
        };
        std::thread::sleep(Duration::from_millis(pause));
    }
}

/// Waits while Steam is `busy`, and then closes it.
fn wait(busy: impl Fn(&mut Watch, &[win::Process]) -> bool) {
    let (start, mut w) = (Instant::now(), Watch::default());
    loop {
        std::thread::sleep(Duration::from_secs(3));
        let all = win::processes();
        let steam = all.iter().any(|p| p.name == "steam.exe");
        let playing = busy(&mut w, &all);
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
    fn hides_riot_only_with_the_game_open() {
        let run = |seen: &[(u64, bool, bool)]| {
            let mut w = RiotWatch::default();
            seen.iter().map(|(t, c, g)| w.step(Duration::from_secs(*t), *c, *g)).last().unwrap()
        };
        // Signing in, updating or waiting for Play.
        assert_eq!(run(&[(1, false, false), (5, true, false), (900, true, false)]), Riot::Wait);
        assert_eq!(run(&[(5, true, false), (20, true, true)]), Riot::Hide);
        assert_eq!(run(&[(5, true, false), (20, true, true), (80, true, true)]), Riot::Hide);
        // Later it belongs to the person again.
        assert_eq!(run(&[(5, true, false), (20, true, true), (81, true, true)]), Riot::Leave);
        assert_eq!(run(&[(5, true, false), (20, true, true), (40, true, false)]), Riot::Leave);
        assert_eq!(run(&[(5, true, false), (9, false, false)]), Riot::Leave);
        assert_eq!(run(&[(61, false, false)]), Riot::Leave);
        assert_eq!(run(&[(5, true, false), (1801, true, false)]), Riot::Leave);
    }

    #[test]
    fn closes_after_an_update_too_quick_to_see() {
        let mut w = Watch { played: true, ..Default::default() };
        assert_eq!(w.step(Duration::from_secs(9), true, false), Step::Wait);
        assert_eq!(w.step(Duration::from_secs(24), true, false), Step::Close);
    }

    #[test]
    fn gives_up_quietly() {
        assert_eq!(run(&[(9, true, true), (50, false, false)]), Step::Leave);
        assert_eq!(run(&[(61, false, false)]), Step::Leave);
        assert_eq!(run(&[(9, true, false), (1700, true, false)]), Step::Wait);
        assert_eq!(run(&[(9, true, false), (1801, true, false)]), Step::Leave);
    }
}
