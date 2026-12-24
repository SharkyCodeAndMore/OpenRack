# Themes

A theme is one file that works in OpenRack, OpenCapture and OpenClips. Install it from any of them and it shows up in all three.

This is version 1 of the format. It has colors only. Pictures are already part of the file layout, but apps ignore them for now.

## The file

`<id>.opentheme` is a zip file with this inside:

```
theme.json          required
images/<name>.png   optional, ignored in version 1 (.png, .jpg, .jpeg or .webp)
```

A theme is only data. There is no CSS, no script and no link to anything outside the file.

## theme.json

UTF-8 text. A complete example:

```json
{
  "format": 1,
  "id": "nogal",
  "name": { "en": "Walnut", "es": "Nogal", "fr": "Noyer" },
  "author": "SharkyCodeAndMore",
  "version": "1.0.0",
  "scheme": "dark",
  "colors": {
    "background": "#2d3325",
    "surface": "#353c2c",
    "raised": "#262b1f",
    "hover": "#3c4431",
    "text": "#f6efdf",
    "muted": "#b9b89c",
    "line": "#4a523c",
    "accent": "#f2b04c",
    "onAccent": "#2a1a08"
  },
  "apps": {
    "openrack": {
      "top": "#a76b3c",
      "front": "#6d4123",
      "frontInk": "#f7e2c4",
      "edge": "#c98a55",
      "spine": "#3b2414",
      "shadow": "#0e120896",
      "glow": "#12160c8c",
      "caseRadius": 4
    }
  }
}
```

| Key | Required | What it is |
|---|---|---|
| `format` | yes | The number `1` |
| `id` | yes | 1 to 40 characters: `a-z`, `0-9` and `-`, not starting with `-`. Not a Windows device name (`con`, `prn`, `aux`, `nul`, `com0`-`com9`, `lpt0`-`lpt9`) |
| `name` | yes | Name by language code. `en` is required. Up to 40 characters each, no control characters |
| `author` | no | Up to 80 characters |
| `version` | no | Version of the theme, up to 20 characters |
| `scheme` | yes | `dark` or `light`. For what the system draws, such as scroll bars and lists |
| `colors` | yes | The nine colors below, all of them |
| `apps` | no | Extras for one app, by app: `openrack`, `opencapture`, `openclips` |

Show `name` in the language of the app, and in `en` if it is not there. Treat every text as plain text: escape it before putting it in HTML.

### Colors

`#RRGGBB` or `#RRGGBBAA`, upper or lower case. Nothing else: no names, no `rgb()`, no short forms.

| Color | Use | In OpenRack |
|---|---|---|
| `background` | The window | `--wall` |
| `surface` | Fields and areas on the background | `--wall-2` |
| `raised` | Menus, dialogs, notices, buttons | `--panel` |
| `hover` | What is under the pointer, or selected | `--hover` |
| `text` | Main text and icons | `--ink` |
| `muted` | Secondary text | `--dim` |
| `line` | Borders and dividers | `--line` |
| `accent` | The main button, focus, switches that are on | `--accent` |
| `onAccent` | Text and icons on `accent` | `--on-accent` |

Alpha goes last, as in CSS. **WPF reads eight digits as `#AARRGGBB`**, so swap them there. `background` should have no transparency.

### `apps.openrack`

The shelf. Everything is optional, and OpenRack works out what is missing from `colors`.

| Key | What it is |
|---|---|
| `top`, `front`, `edge` | Colors of the board: its top, its front, and the line between them |
| `frontInk` | Text on the front of the board |
| `spine` | Side of a case, and a case without cover |
| `shadow` | Shadow of each case |
| `glow` | Light or shadow right under the board. It fades to nothing. Without it there is none |
| `caseRadius` | Corners of the cases, 0 to 16 pixels |
| `coverFilter` | Tints the covers. Numbers for `grayscale` (0 to 1), `contrast` (0 to 3), `sepia` (0 to 1), `hueRotate` (-360 to 360), `saturate` (0 to 4) and `brightness` (0 to 2), applied in that order |

`apps.opencapture` and `apps.openclips` have no keys yet. Each app defines its own here when it needs them.

## Checks

Check the file every time it is read, not only when it is installed. If any of this fails, skip the theme, go on with the others, and never show half a theme:

- The file is a zip of 32 MiB or less, with 32 entries or fewer.
- Every entry is `theme.json`, `images/`, or `images/<name>.<ext>`. `<name>` is 1 to 64 characters of `a-z`, `0-9`, `-` and `_`. `<ext>` is `png`, `jpg`, `jpeg` or `webp`. Compare the name exactly as it is stored: this alone rules out `..`, folders, drives and `\`.
- No entry is encrypted or a link. Each one is stored or deflated, and is 16 MiB or less once unpacked.
- `theme.json` is 64 KiB or less once unpacked. Stop reading at the limit instead of trusting the size in the zip. Accept a byte order mark at the start.
- Every rule in the tables above, including the keys of your own app.

Ignore keys that you do not know. That is how later versions add things without breaking older apps. If `format` is higher than 1, skip the theme and, when the person is installing it, say that it needs a newer version of the app.

Never unpack a theme to disk. Read `theme.json` from the zip.

## The shared folder

| System | Folder |
|---|---|
| Windows | `%APPDATA%\OpenThemes` |
| Linux | `~/.local/share/openthemes` |

- To install, check the file and copy it whole as `<id>.opentheme`. A theme with the same `id` is replaced. Create the folder if needed.
- When reading the folder, skip a file whose name is not its `id`, and read at most 200 themes.
- Write next to the final file with another name that does not end in `.opentheme`, then rename. Another app may be reading.
- An app works the same when the folder does not exist.

## Official themes

`vitrina`, `nogal`, `papel`, `arcade`, `cenote` and `cartucho` are in [`themes/`](../themes). Every app includes these six, so they are never copied to the shared folder. A file with one of these ids is skipped in the folder and refused when installing.

## One theme for all the apps

`active.json`, in the shared folder, holds the theme that the apps share:

```json
{ "format": 1, "id": "nogal" }
```

The file is also the switch, "Use the same theme in my apps":

- **The file exists:** it is on, in every app. They all use that theme. Choosing another one in any app writes the file.
- **It does not exist:** it is off. Each app uses its own theme.
- **Turning it on** writes the theme that the app is showing. **Turning it off** deletes the file.

Each app keeps its own choice in its own settings and does not change it while sharing is on. If the file is damaged, or names a theme that the app does not have, use the app's own theme and leave the file as it is.

Apps that are open must change by themselves. Watch the folder, or look at it every second or two: `active.json` and the `.opentheme` files, by date and size.

## Making one

Copy a file from [`themes/`](../themes), change its `id`, name and colors, save it as `theme.json`, and put it in a zip named `<id>.opentheme`. Keep good contrast between `text` and `background`, `text` and `raised`, and `onAccent` and `accent`.

In this repository, `node scripts/themes.mjs` packs the official themes and writes OpenRack's CSS from them.
