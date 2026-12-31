# OpenRack

**One light shelf for the games of every launcher.**

OpenRack finds the games installed on your PC, whichever store they came from, and puts them all on one shelf. You pick a game and it opens. The launcher works in the background, without showing its window.

![OpenRack with the Walnut theme](docs/screenshot.png)

## Why

Games on PC are spread over Steam, Epic, Xbox, Riot, Battle.net and more. Each one has its own library and its own window, and many open on a store page when all you wanted was to play.

OpenRack is the part that was missing: one place to see what you have and press Play. It does not replace the launchers or their accounts. It keeps them out of the way.

It also had to be small. OpenRack uses the web engine that Windows already includes, so the installer is about 2 MB. When you close its window it waits in an icon next to the clock, using about 15 MB of memory. You can turn that off in Settings, and then closing it closes everything.

## What it does

- **Finds your games by itself.** Steam, Epic Games, Xbox, Riot, Battle.net, EA, Ubisoft, GOG, Rockstar, and games that come with their own launcher. Apps from the Microsoft Store show up when OpenRack knows them, as it does with OpenCapture. There is nothing to import and no account to connect. You can also add any program by hand.
- **Keeps launcher windows away.** Steam and Epic start hidden, so you still have cloud saves, play time, achievements and online play.
- **Takes you to the launcher when you want it.** A button next to each launcher's name opens it with its own window.
- **Shows game updates.** With Steam, a mark tells you which games have an update and a bar shows how it goes. Those games also wait together on a shelf at the top. **Update and play** lets Steam do the work without its window, and **Only update** does the same without opening the game. With Riot it only tells you, and its client does the rest. OpenRack reads what those launchers write on your disk, so it knows only what they already know.
- **Shows your achievements.** For Steam games, how many you have unlocked. Steam already keeps that number on your disk, so there is nothing to sign in to.
- **Cleans up after you.** When the game ends, OpenRack closes Steam, but only if OpenRack opened it and you are not using it.
- **Steps aside while you play.** On Windows its window goes to the icon when a game opens, and comes back when the game ends. To notice, it only looks at the names of the programs that are running when a game has an anti-cheat. You can choose something else in Settings.
- **Opens games from the icon.** Right-click the icon next to the clock for your first favorite and the last four games you played. Games you hid are never listed there.
- **Can start with Windows.** Off by default. When you turn it on, OpenRack starts as just the icon, unless you prefer to see its window.
- **Lets you arrange the shelf.** Drag a game to put it where you want within its launcher, or its shelf. Favorites, your own shelves, and your own cover and background for each game.
- **Makes room for your pictures.** Put your own background behind the shelf, and a character next to it, over any theme.
- **Takes more themes.** Install a `.opentheme` file, or [make your own](docs/themes.md). A theme is only colors and pictures, never code, and the same file is meant to work in OpenCapture and OpenClips too.
- **Updates itself when you say so.** It tells you when there is a new version, and one click installs it. Updates are signed, and OpenRack refuses any that is not.
- **Hides what you want hidden.** Games you hid in Steam stay hidden here too, and you can hide any other. A password can keep them out of sight. It does not encrypt or lock the games themselves. [Forgot it?](#forgot-the-password)
- **Changes with you.** Six themes, each one a different shelf: Showcase, Walnut, Paper, Arcade, Cenote and Cartridge.
- **Speaks** English, Spanish and French.

![The page of a game](docs/game.png)

![Six themes](docs/themes.png)

## Install

Download `OpenRack-Setup-0.9.0.exe` from the [releases page](https://github.com/SharkyCodeAndMore/OpenRack/releases) and run it. It installs only for your user and does not need administrator rights. It is an early version, so expect rough edges.

The installer is not signed, so Windows may show a warning the first time. An antivirus may also be wary of it for being new. If yours complains, please [open an issue](https://github.com/SharkyCodeAndMore/OpenRack/issues) and say which one it is.

Made for Windows 11. It needs the WebView2 runtime, which Windows 11 already includes.

## Good to know

- **Riot games (VALORANT, League of Legends, Teamfight Tactics)** open in the Riot Client, and you press Play there. Riot has turned off automatic start on its side, so its own desktop shortcuts stop at the same button. What OpenRack does is clear the client away: once the game starts, it disappears from the taskbar and stays in the background. Before that it is never hidden, because it may be asking you to sign in or to update. To see the client again, open the game from OpenRack once more. OpenRack only hides the client's window, and does not touch the game or its anti-cheat. The League of Legends client stays visible, since that is where you find a match.
- **Games with their own launcher** may still show that launcher's window. OpenRack can only hide the ones that offer a way to start hidden. Silver Palace, for example, asks for administrator permission and waits for you to press Play, and then its launcher hides by itself.
- **EA games bought on Steam** start the EA app too. With The Sims 4, it shows only its loading screen for a few seconds and closes when you leave the game. OpenRack never hides the EA app.
- **Signing in is never hidden.** If a launcher needs you to sign in, its window stays in front of you.
- **Direct mode** is an option in Settings, off by default. It opens a Steam or Epic game without the launcher at all, when the game allows it. You lose cloud saves, play time, achievements and online play. OpenRack does not get around any protection: if a game asks for its launcher, it gets it, and games with an anti-cheat are never tried.
- **Steam, Epic, VALORANT, League of Legends and Silver Palace** are tested with real games. Xbox, Battle.net, games installed from the EA app, Ubisoft, GOG and Rockstar support is written, but has not been tried with real installs. If a game is missing, please open an issue.

## Forgot the password?

Choose **I forgot my password** where OpenRack asks for it, and type a new one. Windows Hello then asks for your PIN, finger or face, and the password changes only if Windows confirms it is you. OpenRack never sees your PIN, and nothing is sent anywhere. Keep in mind that anyone who knows the PIN of your Windows account can do the same.

Without Windows Hello, you can remove the password by hand:

1. Quit OpenRack: right-click its icon next to the clock and choose **Quit**.
2. Delete only `lock.txt` in `%APPDATA%\OpenRack`.
3. Open OpenRack and set a new password in Settings.

Your games stay hidden, and your favorites, covers and theme stay as they were.

## Linux

Planned, and partly done. The code that finds games in Steam, Heroic, Lutris and desktop entries is written and has tests, but OpenRack has not been run on a real Linux desktop yet.

## Keyboard

| Key | Action |
| --- | --- |
| Any letter | Search |
| Arrows | Move along the shelf |
| Left or Right, on a game's page | Go to the previous or the next game |
| Alt + Left or Right | Move the game one place on its shelf |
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
