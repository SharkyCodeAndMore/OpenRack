# OpenRack

**One light shelf for the games of every launcher.**

OpenRack finds the games installed on your PC, whichever store they came from, and puts them all on one shelf. You pick a game and it opens. The launcher works in the background, without showing its window.

![OpenRack with the Walnut theme](docs/screenshot.png)

## Why

Games on PC are spread over Steam, Epic, Xbox, Riot, Battle.net and more. Each one has its own library and its own window, and many open on a store page when all you wanted was to play.

OpenRack is the part that was missing: one place to see what you have and press Play. It does not replace the launchers or their accounts. It keeps them out of the way.

It also had to be small. OpenRack uses the web engine that Windows already includes, so the installer is about 2 MB, and it does not run in the background when you close it.

## What it does

- **Finds your games by itself.** Steam, Epic Games, Xbox, Riot, Battle.net, EA, Ubisoft, GOG, Rockstar, and games that come with their own launcher. There is nothing to import and no account to connect. You can also add any program by hand.
- **Keeps launcher windows away.** Steam and Epic start hidden, so you still have cloud saves, play time, achievements and online play.
- **Cleans up after you.** When the game ends, OpenRack closes Steam, but only if OpenRack opened it and you are not using it.
- **Lets you arrange the shelf.** Favorites, your own shelves and your own covers.
- **Makes room for your pictures.** Put your own background behind the shelf, and a character next to it, over any theme.
- **Takes more themes.** Install a `.opentheme` file, or [make your own](docs/themes.md). A theme is only colors and pictures, never code, and the same file is meant to work in OpenCapture and OpenClips too.
- **Updates itself when you say so.** It tells you when there is a new version, and one click installs it. Updates are signed, and OpenRack refuses any that is not.
- **Hides what you want hidden.** Games you hid in Steam stay hidden here too, and you can hide any other. A password can keep them out of sight. It does not encrypt or lock the games themselves.
- **Changes with you.** Six themes, each one a different shelf: Showcase, Walnut, Paper, Arcade, Cenote and Cartridge.
- **Speaks** English, Spanish and French.

![The page of a game](docs/game.png)

![Six themes](docs/themes.png)

## Install

Download `OpenRack-Setup-0.8.1.exe` from the [releases page](https://github.com/SharkyCodeAndMore/OpenRack/releases) and run it. It installs only for your user and does not need administrator rights. It is an early version, so expect rough edges.

The installer is not signed, so Windows may show a warning the first time.

Made for Windows 11. It needs the WebView2 runtime, which Windows 11 already includes.

## Good to know

- **Riot games (VALORANT, League of Legends, Teamfight Tactics)** open in the Riot Client, and you press Play there. Riot has turned off automatic start on its side, so its own desktop shortcuts stop at the same button. What OpenRack does is clear the client away: once the game starts, it disappears from the taskbar and stays in the background. Before that it is never hidden, because it may be asking you to sign in or to update. To see the client again, open the game from OpenRack once more. OpenRack only hides the client's window, and does not touch the game or its anti-cheat. The League of Legends client stays visible, since that is where you find a match.
- **Games with their own launcher** may still show that launcher's window. OpenRack can only hide the ones that offer a way to start hidden. Silver Palace, for example, asks for administrator permission and waits for you to press Play, and then its launcher hides by itself.
- **Direct mode** is an option in Settings, off by default. It opens a Steam or Epic game without the launcher at all, when the game allows it. You lose cloud saves, play time, achievements and online play. OpenRack does not get around any protection: if a game asks for its launcher, it gets it, and games with an anti-cheat are never tried.
- **Steam, Epic, VALORANT, League of Legends and Silver Palace** are tested with real games. Xbox, Battle.net, EA, Ubisoft, GOG and Rockstar support is written, but has not been tried with real installs. If a game is missing, please open an issue.

## Linux

Planned, and partly done. The code that finds games in Steam, Heroic, Lutris and desktop entries is written and has tests, but OpenRack has not been run on a real Linux desktop yet.

## Keyboard

| Key | Action |
| --- | --- |
| Any letter | Search |
| Arrows | Move along the shelf |
| Enter | Open a game's page, and again to play |
| Esc | Go back |
| F5 | Look for games again |

## Privacy

There is no account, no tracking and no server of ours. Covers come from the files Steam already has. For the other games, OpenRack asks GOG's public games database and sends only the game's name or its id in the store. You can turn that off in Settings. To look for updates it asks GitHub for the latest version number, and sends nothing about you or your games. Both can be turned off in Settings.

## Build

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) and [Tauri's system packages](https://tauri.app/start/prerequisites/).

```
npm install
npm run dev
npm run build
```

| Folder | What is in it |
| --- | --- |
| `ui` | The interface: plain HTML, CSS and JavaScript, with no build step |
| `src-tauri/src` | The app: opening games, covers and settings |
| `src-tauri/scan` | The game finder, a separate crate with its own tests |

To see what the finder sees on your PC, run this inside `src-tauri`:

```
cargo run -p openrack-scan --example list
```

## Related

[OpenCapture](https://github.com/SharkyCodeAndMore/OpenCapture) shows your console on the PC through a capture card, and OpenRack puts it on the shelf with your games. [OpenClips](https://github.com/SharkyCodeAndMore/OpenClips) records clips of what you play.

## License

[MIT](LICENSE). Icons are Material Symbols (Apache 2.0) and the font is Archivo (OFL). Game names and covers belong to their owners. OpenRack is not affiliated with any of the stores it works with.
