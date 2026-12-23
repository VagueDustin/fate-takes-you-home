# AGENTS.md

Guidance for coding agents working in this repository. CONTRIBUTING.md, docs/BUILDING.md and
docs/RUST.md are the full versions.

## What this is

Fate Takes You Home is a Windows tray app in Rust (Slint, winit, Skia) that controls a Home Assistant
instance from a panel. It builds and runs on Windows only.

It was a .NET app up to 0.6.1. That one is still under `src/` and `tests/` for reference; nothing in it
ships except the icon and the fonts, so do not add features there.

## Layout

```
crates/fate-ha/        the Home Assistant client: WebSocket, live state, finding a server
crates/fate-fake-ha/   a pretend server with an invented house, for tests and --demo
crates/fate-theme/     reading, checking and resolving theme files
crates/fate-core/      tiles, search, settings, layouts, shortcuts, updates; no window in sight
crates/fate-win/       the Win32 parts: tray, placement, hotkeys, encryption, startup, installer
crates/fate-app/       the windows (ui/*.slint) and the wiring
themes/                shipped themes + theme.schema.json
build/                 publish, release, bump and upgrade-test scripts, icon generator (FateIconGen, .NET)
installer/wix/         the MSI (WiX 5)
src/, tests/           the .NET app up to 0.6.1
```

`fate-ha`, `fate-theme` and `fate-win` never depend on each other, nor `fate-core` on Slint.

## Commands

```bash
cargo run -p fate-app -- --demo      # always --demo: without it this is the installed app, on a real house
cargo test --workspace
cargo clippy --workspace --all-targets --features fate-app/shots -- -D warnings
cargo fmt --check
cargo run -p fate-app --features shots -- --demo --shots <folder> [--theme daybreak]   # a picture of every page; read what it prints
```

```powershell
./build/publish.ps1 -SkipInstaller             # the program + portable zip
./build/publish.ps1                            # also the MSI (needs WiX 5.0.2 + pinned extensions)
./build/release.ps1 -Plan                      # what CI runs to check a version bump is releasable
```

CI (`.github/workflows/build.yml`) runs the checks above, packages the app, updates an installed 0.6.1 to it
on a clean machine, and builds the .NET app. Pictures do not show whether something can be pressed, so
run `--demo` and try a change as well.

## Conventions

- Comments explain **why**, not what.
- **British spelling** in prose and in our own identifiers (`Colour`), except where a framework or
  protocol forces otherwise.
- Tests cover logic and are named after the behaviour
  (`a_second_monitor_to_the_left_keeps_the_panel_on_it`).
- Read "Things that look wrong but are not" in docs/RUST.md before "fixing" something odd.

## Design and accessibility rules

- **No colour literals outside `crates/fate-theme/src/defaults.rs`.** Everything else uses `Theme` in
  `crates/fate-app/ui/theme.slint`.
- The accent means interactive or brand, never status; status uses the `status*` roles.
- Every control has an accessible name, can be reached by keyboard and shows a focus state.
- Every animation honours reduced motion. Body text must clear WCAG AA (the validator enforces it).

## Don't

- Commit anything from a live Home Assistant instance: real entity or room names, server addresses,
  tokens, screenshots of a real house. Use the invented house in `crates/fate-fake-ha`.
- Bump the version in `Cargo.toml` unless asked: a commit on `main` with an unreleased version **is** a release
  (CI tags and publishes it). Releases use `./build/bump-version.ps1`, which also moves the
  `CHANGELOG.md` `[Unreleased]` section on.
- Change the `UpgradeCode` GUID in `installer/wix/Package.wxs`, the `-win-x64.msi` ending, the program's name or
  its folder, ever. Every install finds its next version by them.
- Unpin the WiX extensions from the toolset version.

## Commits and PRs

Present-tense imperative subjects ("Fix the flyout margin on an auto-hidden taskbar"), one concern
per commit. The PR template asks what changed and why the obvious alternative was not it;
screenshots (fabricated data only) for anything visual.
