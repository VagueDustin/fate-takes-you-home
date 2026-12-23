# Building

## What you need

- **Rust 1.95 or later** with the MSVC toolchain. CI pins the exact version, because warnings fail the
  build and each new clippy finds new ones, so I raise the pin on purpose.
- **Windows 10 1809 or later.** It is made of Win32 parts and builds nowhere else.
- **WiX 5**, only if you want the MSI. It needs the .NET SDK:
  ```bash
  dotnet tool install --global wix --version 5.0.2
  wix extension add -g WixToolset.UI.wixext/5.0.2
  wix extension add -g WixToolset.Util.wixext/5.0.2
  ```
  Pin the extensions to the toolset's own version. Left unpinned they resolve to the newest
  published (WiX 7 extensions on a WiX 5 toolset), and `wix extension add` fails with
  `WIX6101: Could not find expected package root folder wixext5`.

## Day to day

```bash
cargo run -p fate-app -- --demo      # an invented house, and none of my settings
cargo test --workspace
cargo clippy --workspace --all-targets --features fate-app/shots -- -D warnings
cargo fmt --check
```

Leave `--demo` off only when you mean it: the app then uses your real settings and your real house.
[RUST.md](RUST.md) says how the code is put together and how to take pictures of every page.

## The release build

```powershell
./build/publish.ps1                    # everything below
./build/publish.ps1 -SkipInstaller     # portable only, no WiX needed
```

It needs PowerShell 7. It runs the tests, refuses to package a build that fails them, and leaves this in
`artifacts/`:

| | |
| --- | --- |
| `app/` | The program, my licence and everybody else's |
| `FateTakesYouHome-<version>-win-x64.msi` | ~14 MB |
| `FateTakesYouHome-<version>-portable-win-x64.zip` | ~17 MB |
| `FateTakesYouHome-<version>-SHA256SUMS.txt` | The sums of those two |

`THIRD-PARTY-NOTICES.txt` is written by `build/third-party-notices.ps1` from what `cargo` says the program
contains, so a new dependency needs nothing from me.

## Versioning

The version is the one in `Cargo.toml`, under `[workspace.package]`. The program is compiled with it and
looks for updates by it, and the MSI's `ProductVersion` and the release's tag are made from it.

Windows Installer compares only the first three fields of a version and rejects pre-release
suffixes, so `0.2.0-beta.1` becomes `0.2.0` in the MSI. Never ship two different builds under one
MSI version; the upgrade will not trigger.

Four names must **never** change, because every install there is finds its next version by them:

- the `UpgradeCode` GUID in `installer/wix/Package.wxs`, which makes an install an upgrade rather than a
  second entry in Installed apps;
- the end of the MSI's name, `-win-x64.msi`, which is what the app looks for in a release;
- `FateTakesYouHome.exe`, and the folder it is installed to, which is what the versions before 1.0 start
  again after an update.

## Releasing

A release is a version bump, and nothing else. There is no tag to push: when a commit reaches
`main` carrying a version in `Cargo.toml` that has never been released, CI builds, tests and packages it
as it does every commit, then publishes those same packages as a GitHub release and tags the
commit they were built from. Installed copies find it on their next daily check.

```powershell
./build/bump-version.ps1 -Part Minor    # Patch for fixes alone, Major when something stops working
```

That moves the version on in `Cargo.toml` and `Cargo.lock`, and turns the changelog's `[Unreleased]` section into the new
version's, dated, with the comparison links at the foot of the file moved on to match. Write a
sentence under the new heading saying what the release is about, commit the three files as
"Fate Takes You Home 1.1.0", and push to `main`.

A commit that leaves the version alone releases nothing, so ordinary changes land on `main` at
any pace and ship with the next bump.

Every build, pull requests included, runs `./build/release.ps1 -Plan`, which fails a bump that
could not be released cleanly, so the problem shows on the pull request and not as a failed
release after the merge:

- a version that is not a plain `major.minor.patch`, since the MSI keeps only those numbers;
- a version that is not newer than the latest release, which every install would ignore and every
  new install would be given;
- a version with no section of its own in `CHANGELOG.md`, which is where the release notes come
  from;
- a tag of that name already on a different commit.

Before it publishes, CI also installs 0.6.1 on a clean machine, updates it to the new MSI the way the app
would, and checks that the settings, the pins and the startup entry are still there
(`build/test-upgrade.ps1`, which refuses to run anywhere else).

A release must not be a draft or a pre-release, because the app passes both over. Its notes are the
changelog's, and the app shows them as the news, except for the part under "Install".

To see what a release would do without doing it:

```powershell
./build/release.ps1 -Plan -Version 1.1.0
./build/release.ps1 -Publish -Artifacts artifacts -WhatIf
```

If a release fails part way, re-running the workflow's failed jobs picks up where it stopped: the
packages are kept with the run, and a version that did get published is left alone.

## The brand mark

The icon is generated from vector geometry, not stored as a mystery binary:

```bash
dotnet run --project build/FateIconGen
```

That rewrites `src/FateTakesYouHome/Assets/Icons/`: the multi-resolution `app.ico`, PNGs for the
README and installer, and `proof-small-sizes.png`, a magnified sheet of the tray and application
icons at 16, 20, 24 and 32 pixels.

**Look at the proof sheet after changing the mark.** Small sizes are where an icon actually fails,
and they are impossible to judge at their real size.

The geometry lives in `src/Shared/FateMark.cs`, which is **linked** into both the generator and the
application rather than referenced. A project reference would be a build cycle: the application
cannot compile until the generator has produced its icon.

Generated icons are committed, so a clean clone builds without running a tool first and a change to
the mark shows up as a reviewable diff.

## Signing

The MSI and the program are unsigned, so SmartScreen warns on first run. `publish.ps1` signs both, in the
right order, when it is told which certificate to use. It needs `signtool` from the Windows SDK.

```powershell
$env:FATE_SIGN_CERTIFICATE = 'D:\keys\mine.pfx'   # or the thumbprint of one in the Windows store
$env:FATE_SIGN_PASSWORD = '<password>'            # only for a .pfx that has one
./build/publish.ps1
```

I prefer the thumbprint: a password goes to `signtool` on its command line, where other programs of
mine can read it while it runs. Set `FATE_SIGN_TIMESTAMP` to use another timestamp server.

Signing is a one-way door. A signed copy only updates to an MSI signed by the
same publisher, so once I hand out a signed release, every later one has to be signed as well. One
signed with a certificate that Windows does not trust cannot update itself at all, and neither can
one without a timestamp once its certificate has run out.

## The .NET app

What this was up to 0.6.1 is still in `src/` and `tests/`. It builds with the .NET 10 SDK (`dotnet build`,
`dotnet test`), and CI keeps doing that for as long as it is here, but nothing in it ships apart from the
icon and the fonts.
