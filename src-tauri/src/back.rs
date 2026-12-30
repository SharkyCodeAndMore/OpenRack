//! Brings OpenRack back when the game that it opened ends.
//!
//! It looks for the game in the system's list of processes, by the programs in its folder, and once it
//! is there it waits for that game alone. The processes of a game with an anti-cheat are never opened,
//! not even to read where they are: for those it only looks at the list now and then.

use crate::direct::{protected, win};
use crate::tray;
use openrack_scan::{dir_key, store, Game, Launch};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Goes up with each game, so only the last one brings the window back.
#[derive(Default)]
pub struct Last(AtomicU32);

/// Programs that come with games and are not the game. Many games share these names.
const EXTRAS: [&str; 12] = ["crash", "crs-", "handler", "helper", "setup", "install", "redist", "error", "repair", "createdump", "start_protected_game", "dotnetfx"];

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Back,
    Leave,
}

/// Kept apart from Windows so it can be tested.
#[derive(Default)]
struct Watch {
    launcher: bool,
    game: bool,
    gone_since: Option<Duration>,
}

impl Watch {
    fn step(&mut self, now: Duration, launcher: bool, game: bool) -> Step {
        self.launcher |= launcher;
        self.game |= game;
        // A launcher can stay open after its game, or show itself again.
        if if self.game { game } else { launcher } {
            self.gone_since = None;
            return Step::Wait;
        }
        if !self.game && !self.launcher {
            // Long enough for a big update, or to sign in, before the game.
            return if now > Duration::from_secs(7200) { Step::Leave } else { Step::Wait };
        }
        // Some games close and open again while they start.
        if now - *self.gone_since.get_or_insert(now) >= Duration::from_secs(4) { Step::Back } else { Step::Wait }
    }
}

/// What to wait for once the game is open, without looking at the rest of the system.
#[derive(Default)]
struct Hold {
    windows: Vec<isize>,
    processes: Vec<u32>,
}

impl Hold {
    /// Returns when all of it is gone, or when `stop` says so. False when there was nothing it could wait for.
    fn wait(&self, stop: impl Fn() -> bool) -> bool {
        if !self.windows.is_empty() {
            while !stop() && win::on_screen(&self.windows) {
                std::thread::sleep(Duration::from_secs(1));
            }
            return true;
        }
        let open: Vec<_> = self.processes.iter().filter_map(|id| win::Running::open(*id)).collect();
        for p in &open {
            while !stop() && !p.ended(1000) {}
        }
        !open.is_empty()
    }
}

/// How long until the next look at the list of processes.
fn pause(now: Duration, w: &Watch) -> Duration {
    Duration::from_millis(match now.as_secs() {
        _ if w.gone_since.is_some() => 2000,
        // Only a game that cannot be waited for gets here while it is open.
        _ if w.game => 5000,
        0..=60 => 1500,
        61..=600 => 3000,
        _ => 10000,
    })
}

struct Programs {
    names: HashSet<String>,
    /// The folder to check, unless the game has an anti-cheat.
    inside: Option<String>,
    /// What was opened is in the folder itself, so it may be a launcher that leaves other programs running.
    windowed: bool,
}

impl Programs {
    fn of(g: &Game) -> Option<Self> {
        let dir = g.dir.as_deref()?;
        let inside = format!("{}/", dir_key(dir));
        let own = match &g.launch {
            Launch::Exe { path, .. } if dir_key(path).starts_with(&inside) => Some(path),
            _ => None,
        };
        let names = match own.filter(|p| g.source == "manual" && is_exe(p)) {
            // It can be in a folder with other things, such as Downloads.
            Some(p) => HashSet::from([name(p)]),
            None => programs_in(dir),
        };
        let safe = g.source != "riot" && !protected(dir, 7);
        (!names.is_empty()).then(|| Programs { names, inside: safe.then_some(inside), windowed: own.is_some() })
    }

    /// Whether its launcher and the game itself are running, and how to wait for the game.
    fn running(&self) -> (bool, bool, Hold) {
        let mut all = win::processes();
        all.retain(|p| self.names.contains(&p.name) && self.inside.as_ref().is_none_or(|d| win::path(p.id).is_none_or(|x| dir_key(&x).starts_with(d))));
        let (launchers, games): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| p.name.contains("launcher"));
        let ids: Vec<u32> = games.iter().map(|p| p.id).collect();
        let mut hold = Hold::default();
        let game = if self.windowed {
            hold.windows = win::windows(&ids, true);
            !hold.windows.is_empty()
        } else {
            !ids.is_empty()
        };
        if self.inside.is_some() && !self.windowed {
            hold.processes = ids;
        }
        (!launchers.is_empty(), game, hold)
    }
}

/// An app that is installed twice, from the Store and with its own installer. Only one of the two runs:
/// opening the other makes a new window in the one that was already there. So what counts is the
/// windows that were not there before, in either of them. The ones that the person opens later on their
/// own do not count.
pub struct Copies {
    app: &'static store::App,
    others: Vec<String>,
    before: Vec<isize>,
    ours: Vec<isize>,
    /// When the first one showed up.
    since: Option<Duration>,
}

impl Copies {
    /// To be called before opening the app.
    pub fn of(g: &Game, all: &[Game]) -> Option<Self> {
        let program = |g: &Game| match (&g.launch, store::app(g)) {
            (_, Some(a)) => Some(name(Path::new(a.program))),
            (Launch::Exe { path, .. }, _) => Some(name(path)),
            _ => None,
        };
        let ours = program(g)?;
        let app = all.iter().filter_map(store::app).find(|a| name(Path::new(a.program)) == ours)?;
        let others = all.iter().filter(|o| program(o).as_ref() == Some(&ours)).filter_map(|o| match &o.launch {
            Launch::Exe { path, .. } => Some(dir_key(path)),
            _ => None,
        });
        let mut c = Copies { app, others: others.collect(), before: vec![], ours: vec![], since: None };
        c.before = c.windows();
        Some(c)
    }

    fn windows(&self) -> Vec<isize> {
        let program = name(Path::new(self.app.program));
        let ours = |p: &Path| self.app.runs(p) || self.others.contains(&dir_key(p));
        let ids: Vec<u32> = win::processes().into_iter().filter(|p| p.name == program && win::path(p.id).is_some_and(|x| ours(&x))).map(|p| p.id).collect();
        win::windows(&ids, false)
    }

    /// The windows to wait for, or none when it is not open.
    fn running(&mut self, now: Duration, open: Vec<isize>) -> Vec<isize> {
        const START: Duration = Duration::from_secs(20);
        if self.since.is_none() && now > START {
            // It showed a window that it already had.
            self.before.clear();
        }
        // While it starts, it can change one window for another.
        if self.since.is_none_or(|t| now - t < START) {
            self.ours.extend(open.iter().filter(|w| !self.before.contains(w)));
            if !self.ours.is_empty() {
                self.since.get_or_insert(now);
            }
        }
        open.into_iter().filter(|w| self.ours.contains(w)).collect()
    }
}

fn is_exe(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The programs in a game's folder, without the ones that are not the game.
pub fn programs_in(dir: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    collect(dir, 7, &mut out);
    out
}

fn collect(dir: &Path, depth: u8, out: &mut HashSet<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                collect(&p, depth - 1, out);
            }
        } else if is_exe(&p) {
            let n = name(&p);
            if !EXTRAS.iter().any(|x| n.contains(x)) {
                out.insert(n);
            }
        }
    }
}

/// Waits for the game to open and end, and shows the window again.
pub fn when_it_ends(app: &AppHandle, g: Game, mut copies: Option<Copies>) {
    let turn = app.state::<Last>().0.fetch_add(1, Relaxed) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        let programs = if copies.is_none() { Programs::of(&g) } else { None };
        if copies.is_none() && programs.is_none() {
            return;
        }
        let (start, mut w) = (Instant::now(), Watch::default());
        let another = || app.state::<Last>().0.load(Relaxed) != turn;
        while !another() {
            let (launcher, game, hold) = match (&mut copies, &programs) {
                (Some(c), _) => {
                    let windows = c.running(start.elapsed(), c.windows());
                    (false, !windows.is_empty(), Hold { windows, ..Default::default() })
                }
                (_, Some(p)) => p.running(),
                _ => return,
            };
            match w.step(start.elapsed(), launcher, game) {
                Step::Wait => {
                    let waited = game && hold.wait(another);
                    std::thread::sleep(if waited { Duration::from_millis(300) } else { pause(start.elapsed(), &w) });
                }
                Step::Leave => return,
                Step::Back => {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || tray::bring(&a));
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seen: &[(u64, bool, bool)]) -> Step {
        let mut w = Watch::default();
        seen.iter().map(|(t, l, g)| w.step(Duration::from_secs(*t), *l, *g)).last().unwrap()
    }

    #[test]
    fn comes_back_when_the_game_ends() {
        assert_eq!(run(&[(1, false, false), (9, false, true), (900, false, true)]), Step::Wait);
        assert_eq!(run(&[(9, false, true), (100, false, false), (102, false, false)]), Step::Wait);
        assert_eq!(run(&[(9, false, true), (100, false, false), (104, false, false)]), Step::Back);
        // It restarted itself.
        assert_eq!(run(&[(9, false, true), (10, false, false), (12, false, true), (15, false, false)]), Step::Wait);
    }

    #[test]
    fn does_not_mistake_the_launcher_for_the_game() {
        assert_eq!(run(&[(2, true, false), (600, true, false)]), Step::Wait);
        assert_eq!(run(&[(2, true, false), (60, true, true), (900, true, false), (905, true, false)]), Step::Back);
        // The launcher was closed without playing.
        assert_eq!(run(&[(2, true, false), (60, false, false), (65, false, false)]), Step::Back);
    }

    #[test]
    fn looks_less_and_less() {
        let at = |s: u64, w: &Watch| pause(Duration::from_secs(s), w).as_millis();
        let mut w = Watch::default();
        assert_eq!([at(5, &w), at(120, &w), at(3000, &w)], [1500, 3000, 10000]);
        w.step(Duration::from_secs(9), false, true);
        assert_eq!(at(9, &w), 5000);
        w.step(Duration::from_secs(900), false, false);
        assert_eq!(at(900, &w), 2000);
    }

    #[test]
    fn waits_for_a_program_to_end() {
        let mut child = std::process::Command::new("ping").args(["-n", "3", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let hold = Hold { processes: vec![child.id()], ..Default::default() };
        let t = Instant::now();
        assert!(hold.wait(|| true) && t.elapsed() < Duration::from_secs(1));
        assert!(hold.wait(|| false) && t.elapsed() > Duration::from_secs(1));
        assert!(child.try_wait().unwrap().is_some());
        assert!(!Hold::default().wait(|| false));
    }

    #[test]
    fn stays_away_when_nothing_opened() {
        assert_eq!(run(&[(1, false, false), (7000, false, false)]), Step::Wait);
        assert_eq!(run(&[(1, false, false), (7201, false, false)]), Step::Leave);
    }

    #[test]
    fn two_copies_of_an_app() {
        let path = std::path::PathBuf::from(r"C:\nowhere\opencapture\OpenCapture.exe");
        let beta = Game::new("other", "e6609369", "OpenCapture Beta", Launch::Exe { path: path.clone(), args: vec![] });
        let from_store = Game::new("other", "SharkyCodeAndMore.OpenCapture_msa7f41nc4wfy", "OpenCapture", Launch::Uri(String::new()));
        let game = Game::new("other", "2", "Game", Launch::Exe { path: "C:/x/Game.exe".into(), args: vec![] });
        let all = [beta.clone(), from_store.clone(), game.clone()];
        for g in [&beta, &from_store] {
            assert_eq!(Copies::of(g, &all).unwrap().others, [dir_key(&path)]);
        }
        assert!(Copies::of(&game, &all).is_none());
        // Alone, it is like any other program.
        assert!(Copies::of(&beta, &[beta.clone(), game]).is_none());
        let run = |before: &[isize], seen: &[(u64, &[isize])]| {
            let (mut c, mut w) = (Copies::of(&beta, &all).unwrap(), Watch::default());
            c.before = before.to_vec();
            seen.iter().map(|(t, open)| { let now = Duration::from_secs(*t); let g = !c.running(now, open.to_vec()).is_empty(); w.step(now, false, g) }).last().unwrap()
        };
        // It was closed.
        assert_eq!(run(&[], &[(1, &[]), (3, &[7]), (900, &[7])]), Step::Wait);
        assert_eq!(run(&[], &[(3, &[7]), (900, &[]), (904, &[])]), Step::Back);
        // The other one was open, with window 5: it makes window 7, and only that one counts.
        assert_eq!(run(&[5], &[(1, &[5]), (15, &[5])]), Step::Wait);
        assert_eq!(run(&[5], &[(1, &[5]), (3, &[5, 7]), (900, &[5, 7])]), Step::Wait);
        assert_eq!(run(&[5], &[(3, &[5, 7]), (900, &[7]), (905, &[7])]), Step::Wait);
        assert_eq!(run(&[5], &[(3, &[5, 7]), (900, &[5]), (904, &[5])]), Step::Back);
        // Another one that was opened by hand, much later.
        assert_eq!(run(&[], &[(3, &[7]), (900, &[7, 9])]), Step::Wait);
        assert_eq!(run(&[], &[(3, &[7]), (900, &[9]), (904, &[9])]), Step::Back);
        // A first window that gives way to the real one.
        assert_eq!(run(&[], &[(3, &[7]), (6, &[8]), (900, &[8])]), Step::Wait);
        // No new window: the one that was there counts.
        assert_eq!(run(&[5], &[(1, &[5]), (21, &[5]), (900, &[5])]), Step::Wait);
        assert_eq!(run(&[5], &[(21, &[5]), (900, &[]), (904, &[])]), Step::Back);
    }

    #[test]
    fn knows_the_programs_of_a_game() {
        let d = std::env::temp_dir().join(format!("openrack-back-{}", std::process::id()));
        for f in ["Launcher.exe", "bin/Game.exe", "bin/crashpad_handler.exe", "vc_redist.x64.exe", "data.txt"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "").unwrap();
        }
        let game = |source: &str| {
            let mut g = Game::new(source, "1", "Game", Launch::Exe { path: d.join("Launcher.exe"), args: vec![] });
            g.dir = Some(d.clone());
            let p = Programs::of(&g).unwrap();
            let mut n: Vec<_> = p.names.into_iter().collect();
            n.sort();
            (n, p.inside.is_some(), p.windowed)
        };
        assert_eq!(game("other"), (vec!["game.exe".into(), "launcher.exe".into()], true, true));
        assert_eq!(game("manual").0, ["launcher.exe"]);
        std::fs::create_dir_all(d.join("Game/Game/Binaries/Win64/AntiCheatExpert")).unwrap();
        assert!(!game("other").1);
        std::fs::remove_dir_all(d).unwrap();
    }
}
