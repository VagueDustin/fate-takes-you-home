---
name: verify
description: Show Fate Takes You Home's real windows with an invented house and try a change in them. Use after any change to the app that somebody could see or click, instead of running the app itself.
---

# Try a change to Fate Takes You Home

**Always run the app with `--demo`.** Without it a build is the installed app as far as Windows can tell:
it uses the real settings and connects to the real house. A demo has an invented house and keeps its
settings in a temporary folder.

1. **Tests**, once: `cargo test --workspace`
2. **Pictures of every page**, with the window off screen:

   ```bash
   FATE_SHOTS=pages cargo run -p fate-app --features shots -- --demo --shots <folder>
   ```

   Read what it prints, which includes `FAILED` for anything that does not do what it should, and look at
   the pictures your change affects. docs/RUST.md lists the other sections.
3. **To try something by hand**: `cargo run -p fate-app -- --demo`. If a demo is already open, this one only
   asks it to come forward, so choose Exit on its tray icon first.

The house is in `crates/fate-fake-ha`. Add an invented device there when a change needs one, and never copy
anything from a real house.

A demo leaves out starting with Windows and installing updates. `build/test-upgrade.ps1` covers updating
from 0.6.1, in CI only. Name anything else that went unchecked.

The .NET app under `src/`, which nobody ships any more, has a preview of its own in `preview/`
(`run.ps1 -Shots <folder>`).
