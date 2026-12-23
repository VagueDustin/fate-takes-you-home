<div align="center">

<img src="src/FateTakesYouHome/Assets/Icons/mark-256.png" width="104" alt="">

# Fate Takes You Home

**Your lights, scenes and automations, one click from the taskbar, so the house is ready before you are.**

A native Windows app for [Home Assistant](https://www.home-assistant.io), written in Rust.
It lives beside the clock. There is no browser inside it and nothing to install on your server.

<a href="https://github.com/VagueDustin/fate-takes-you-home/releases/latest"><img alt="Download the latest release" src="https://img.shields.io/github/v/release/VagueDustin/fate-takes-you-home?style=for-the-badge&label=Download&labelColor=16213E&color=D4AF37"></a>

<a href="https://github.com/VagueDustin/fate-takes-you-home/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/VagueDustin/fate-takes-you-home?label=release&labelColor=16213E&color=D4AF37"></a>
<a href="https://github.com/VagueDustin/fate-takes-you-home/releases/latest"><img alt="Release date" src="https://img.shields.io/github/release-date/VagueDustin/fate-takes-you-home?label=released&labelColor=16213E&color=D4AF37"></a>
<a href="https://github.com/VagueDustin/fate-takes-you-home/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/VagueDustin/fate-takes-you-home/total?label=downloads&labelColor=16213E&color=D4AF37"></a>
<a href="https://github.com/VagueDustin/fate-takes-you-home/actions/workflows/build.yml?query=branch%3Amain"><img alt="Build status on main" src="https://img.shields.io/github/actions/workflow/status/VagueDustin/fate-takes-you-home/build.yml?branch=main&label=build&labelColor=16213E"></a>
<a href="LICENSE"><img alt="Licence" src="https://img.shields.io/badge/licence-AGPL--3.0-D4AF37?labelColor=16213E"></a>
<img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-D4AF37?labelColor=16213E">
<img alt="Written in Rust" src="https://img.shields.io/badge/Rust-native-D4AF37?labelColor=16213E">

<img src="docs/images/hero.png" alt="The Home page with its tiles and rooms, and the tray panel open beside it">

</div>

Home Assistant already knows how to run your house. I wanted to reach it without opening a browser
tab, so I made this: an icon beside the clock that opens a panel with the handful of things I
actually touch, and a full window for everything else.

> **Version 1.0 is a complete rebuild.** The app used to be written in C#. If you have an older
> version, it will offer you this one, and your server, token, pins, layouts, shortcuts and themes
> stay as they are.

## What you get

<table>
<tr>
<td width="50%"><img src="docs/images/details.png" alt="A heating details sheet with its target and modes"></td>
<td width="50%"><img src="docs/images/shortcuts.png" alt="The Shortcuts page with keys for several devices"></td>
</tr>
<tr>
<td valign="top"><strong>Every control a device has.</strong> Click the dots on a tile for its sheet: colour and white
temperature, heating modes and targets, fan speed, presets, and the last day of a sensor as a graph.</td>
<td valign="top"><strong>Keys that work anywhere in Windows.</strong> Give a key to one lamp or to a whole group that acts as
one. Hold it to keep dimming. Each shortcut says in a sentence what it will do.</td>
</tr>
<tr>
<td width="50%"><img src="docs/images/arrange.png" alt="A Home page laid out with graphs, buttons, rooms and counts in different sizes"></td>
<td width="50%"><img src="docs/images/appearance.png" alt="The Appearance page with its themes"></td>
</tr>
<tr>
<td valign="top"><strong>Arrange it in place.</strong> Home and the tray panel are made of tiles, buttons, graphs, rooms and
counts. Press Arrange, then drag, resize and rename them, by mouse or by keyboard.</td>
<td valign="top"><strong>Thirteen themes and an editor.</strong> Change every colour, corner and animation with a live
preview and undo. It tells you when text would be hard to read.</td>
</tr>
</table>

Also in it:

- **Rooms that light up** on the Home page when something in them is on.
- **Search that finds things.** Type any words from a name, a room or an id, in any order.
- **It asks before the things you would regret.** Opening a locked door always asks, and you can switch
  the question on for any device.
- **A setup that does the looking.** It can find Home Assistant on your network, then shows you around
  the real pages.
- **Icons with movements of their own**, a sky that twinkles, and one setting that stills all of it.
- **Usable from the keyboard** throughout, with a name on every control for screen readers.

<div align="center">
<img src="docs/images/themes.png" alt="The Home page in six themes: FATE, Daybreak, Crimson, Nord, Rosé Pine and Cyberpunk">
</div>

<sub>Every picture here is of Fernhollow, a house I made up. You can walk around it yourself without a
server: run <code>FateTakesYouHome.exe --demo</code>.</sub>

## Get it

1. **Download** the MSI from the
   [latest release](https://github.com/VagueDustin/fate-takes-you-home/releases/latest) and run it.
   I do not sign it yet, so SmartScreen will warn you: choose *More info*, then *Run anyway*.
2. **Create a token.** In Home Assistant, open your profile, then Security, then Long-Lived Access
   Tokens. Copy it, because Home Assistant shows it only once.
3. **Follow the setup.** It asks for the address and the token, checks that they work, and offers your
   first pins.

You need 64-bit Windows 10 (1809 or later) or Windows 11, and a Home Assistant that this PC can reach.
The app can do whatever the user you made the token for can do.

| | MSI | Portable zip |
| --- | --- | --- |
| File | `FateTakesYouHome-<version>-win-x64.msi` | `FateTakesYouHome-<version>-portable-win-x64.zip` |
| Goes to | `C:\Program Files\VagueDustin Enterprises\Fate Takes You Home` | Wherever you unzip it |
| Asks for an administrator | Once per install or update | Never |
| Start menu entry | Yes | No |

### Smaller than it was

| | 0.6.1 (C#) | 1.0 (Rust) |
| --- | --- | --- |
| MSI download | 52.6 MB | 14.3 MB |
| Portable zip | 61.4 MB | 17.1 MB |
| Installed | 136 MB in 264 files | 41 MB in 3 files |

### Updates

Once a day the app asks GitHub whether there is a newer version. If there is, the About page shows
what is new and offers it. Nothing installs until you say so. It checks the installer's size and
SHA-256 before it runs it, then starts itself again. You can turn the check off in Settings.

You can also run a newer MSI over the old one. A portable copy that accepts an update becomes an
installed one, because the update is the MSI. To stay portable, replace the folder instead.

### Start with Windows, and removing it

*Start with Windows* is a switch in Settings. It is for your account only and needs no administrator.

To remove the app, turn that switch off and uninstall it from Settings, Apps in Windows. Your settings,
themes and logs stay in your profile until you delete them; [where they are](#where-things-live).

## What it can control

Tapping a tile does the obvious thing. Its sheet has the rest.

| Device | A tap | A slider on the tile | In its sheet |
| --- | --- | --- | --- |
| Lights | On or off | Brightness | Colour, white temperature |
| Switches, helpers, sirens, humidifiers, water heaters | On or off | | |
| Fans | On or off | Speed | Presets |
| Climate | On or off | | Target, mode |
| Covers and valves | Open or close | Position | Open, stop, close |
| Locks | Lock, or unlock once you have said yes | | Lock, unlock |
| Media players | On or off | Volume | Play, next, previous, mute |
| Vacuums | Start, or send home | | Start, pause, dock, locate |
| Scenes, scripts, buttons | Run | | |
| Automations | Run now, whatever its conditions say | | Enable or disable |
| Numbers and selects | | | Set the value |
| Sensors, people, cameras, updates and to-do lists | | | The state, and a graph for numbers |

Not there yet: light effects, scene transitions, script variables, cover tilt, fan oscillation and media
sources. Use Home Assistant itself for those.

## Themes

The default is **FATE**, my house style in navy and gold. Twelve more come with it: Daybreak, Light,
Crimson, Midnight, Mono, Terminal, Cyberpunk, Dracula, Nord, Gruvbox, One Dark and Rosé Pine. Make your
own in the editor, or write one by hand.

A theme is a **patch**, not a document. It declares only what it changes and inherits the rest, so
the smallest useful theme is six lines:

```json
{
  "id": "brass",
  "name": "Brass",
  "basedOn": "fate",
  "colors": { "accentDefault": "#B08D57" }
}
```

Drop that in `%APPDATA%\VagueDustin Enterprises\Fate Takes You Home\Themes\` and it appears in the
picker within a second. Edit it while the app is running and the interface repaints as you save.

Themes control colours, typography, corner radii, button style, ornament density, the window
backdrop, and every animation duration and easing curve, including how far the panel travels as
it opens and what curve it settles on. There is a full editor with live preview if you would rather
not write JSON, and a contrast checker that holds a theme to WCAG AA.

**[docs/THEMING.md](docs/THEMING.md)** is the whole reference.

## Privacy

- **It talks to your Home Assistant and to GitHub**, and to GitHub only for the daily update check, which
  you can turn off. During the setup it also asks your own network where Home Assistant is, if you press
  the button for that. No telemetry, no account, no open ports.
- **Your token is encrypted** with Windows data protection. Only your Windows account on this PC can read
  it, so a copied settings file is of no use to anybody. It is never written to the log.
- **Certificates are checked** on `https` addresses. *Accept self-signed certificates* turns that off, and
  is meant only for a network and a certificate that are yours.

[SECURITY.md](SECURITY.md) has the threat model and how to report a problem.

## Command line

| Argument | What it does |
| --- | --- |
| *(none)* | Opens the full window |
| `--panel` | Opens the tray panel. Put it on a Windows shortcut to give the panel a key. |
| `--tray` | Starts beside the clock with no window |
| `--demo` | Opens the invented house. Your own settings and your own house are not touched. |

## Where things live

| | |
| --- | --- |
| The app | `C:\Program Files\VagueDustin Enterprises\Fate Takes You Home` |
| Settings and themes | `%APPDATA%\VagueDustin Enterprises\Fate Takes You Home` |
| Logs and downloads | `%LOCALAPPDATA%\VagueDustin Enterprises\Fate Takes You Home` |
| Start with Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, only when it is on |

After an update from 0.6.1 or earlier there is also a `settings.json.before-1.0.0`. It is your settings
file as the old version left it, in case you want to go back.

## When it does not connect

The app says what is wrong in words, and
**[docs/HOME-ASSISTANT.md](docs/HOME-ASSISTANT.md#troubleshooting)** has the fixes. The usual ones are
a wrong port, a reverse proxy that does not pass WebSockets, and a token that was pasted in part.

## Building it

You need Rust 1.95 or later with the MSVC toolchain, on Windows.

```powershell
cargo run -p fate-app -- --demo      # try it in the invented house
cargo test --workspace
./build/publish.ps1                  # the MSI and the portable zip, in artifacts/
```

| | |
| --- | --- |
| [docs/RUST.md](docs/RUST.md) | How the code is put together, and the things that look wrong but are not |
| [docs/BUILDING.md](docs/BUILDING.md) | Building, packaging, releasing |
| [docs/THEMING.md](docs/THEMING.md) | Every theme option, with examples |
| [docs/HOME-ASSISTANT.md](docs/HOME-ASSISTANT.md) | How the connection works |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each release |
| [CONTRIBUTING.md](CONTRIBUTING.md) | What a good change looks like here |

The C# app this was up to 0.6.1 is still under `src/`, for reference. Nothing in it ships any more,
except the icon and the fonts.

## Licence

GNU Affero General Public License, version 3 or later. See [LICENSE](LICENSE).

The AGPL is deliberate. This is a client for a self-hosted, free-software home automation system,
and anyone who runs a modified version as a service should publish their changes.

The bundled typefaces (Inter, Cinzel and Crimson Pro) are under the SIL Open Font License 1.1 and
remain so; see [their licences](src/FateTakesYouHome/Assets/Fonts/).

---

<div align="center">
<sub>Provided by VagueDustin Enterprises™ · © 2026 Fate Takes You Home. All rights reserved.</sub>
</div>
