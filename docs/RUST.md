# How it is put together

Since version 1.0 Fate Takes You Home is a native Rust program, under `crates/`. Before that it was a
.NET app, which is still under `src/` for reference and is described in
[ARCHITECTURE.md](ARCHITECTURE.md). This page is about the Rust one.

## Running it

```bash
cargo run -p fate-app -- --demo      # an invented house, nothing real is touched
cargo run -p fate-app                # the real thing: your settings, your Home Assistant
cargo test --workspace
```

You need Rust 1.95 or later with the MSVC toolchain, and Windows.

| Argument | What it does |
| --- | --- |
| `--demo` | Starts a pretend Home Assistant inside the app. Settings go in a temporary folder that is deleted on exit, and starting with Windows is switched off. |
| `--window`, `--panel`, `--tray` | What to open. With a copy already running, that copy opens it. |
| `--theme <id>` | Uses a theme for this run only. |
| `--shots <folder>` | Saves a picture of every page of the invented house and exits. Needs `--features shots`. |

`--shots` also uses the pages as somebody would, off the screen, and prints `ok` or `FAILED` for each
thing it checks, so read what it says as well as looking at the pictures. All of it takes several
minutes. `FATE_SHOTS` picks sections, and several copies can run at once with a folder each:

```bash
FATE_SHOTS=pages,layout cargo run -p fate-app --features shots -- --demo --shots <folder>
```

The sections are `pages`, `shortcuts`, `layout`, `pins`, `welcome`, `themes`, `updates`, `notices`
and `safety`. Some of them press places on a page, so a page that grows may need its numbers moved.

A demo can run beside the installed app, because it has a name of its own and keeps its settings in a
temporary folder. Without `--demo` a build is the installed app as far as Windows can tell: it uses the
same settings, startup entry and single-instance lock, and with that app already open it only asks it to
come forward. The same goes for a second demo, so choose Exit on the first one's tray icon before
looking at a change.

## Layout

| Crate | What it holds | Depends on |
| --- | --- | --- |
| `fate-ha` | The Home Assistant client and the live copy of the house | `fate-fake-ha`, in tests only |
| `fate-fake-ha` | A pretend server with an invented house, for tests and `--demo` | nothing of mine |
| `fate-theme` | Reading, checking and resolving theme files | nothing of mine |
| `fate-core` | Tiles, search, settings, layouts and shortcuts, with no window in sight | `fate-ha` |
| `fate-win` | The Win32 parts: tray icon, placement, hotkeys, encryption, startup | nothing of mine |
| `fate-app` | The windows, in [Slint](https://slint.dev), and the wiring | all of them |

`fate-theme` reads the same `themes/*.json` as the .NET app did, with a few differences listed under
"Since version 1.0" in [THEMING.md](THEMING.md). It does not draw corner
brackets, film grain, ambient motion or the acrylic and mica backdrops, and the theme editor says so
when a theme asks for one.

### How it runs

Everything the user sees lives on one thread. The connection runs on Tokio and the tray icon on a
thread of its own, and both reach the app only by leaving it a `Message`. Tiles live in one place,
the `Board`, and both windows show the same model, so a lamp cannot be on in one and off in the
other.

Three rules have one place each, and anything new has to go through it:

- **Asking first.** What needs a question is decided in `fate-core/src/caution.rs` and asked in
  `app/asking.rs`. Sending anything to a device needs an `Allowed`, and only that file can make one,
  so a new way to reach a device cannot forget to ask.
- **Unsaved work.** `is_held_by_unsaved` in `app/theme_tools.rs` stands before Exit, a close that
  quits and an update.
- **What is wrong for as long as it is wrong** goes in a strip above the pages (`app/notices.rs`).
  What has merely happened is a toast.

Slint draws with Skia on Direct3D. I tried it against the other Rust toolkits because a tray panel
needs real transparency, exact placement in physical pixels and next to no work while idle.

## Not tried by a person yet

Global hotkeys with other programs, the Windows file dialogs and a screen reader. The tests cover what
they can of each.

## Things that look wrong but are not

- **`Pressable` is a `TouchArea`.** A Slint component with children takes their size. One that held
  a TouchArea and drew nothing else was nothing across, and could not be pressed.
- **The sky steps five times a second and its falling star is animated separately.** An animation
  bound to the beat runs at the display's full rate for as long as the window is open, whether
  or not anything can be seen moving. That once cost a whole processor core.
- **What stays faded is faded in its colours, not with `opacity`.** Slint draws an element with
  `opacity` and children, a shadow included, through a layer the size of the whole window. On the
  stars and the quiet buttons of every tile that came to dozens of layers a frame, and most of the
  app's graphics memory. For a fade that ends, such as a page arriving, one layer is fine. Several at once each want a
  `clip` close around them, as an arriving tile has, because a layer is no larger than its clip.
- **`Theme.faded` makes a hidden thing solid.** Slint makes the layer for something at nothing even
  when `visible` is false, in every frame.
- **The panel is placed twice as it opens.** The first time ever there is no window to place until it
  has been shown.
- **The panel's window is hidden a moment after it has faded.** The last frame Windows keeps has to
  be an empty one, because that is what it shows for an instant the next time.
- **The panel becomes a tool window again on every opening.** winit rewrites the window's style
  whenever it shows one.
- **Trace logging is compiled out.** The WebSocket library writes whole messages at that level, and
  one of them carries the access token.
- **Each window has a question of its own.** With one between them, a dialog left open in one window
  answered for whatever the other had asked since, and could have unlocked the wrong door. Closing a
  window counts as no.
- **The keyboard is sent somewhere whenever something disappears.** Slint drops the focus along with
  an element that is hidden, and after that no key reaches the window at all, not even Esc.
- **Lists are changed in place.** A new model rebuilds every tile, and a slider being dragged lets go
  of the pointer.
- **The app starts itself again when its windows can no longer be drawn.** Windows takes the graphics
  device away when a driver updates, and the renderer cannot get it back. It gives up if that happens
  within a minute of starting.

### Asking, and unsaved work

- **Stop never asks**, even on a gate that is set to ask first. Somebody presses it when the gate is
  closing on the car.
- **A yes can do nothing.** The question holds the calls and how the devices stood. If either has
  changed by the time it is answered, nothing is sent and the app says so.
- **A tap that was asked about sends `turn_on` or `turn_off`**, where an ordinary one may send
  `toggle`. The question named a direction, so the call must too.
- **A slider on such a device asks when it is let go of**, or the dialog would open under the pointer.
- **Such a slider keeps its question through a wobble.** Moving by less than a step after it has
  settled is not a new value, and nothing would settle a second time to ask again.
- **Buttons pressed while a question is open wait for it**, and each gets a question of its own.
  Whatever needs none goes past them. Closing the window gives up on the rest.
- **A paused player counts as on when it is pressed**, though it is not drawn as on. Home Assistant's
  own toggle turns it off.
- **All lights off does not ask**, even about a light that is set to ask first.
- **Ask first is kept in two places**: on the pin, where the versions before 1.0 read it, and in `askFirst` for
  devices without one. Go through `AppSettings::asks_first`, never the fields.
- **Hiding to the tray does not ask about an unsaved arrangement.** It is still there when the window
  comes back. Windows shutting down never asks, because it does not wait.

### Shortcuts

- **The recorder takes its keys before Slint sees them.** Slint does not say which physical key it
  was, and would act on Tab, Enter or Esc itself.
- **Every hotkey is let go while a box is recording.** Windows would run the shortcut instead of
  letting the box hear it. Losing the window's focus ends a recording for the same reason.
- **`DeviceShortcut::plan` never unlocks anything.** Unlocking goes through the same question as a
  tile.
- **A timer runs only while another program holds one of my combinations**, and tries
  again. It redraws the rows and never the editor, which may be in use.

### Arranging

- **The standard layout is saved as nothing at all.** That is what lets it go on following the pins.
- **Home shows 4, 6 or 12 columns, but arranging is always on the saved 6.** The others are worked out
  for drawing and never saved. Six begin at 594 pixels, where a tile two columns wide has room for its
  slider.
- **A widget pressed with the pointer takes the keyboard on one pixel.** Slint scrolls whatever has the
  focus into view, and with the whole widget as the target the page moved under the pointer and the
  press became a drag.
- **Every change goes through `App::edit`**, which first takes in the name being typed and lets go of
  whatever is in hand. A drag kept over a change hands out places by the old list.
- **Any mouse button going up ends a drag.** Slint stops following the pointer when any of them is
  released, so the left one would never be heard of again.
- **Rows of pins never change places in their model.** Each has a `slot`, which is where it is drawn.
  Moving the rows would build them again under the hand that is dragging one.
- **Pins can be put in order in two places.** Settings is the only one once the panel has widgets of
  its own, and the only place to be rid of a pin whose device has gone.
- **Unpinning by pointer leaves a gap under the list and sends the keyboard to the window.** A list
  that gets shorter, or a focus that is scrolled into view, would put another pin under a pointer
  about to press again.

### Themes

- **Customising a shipped theme makes no file until it is saved.**
- **The sky does not follow a colour while it is dragged.** Painting it takes many frames, so it waits
  for a pause.
- **The picker keeps the hue itself.** Grey has none, so a trip through it would lose it.
- **Sizes stop at limits the .NET app did not have.** A theme with 700 pixel text covered the window and
  was still in use after a restart.
- **A see-through surface is measured over the page, and by the C# validator over black.** Over black,
  readable text on a pale card was called hard to read.
- **Saving may leave a `.bak` beside a theme**, when the file had comments or keys that writing it
  again would lose.
- **A slider says it was let go of when the key comes up**, so that a held arrow is one step to undo.
  Whatever sends values to a device must use `moved`.
- **Never wait for the Recycle Bin from the window's own thread.** Windows may ask a question in front
  of that window. In a demo a deleted theme goes outright.

### The network, updates and the installer

- **A stored token is only sent to the address it was saved with**: same scheme, host and port.
  Anything on a network can greet like a Home Assistant. A new address without a token is refused, and
  the old token stays until a new one is saved.
- **A pasted token stays in its field, masked, until it has worked**, so that a mistyped address can be
  put right without pasting it again.
- **Announced addresses are taken apart and put together again**, or a row could show
  `homeassistant.local` and lead somewhere else.
- **A found server may be listed although it did not answer.** It may only be slow, so it comes last.
- **The strip about the connection waits five seconds.** Every attempt passes through the same states,
  and a strip that followed them would blink. A rejected token does not wait.
- **The pages take no press for a moment after a strip comes or goes.** The page has just moved under
  the pointer, and the press would switch another device.
- **The version is not remembered while the settings file has a problem.** Saving ends the warning, and
  at that point nobody has seen it.
- **The app takes the token out of the server's own error messages.** Whatever answers has just been
  sent it, and could repeat it.
- **`Field` sets `accessible-value` itself.** Slint's own value for a password field is the password.
- **The folders, the startup entry, the mutex and the program's name are the .NET app's.** An update from
  0.6.1 runs the MSI and then starts `FateTakesYouHome.exe` in the usual folder. Everything it finds there
  has to be where it was, and the two versions must not be able to run side by side.
- **The settings are copied once, to `settings.json.before-1.0.0`.** This version saves things that 0.6.1
  does not know, and 0.6.1 drops what it does not know.
- **The installer's file is held by two processes.** The app copies its handle into `msiexec` before it
  quits, because Windows may wait minutes for permission.
- **A release whose MSI has no SHA-256 from GitHub is not offered**, because it could not be checked.
- **A signed copy never takes an unsigned installer.** An unsigned copy does. One whose own signature
  Windows does not accept takes no update at all.
- **Slint is used under GPL-3.0**, which is what the notices say.
