# Changelog

Notable changes to Fate Takes You Home. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses
[semantic versioning](https://semver.org/).

## [Unreleased]

## [1.1.0] (2026-12-23)

Long names are readable, tiles come in three sizes, and the window asks far less of the graphics
card and the processor.

### Added

- **Tile size on the Everything page.** Small, medium or large, for homes with long names.

### Changed

- **Less than half the graphics memory when the window opens**, and noticeably less after a look
  through every page.
- **About half the processor use while the window sits open.**

### Fixed

- **Long names can be read in full on tiles**, on the Everything page and in the tray panel. They take
  as many lines as there is room for, and slide up to show the rest when pointed at or reached with
  the keyboard. The title of the details sheet wraps too. On Home, a widget that is very small or
  more than one row tall still shortens a long name.

## [1.0.0] (2026-12-23)

Version one. I rebuilt the whole app as a native Rust program: a smaller download, a quicker
start, and every page redrawn. It updates an existing install in place and keeps your server, token,
pins, layouts, shortcuts and themes. The settings file from before is also kept beside the new one,
as `settings.json.before-1.0.0`.

### Added

- **A details sheet for every device.** Colour, white temperature, modes, fan speed, targets, and the
  last day of a sensor as a graph.
- **Rooms on the Home page**, lit when something in them is on.
- **Ask before running for any device**, pinned or not. It holds for its tile, its sheet, its sliders
  and its shortcuts, and the question names what will be sent.
- **A guided setup** that can look for Home Assistant on your network, and a tour of the real pages.
- **Undo in the theme editor**, with a live preview and advice on what is hard to read.
- **Back and forward**, with Alt and the arrow keys or the side buttons of a mouse.

### Changed

- **Every page is redrawn** with one set of controls, and the icons have new movements of their own.
- **Home and the tray panel are arranged in place.** Arrange turns the page itself into the editor, by
  mouse or by keyboard.
- **Search matches every word** you type, anywhere in a name, a room or an id, with the best match
  first.
- **A shortcut for a single door may unlock it**, and always asks first.
- **Updates are checked more strictly**: the installer's size and SHA-256, and its signature once
  there is one.

### Removed

- **Corner brackets, film grain, ambient motion and the acrylic and mica backdrops.** A theme that
  asks for them still loads, and is drawn without them. The theme editor says so.

## [0.6.1] (2026-11-12)

A security update for the runtime the app carries. Nothing about how it looks or behaves is meant
to change.

### Security

- **The .NET runtime inside the app moves to 10.0.15.** It carries the security fixes Microsoft
  published for .NET 10 after 0.6.0 was built, which bundled an older 10.0 runtime.

## [0.6.0] (2026-10-18)

The make-it-fit release. Layout widgets can be renamed and resized without hunting for the
corner, the home screen loses its fixed headline unless you want it, the app has a new icon and
animated glyphs, and each update now links its release notes.

### Added

- **Rename widgets in the layout editor.** Tiles, buttons and graphs have their name in an edit
  box on their card, so a long entity name can become a short one that fits a small button.
  Clear the box to go back to the entity's own name.
- **Release notes in the app.** The update banner has a What's new button for the version on
  offer, and Settings and Help open the notes for every release.

### Changed

- **A new icon and redrawn glyphs.** The mark is now a keystoned arch with a guiding star, in the
  tray, the taskbar and the installer. The navigation and device icons are redrawn on one shared
  frame, draw themselves in when their page opens or their device comes on, and lift on hover.
  Reduced motion switches the movement off.
- **The home screen's headline is now optional, and off by default.** The "lights still
  burning" line, its counts and the Turn off all lights button can be switched back on from the
  Layout page; all of them are also widgets a layout can place.

### Fixed

- The resize corner on a layout card was only as big as the two lines drawn in it. The whole
  corner now grabs.

## [0.5.0] (2026-10-18)

The runtime release. The app now carries .NET 10 instead of .NET 8, so the runtime inside it keeps
getting security fixes after .NET 8's support ends next month. Nothing about how it looks or
behaves is meant to change.

### Changed

- Runs on .NET 10, which stays supported until 2028. .NET 8, which earlier versions bundled, stops
  getting security fixes on 2026-11-10.

## [0.4.1] (2026-10-18)

A release of fixes from a review of the whole app. Saved layouts follow the house again, a
settings file that cannot be read is kept instead of being replaced, the tray icon survives
Explorer restarting, Install and restart starts the app again, and a Home Assistant restart no
longer leaves tiles stuck on Unavailable. Tapping an automation now runs it instead of switching
it off.

### Fixed

- **A settings file that cannot be read is no longer replaced with defaults.** When something
  such as a virus scanner was holding the file as the app started, the app started from defaults
  and then saved them over the real file, losing the server, token, pins and layouts. It now tries
  again for a moment, and if the file still cannot be read it is left alone and the app says so.
  Changes made before the next start are not saved.
- A hand-edited settings file with a null pin, font choice or shortcut list no longer stops the
  app from starting.
- **The tray icon comes back after Explorer restarts.** It used to stay gone until the app was
  restarted. An icon that could not be added at sign-in, before the notification area was ready,
  now appears once it is.
- **Install and restart restarts.** The update installed, but the app stayed closed until it was
  started by hand. It now starts again when the installer finishes, and if the installer is
  cancelled at the Windows permission prompt, the version already installed starts again instead.
- **Layout tiles follow the house again.** Once a layout was saved, its tiles and one-action
  buttons kept whatever state they had when the page was built, so a lock could read Locked while
  the door stood unlocked. They now change as the devices do, disappear when Home Assistant
  removes the entity, and come back when it returns, as it does after an integration reload.
- A tile switched on that did not respond no longer stays showing On. Its guess gives way to the
  first real state from Home Assistant.
- A tile that finished a slow action no longer stays greyed out until something else changes.
- A brightness or volume slider no longer jumps back while you drag it, or sends the old value
  when you let go.
- **Tiles could stay Unavailable after Home Assistant restarted.** After every connect the app read
  the states, then the registries, then wrote the states it had read first over anything that had
  changed meanwhile, and straight after a restart is exactly when entities come up. The states are
  now applied as soon as they arrive, and a newer change is never replaced by an older snapshot.
- **A service call Home Assistant never answered waited forever.** Only the handshake and the
  keepalive had a timeout; a tile pressed while an integration hung stayed busy for as long as the
  connection lasted. Every command now gives up after the command timeout.
- **Reconnects stayed slow after one long outage.** The retry delay only went back to its two
  seconds when a connection closed cleanly, which a dropped one never does, so after a slow
  restart every later blip waited up to two minutes. It now resets once a connection is subscribed
  and receiving changes.
- **Tapping an automation switched it off.** The tile sent a toggle, which disables an automation,
  instead of running it as the README says. A tap now triggers it, skipping its conditions.

## [0.4.0] (2026-09-30)

The keyboard release. System-wide keys can now switch, dim, pause and mute the devices you choose,
singly or as a group, and all of them live on a new Shortcuts page. The layout editor makes room
for a dropped card instead of sending it home. Both are Coriantamer's work, from #8.

### Added

- **Device shortcuts.** System-wide keys that act on the devices you choose: toggle, on, off,
  brightness up, down or to a level, play/pause, pause, next, previous, volume and mute. Several
  devices on one key act as one, so a toggle turns them all off if any are on and all on
  otherwise, instead of leaving a half-lit room half lit with the halves swapped. Brightness
  steps are sent as steps, so Home Assistant does the arithmetic against the real value. An
  action skips the devices it does not fit, and the editor says which. A shortcut can lock a
  door but never unlock one.
- **Names for device shortcuts.** Call a group "Office printers" and that is how the app refers to
  it, clash warnings included. Left unnamed, a shortcut is described by what it does.
- **A Shortcuts page.** Every system-wide key now lives on one page of its own: the app's four
  above, device shortcuts below. A combination can only belong to one of them, and a clash is
  easier to read with both lists in view.
- **A shortcut that cannot do its job says so.** Pressed while the connection is down, or refused
  by Home Assistant, a device shortcut, the all-lights-off key or the default action shows a quiet
  notification from the tray icon saying what went wrong, instead of looking exactly like a key
  that was never pressed. Pressing it again straight away does not stack up another.
- **Hold a brightness or volume shortcut and it keeps going,** the way a dimmer or a volume key
  does. It starts repeating after the same delay Windows uses for a held letter, then steps four
  times a second: slow enough to let go where you meant to, and a step is never sent while the
  last is still on its way, so nothing carries on after you let go.

### Changed

- The app's own shortcuts moved from Appearance to the new Shortcuts page.
- **Scrollbars sit beside the page instead of over it.** Laid over the content, the bar covered
  whatever was at the right edge, from a layout card's close button to right-aligned text.
- **The Layout page rearranges around what you drag.** Dropping a card onto another used to send
  it back where it came from, and the standard layout is full, so almost nothing could move. Now a
  card dropped on one of the same size swaps with it, and anything else in the way moves down,
  with the gaps closing up behind. The other cards slide aside while you drag, so the result is
  visible before you let go, and dragging back puts them all where they were.
- **Dragging feels like picking a card up.** It lifts above the others and follows the pointer
  instead of jumping from cell to cell, within the range it could land in, so a full-width card
  slides only up and down. An outline shows where it will land, and on release it glides into
  place. The editor scrolls when a card is dragged near its top or bottom edge. A click on a card
  no longer counts as a drag. Reduced motion turns the sliding off, as it does everywhere else.
- Two shortcuts in the app that share a combination are now reported as a clash that names the
  other one, rather than as "in use by another application".
- **Releases publish themselves.** Moving the version on is the whole of a release: when a commit
  on main carries a version that has not been released, CI builds, tests and publishes it, and
  installs are offered it within a day. Nothing is tagged by hand any more, so a tag can no longer
  disagree with the version inside the installer, and a bump that could not be released cleanly
  fails on its pull request instead of after the merge.

### Fixed

- **The connection could hang showing Connected.** A drop between signing in to Home Assistant and
  its reply to the state subscription left the app waiting for that reply forever, with nothing
  watching the socket yet. The status said Connected and no change ever arrived again until a
  restart. The subscription is now raced against the socket, so a dead connection reconnects.
- **Keepalive loops piled up across reconnects.** The ping loop ran for the life of the app rather
  than of its connection, so each reconnect added another, pinging the new socket, until one failed
  with nobody listening: the "stopped answering keepalive pings" unobserved exceptions in the log.
- **Animations could stop app-wide.** An animation interrupted part way (a hover left early, a
  card moved mid-glide) never gave back its place in the tier's concurrent-animation budget. After a
  handful, every animation ran instantly until the theme was changed.
- **Hotkeys blinked out while editing.** Every change re-registered every system-wide shortcut,
  once per keystroke while naming one, long enough to lose a press. Only what changed is touched
  now.
- **A blocked update install said it was ready.** When Windows would not start the downloaded
  installer, the error escaped unhandled and the update kept offering an install that could not
  happen. It now says so, and where the file is.
- **The Layout page's explanation ran under its buttons.** At most window widths, "pull the corner
  to resize" sat hidden behind Save layout. The text now wraps before the buttons.
- **A scene or button nobody had used yet could not be pressed.** Home Assistant reports when a
  scene or button last fired, so one that never has reads "unknown", and the app took that to
  mean unavailable: the tile showed Unknown, would not respond, and was hidden along with the
  unavailable entities. It now works like any other.
- **Recording a shortcut the app already used ran it instead.** Windows hands a registered
  combination straight to its owner, so the shortcut box never saw it pressed. The app now lets go
  of its own shortcuts while a box is recording, and takes them back after.
- **One unrecognised value in the settings file cost every other setting.** A tray click action,
  grouping or widget kind this version does not know, whether mistyped by hand or written by a
  newer version, made the whole file unreadable, and so did a `null` in its place. An unreadable
  file is copied to `settings.json.invalid` and the app starts over from defaults, so the server,
  the token, every pin and both layouts were gone until it was mended by hand. Now only that value
  is repaired: an unknown double- or middle-click action goes back to its default, an unknown
  grouping to By room, and a widget of an unknown kind is left out of its layout, since there is
  nothing to draw it as.
- **Running another copy of the app could stop the installed one starting with Windows.** The
  startup check meant to repair an entry whose executable had moved rewrote it whenever it named
  a different copy, whether or not that copy still existed, so a debug build or a portable copy
  run while the installed app was closed took the entry for itself. The entry is now repaired
  only when the executable it names is gone. To move it to another copy on purpose, turn
  *Start with Windows* off and on again from that copy.

## [0.3.2] (2026-09-17)

Housekeeping. One library inside the application moved; everything else is the repository
learning to watch itself now that anyone can read it.

### Added

- **The paperwork a public project needs**: a code of conduct, issue forms that ask for the
  version and Windows build up front, and a pull request template that asks for the reasoning a
  diff cannot carry. Both issue forms lead with the rule this repository already lived by:
  nothing captured against a live Home Assistant instance.
- **Dependabot watches the actions and the packages.** Updates wait out a cooldown before they are
  offered (three days for a patch, three weeks for a major), so a release published an hour ago
  is somebody else's problem first. Security updates ignore the cooldown by design. The actions
  arrive as one pull request rather than four, and so do security fixes when several land at once.

### Changed

- **CommunityToolkit.Mvvm 8.3.2 → 8.4.2.** The only dependency here that ships inside the
  installer, and the reason this is a release rather than a quiet push.
- The test stack moved with it: xunit 2.9.3, `Microsoft.NET.Test.Sdk` 18.10.0 and
  `xunit.runner.visualstudio` 4.0.0. All 227 tests were confirmed to still be *collected*, not
  merely green: a test runner crossing a major can report success having run nothing.
- Every source file carries a copyright line and `SPDX-License-Identifier: AGPL-3.0-or-later`.
  The licence was already stated in `LICENSE`, the README and the app itself; this states it on
  the files too, which is what matters once one of them is read outside the repository it came
  from.

### Fixed

- **`global.json` asked for an SDK version that does not exist.** `8.0.0` is a runtime version; no
  .NET SDK is numbered that, and once `rollForward` is set a full SDK version is required. The
  build survived only because both jobs pass `dotnet-version` explicitly and never had to read the
  file; everything that did read it failed. Now `8.0.100`, which with `latestFeature` means what
  it always meant: any 8.0 SDK will do.
- **The dependency graph held direct references only.** GitHub's dependency submission restores on
  Linux, and every project here targets `net8.0-windows`, so it stopped at `NETSDK1100` having
  recorded nothing, first behind the `global.json` error, then on its own. Since security alerts
  are computed from that graph, an advisory against anything pulled in indirectly could not have
  raised one. `EnableWindowsTargeting` lets the restore complete; the graph went from the seven
  declared packages to thirty-two. The property is never read on Windows, so the shipped build is
  unchanged.

## [0.3.1] (2026-08-24)

A repair release. The connection could refuse its own first command against a real server, and
the build could not package a release at all.

### Added

- **Tagging a version publishes it.** Pushing `v*` now builds, tests, packages and creates the
  GitHub release, attaching the MSI and the portable zip the packaging job just produced, so a
  release carries exactly what was tested rather than a rebuild that could differ. The notes come
  from this file's section for that version.
- `build/publish.ps1` checks the WiX extensions against the toolset's own major version before
  building the installer, and names the fix. Left to itself the mismatch surfaces as `WIX6101`,
  which identifies neither the offending extension nor what to do about it.

### Changed

- The fake Home Assistant server in the tests now enforces the real server's monotonic-id rule, so
  a client that lets two sends race fails the suite instead of only failing against a real house.
- The workflow's actions moved off the deprecated Node 20 runtime: `checkout@v7`,
  `setup-dotnet@v6`, `upload-artifact@v7`.

### Fixed

- **Test connection could fail against a real server with "Identifier values have to increase".**
  Home Assistant refuses any frame whose id is not greater than the last it saw on the connection.
  The id was allocated outside the send lock, so two overlapping commands could take 1 and 2, swap
  places waiting for the lock, and put 2 on the wire first; the server then refused the lower id
  with `id_reuse`. The id is now taken inside the lock, which is the only place the number and the
  write can be made a single step. Reported by a first run on a fresh install, where *Test
  connection* raced the initial `subscribe_events`.
- **The build's packaging job could not install the WiX toolset.** `wix extension add` without a
  version resolves to the newest published extension (WiX 7 against our pinned WiX 5 toolset),
  which fails with `WIX6101: Could not find expected package root folder wixext5`. The workflow and
  [docs/BUILDING.md](docs/BUILDING.md) now pin the extensions to the toolset's own version.

## [0.3.0] (2026-08-24)

The make-it-yours release: the app updates itself, both surfaces became arrangeable widget grids,
the theme set tripled behind a picker that shows every theme in its own colours, and the sky
finally moves.

### Added

- **Auto-update from GitHub releases.** Once a day (and on demand from Settings → Updates) the app
  asks the public releases API whether a newer version exists. If one does, a gold banner offers
  "Install and restart": download, integrity check against the release's stated size, and a
  hand-off to msiexec. Nothing ever installs without the click, and the check can be turned off.
- **A layout editor** (the new Layout page): arrange the home screen and the tray panel like a
  phone launcher: drag to move, pull the corner grip to resize, snap to a fluid grid. Widgets:
  entity tiles, one-action buttons, the rooms grid, the activity counts, and **history graphs** of
  any numeric sensor (recorder history over the WebSocket API, refreshed every ten minutes).
  Layouts live in settings as plain JSON; "Back to standard" forgets them.
- **Nine new built-in themes**: Light, Crimson, Terminal (green phosphor, hard corners, mono
  everything), Cyberpunk (violet dark, hot neon), Dracula, Nord, Gruvbox, One Dark and Rosé Pine,
  joining FATE, Daybreak, Midnight and Mono. Thirteen in the box; FATE Ceremonial and FATE Charted
  retired from the presets (the tier system remains for custom themes).
- **The theme picker shows the themes.** Each is a card sketching itself in its own surface, text
  and accent colours, with the applied one carrying a check in its own accent. Chosen by eye now,
  not by name.
- **Fonts, yours across every theme**: display, body and mono pickers on the Appearance page,
  offering the bundled faces and everything installed on the machine.
- **System-wide keyboard shortcuts**, recorded by pressing them: open the panel, open the window,
  all lights off, run the default pin. Registered through RegisterHotKey, so a combination another
  app owns is reported as taken instead of silently dead.
- **The sky moves.** A dozen stars twinkle over the static field, and every half minute or so one
  falls. Storyboard-driven, a handful of elements, honours reduced-motion and the theme's motion
  switch, and stops entirely while the window is hidden.
- **Back and forward, everywhere.** The mouse's back/forward buttons, Alt+Left/Right, and a back
  button in the title bar all walk the page history, including the room-click filter, which used
  to be a dead end. The search box also grew an inline clear button.

### Changed

- **The installer wears the house style**: navy starfield, the gold arch and wordmark on the
  welcome and finish pages, a branded banner on the rest, drawn at build time from the same
  palette constants as the app.
- The window adapts to its size: the pinned grid runs one, two or three columns by available
  width, and below 980px the navigation rail collapses to icons.

### Fixed

- **The installer launched the app before Finish was clicked.** The launch action was scheduled
  after InstallFinalize, which runs while the exit dialog is still on screen, and unticking the
  checkbox did nothing because the sequence had already read it. The launch now fires from the
  Finish button itself, as the non-elevated user, with the path properly quoted.
- **Midnight's tray panel wore a dark box.** The acrylic blur is applied by an accent policy that
  paints the entire window rectangle, including the transparent 28px shadow frame around the
  panel. In acrylic mode the frame now collapses to nothing, the WPF drop shadow retires, and DWM
  rounds the actual window to match the panel.
- **Clicking away did not always dismiss the panel.** Dismissal hung off window deactivation, and
  clicking the bare desktop or taskbar activates nothing, so after a quick reopen the panel held the
  foreground and nothing short of the tray icon would close it. A low-level mouse hook now watches
  for any press outside the panel (and outside the tray icon, whose click has its own meaning)
  while it is open (the same mechanism the shell's own flyouts use) and exists only while the
  panel is visible.

## [0.2.0] (2026-08-23)

The cohesion release. The 0.1 window was a grid of nested grey boxes that happened to sit on a
starfield; this one is a single night sky with panels floating on it, and everything from the
caption buttons to the pin control was redrawn to match. Several silent-failure paths found on a
real install now speak up instead.

### Added

- **Rooms on the dashboard.** Every area that has lights, lit rooms first, each saying how many
  are on; the honest ones say "Dark". Clicking a room opens Everything filtered to that room.
- **A quick-action footer in the tray panel**: "All lights off", with the result reported in
  place. The panel also gained the same starfield backdrop as the full window.
- **A live log viewer** under Settings → Files and diagnostics, fed from the in-memory tail, with
  a copy button. It keeps working even when the log file itself cannot be written (which is
  exactly when it is needed) and says plainly whether entries are reaching disk.
- **A visible warning when settings cannot be saved.** A failing settings write previously logged
  one line and otherwise let every pin, theme choice and switch flip vanish on exit. It is now a
  banner in the window, with a retry button, and it withdraws itself when writes land again.
- **Colour swatches in the theme picker.** Each theme's own surface, overlay, accent and text
  colours appear under its name, and the applied theme carries a gold check, so choosing no longer
  requires trying each one.

### Changed

- **The window is one surface.** Page panels are now a translucent wash over the backdrop instead
  of opaque slabs, the navigation rail sits directly on the sky with the connection status at its
  foot, the centred title-bar status line is gone, and the caption buttons are frameless with the
  conventional red close hover (drawn in the theme's danger colour).
- **Entity rows were redrawn.** The black square icon tiles became engraved circular wells; a lit
  entity's well fills, gilds and glows. Momentary entities (scenes, scripts, buttons) show a
  chevron run cue instead of an inert dot, and it answers hover in gold. The pin control in the
  browser is a quiet circular toggle instead of a boxed button.
- **Group headings in the browser** carry their count beside the name with a rule running to the
  edge, instead of a stray number under the scrollbar.
- **Words instead of enum names.** The tray-action dropdowns say "Open the full window" and "Run
  the default pin" rather than `OpenMainWindow` and `RunDefaultAction`; grouping says "By room".
  Pin rename boxes show the server's name as a watermark so an empty box still says what it is.
- "Turn off all lights" on the dashboard is styled as the page's primary action.
- The welcome page's mark is drawn without its dark plate, on its halo alone.

### Fixed

- **Relaunching the app while it was running did nothing.** The single-instance activation
  listener was a message-only window, and Windows does not deliver `HWND_BROADCAST` messages to
  message-only windows, so the "wake the running copy" message was shouted into a void. The
  listener is now a hidden ordinary window; a second launch reliably opens the full window, and
  `--panel` opens the tray panel.
- **A plain launch now always opens the window.** Previously an onboarded user double-clicking
  the executable got a tray icon and nothing else, which read as the app failing to start.
- **The welcome page no longer reappears for configured installs.** A working connection now
  counts as onboarding complete; the four-step quickstart tracked this correctly but the welcome
  gate never learned.
- **Zero theme files loading is no longer silent.** One real install came up at sign-in painting
  the compiled fallback while claiming to be FATE, with nothing in the log. The condition is now
  logged as a warning, retried after five seconds, and the fallback baseline itself resolves to
  the true FATE values either way.
- The theme detail pane no longer shows an empty "Based on" row for root themes.

## [0.1.1] (2026-08-23)

Fixes from the first real install, against a large Home Assistant instance.

### Fixed

- **The tray panel opened and closed again immediately.** Windows only grants foreground rights to
  a process that received the last input event, and when you click a tray icon that process is
  Explorer. `SetForegroundWindow` was therefore refused, the panel appeared unfocused, and WPF
  raised `Deactivated`, which the panel treated as a click elsewhere and dismissed itself. It now
  takes the foreground through the documented `AttachThreadInput` route and disregards a
  deactivation for 450 ms after opening, re-asserting the foreground instead of hiding. A repeated
  tray notification is also coalesced, since some shells deliver two for one click.
- **The entity browser realised every row.** `ScrollViewer`'s content presenter defaults
  `CanContentScroll` to false whatever the `ScrollViewer` says, and the custom template neither
  bound it nor named the presenter `PART_ScrollContentPresenter`. Pixel scrolling silently disables
  virtualisation, so a correctly configured `VirtualizingStackPanel` above it was still building
  all 253 visible rows, and roughly 700 with diagnostics shown. Now 7 of 253 are realised, and
  working set dropped from 317 MB to 214 MB.
- **The nested items controls could not virtualise at all.** The browser was a list of groups each
  containing a list of entities; WPF cannot virtualise that shape. It is now one flat list of
  interleaved headers and rows with recycling.
- **State events starved the render loop.** They were queued at `DispatcherPriority.DataBind`,
  which is *higher* than `Render`, so a burst from a busy server froze the window until it cleared.
  Now `Background`.
- **The dashboard rescanned every entity six times per state event**, each scan over a freshly
  allocated snapshot. One pass, no allocation, debounced, and the counts only rebuild when a number
  actually moves.
- **Pinned tiles stretched to half the window.** A `ScrollViewer` arranges content to at least the
  viewport height and `UniformGrid` divides whatever height it is given among its rows.
- **A declared tier no longer inherits an ancestor's ornament switches.** The light Daybreak theme,
  tier utility, was rendering a star field because its FATE parent enabled one explicitly.
  Declaring a tier now resets the switches; a theme's own choices still win.
- `TrackedTextBlock` formatted every glyph twice per layout pass. The run is now built once and
  cached.
- The window background and film grain brushes are rasterised once rather than re-rendered per
  paint.

### Changed

- **The interface follows the FATE reference product much more closely.** A rendered star field
  with constellations behind the full window; section labels in gold rather than grey; a
  gold-outlined pill for the selected navigation item; a distinct gold-outlined primary button; a
  real halo behind the mark; a larger, widely tracked Cinzel wordmark.
- FATE drops corner brackets and film grain: redundant once there is a star field, and fussy
  beside it. `FATE Charted` is a new theme for anyone who wants the full bracketed tier look.
- New `starfield` ornament switch, on by default at the ceremonial and charted tiers.
- The entity browser logs how many rows it realised when verbose logging is on, so losing
  virtualisation again would be visible rather than merely slow.

## [0.1.0] (2026-08-23)

First release.

### Added

**The tray panel**

- A notification-area icon that opens a panel anchored to itself, sized to its contents.
- Placement handles all four taskbar edges, auto-hide, multiple monitors and mixed DPI.
- The panel slides out of the taskbar edge, growing from the corner nearest the icon, on a
  theme-defined cubic-Bézier curve.
- Single click opens the panel. Double click and middle click are configurable.
- A `--panel` argument that works whether or not the app is already running, so a desktop shortcut
  can carry a hotkey.

**Home Assistant**

- Native WebSocket client: authentication, live `state_changed` subscription, exponential-backoff
  reconnection, application-level keepalive. No server-side component of any kind.
- Reads the area, floor, device and entity registries, so entities group by room the way they do in
  Home Assistant's own interface.
- Controls for lights (brightness, colour temperature, RGB, effects), switches, scenes, scripts,
  automations, covers, valves, climate, fans, locks, media players, vacuums, numbers, selects, text,
  buttons, sirens, humidifiers and water heaters. Read-only tiles for sensors, binary sensors,
  people and device trackers.
- Optimistic toggles and debounced sliders, so the interface responds to the click rather than to
  the network.
- Access token encrypted with Windows data protection.

**The full window**

- Dashboard with pinned entities and an account of what is currently on.
- Entity browser with search across name, entity id and area, grouped by area, floor or domain.
- Settings for connection, startup, tray gestures, pin order and diagnostics.
- Connection test reporting the server version, the account and the entity count.
- Quickstart that tracks which steps are genuinely done, and a guided tour with spotlight coach
  marks that walks across pages.

**Theming**

- A full theme SDK. Themes are JSON patches that declare only what they change and inherit the
  rest, with `basedOn` inheritance, cycle detection and a published JSON Schema.
- Control over colours, typography, shape, motion, ornament density, button style and window
  backdrop, including animation durations, travel distance and easing curves.
- Hot reload: edit a theme file while the app runs and the interface repaints as you save.
- An in-app editor with live preview across the whole application, plus import and export.
- A validator enforcing WCAG AA contrast and the house rule that the accent means "interactive".
- Six themes: FATE, FATE Ceremonial, FATE Utility, Midnight, Daybreak and Mono.

**Testing**

- 186 tests, including a fake Home Assistant WebSocket server that the real client is driven
  against, covering the handshake ordering, a rejected token being terminal, event delivery,
  reconnection after a dropped socket, keepalive, and reply-to-command matching under concurrency.

**Packaging**

- Self-contained build; no .NET runtime prerequisite.
- MSI installing to `C:\Program Files\VagueDustin Enterprises\Fate Takes You Home`, with upgrade
  handling, downgrade protection, and Start Menu shortcuts for both the window and the panel.
- Portable zip that shares its configuration with an installed copy.
- Per-user autostart needing no elevation, repaired automatically if the executable moves.

### Known limitations

- **x64 only.** There is no ARM64 build yet.
- **Unsigned.** SmartScreen will warn on first run until the binaries are code-signed.
- **`mica` backdrop applies to the full window only.** The tray panel is a layered window so the
  app can composite and animate it, and the DWM backdrop cannot draw behind one. Use `acrylic`
  there.
- **No variable font support**, because WPF has none. The bundled faces are static instances.
- Themes change how things look, not what is there. There is no plugin surface for new controls.

[Unreleased]: https://github.com/VagueDustin/fate-takes-you-home/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/VagueDustin/fate-takes-you-home/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.6.1...v1.0.0
[0.6.1]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/VagueDustin/fate-takes-you-home/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/VagueDustin/fate-takes-you-home/releases/tag/v0.3.0
