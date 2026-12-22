---
name: verify
description: Show Fate Takes You Home's real windows with an invented house and try a change in them. Use after any change to the app that somebody could see or click, instead of running the app itself.
---

# Try a change to Fate Takes You Home

**Do not run the app itself** (`dotnet run`, or the exe under `src`) on a machine that has it
installed. It shares the installed copy's settings and connects to the real house. The preview here
opens the same windows with the fake server from `tests/`, in a temporary user profile.

1. **Tests**, once: `dotnet test`
2. **Pictures of every page**, with the window off screen:

   ```powershell
   .claude/skills/verify/preview/run.ps1 -Shots <folder>
   ```

   Open the ones your change affects and look at them.
3. **To click something**, keep the window open. Run this in the background and wait for `READY`:

   ```powershell
   .claude/skills/verify/preview/run.ps1 -Stay
   ```

   Then drive it and take a picture:

   ```powershell
   ./build/click-element.ps1 -ProcessName FatePreview -Name 'Long Table'
   ./build/capture-window.ps1 -ProcessName FatePreview -Out <file>.png
   ```

   Each action the fake house receives is printed, for example
   `toggle light.long_table: off -> on`. Close the window when you are done.

The house is in `preview/House.cs`. Add an invented device there when a change needs one, and never
copy anything from a real house.

The preview leaves out the tray icon, the tray panel, keyboard shortcuts, starting with Windows and
updates. Name those as unchecked when a change affects them.
