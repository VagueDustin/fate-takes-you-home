<#
.SYNOPSIS
    Writes the licences of everything that is compiled into the Rust edition to one text file.

.DESCRIPTION
    Asks cargo what fate-app is made of on 64-bit Windows, and reads the licence files each crate
    was published with. A text that several crates share is written once, under all their names.

    Skia is C++ and comes as a finished library, with a licence cargo knows nothing about, so the
    app has to have been built first. The fonts are added from src/FateTakesYouHome/Assets/Fonts.

.PARAMETER OutFile
    The file to write.

.EXAMPLE
    ./build/third-party-notices.ps1 -OutFile artifacts/rust/THIRD-PARTY-NOTICES.txt
#>
#Requires -Version 7
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$OutFile
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repoRoot = Split-Path -Parent $PSScriptRoot

# Cargo writes UTF-8, and the names in it are not all plain English.
$before = [Console]::OutputEncoding
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
    $json = cargo metadata --locked --format-version 1 `
        --filter-platform x86_64-pc-windows-msvc `
        --manifest-path (Join-Path $repoRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
} finally {
    [Console]::OutputEncoding = $before
}

$metadata = $json | ConvertFrom-Json
$packages = @{}
foreach ($package in $metadata.packages) { $packages[$package.id] = $package }
$nodes = @{}
foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }

# ---------------------------------------------------------------- what is in the program

# Only ordinary dependencies. What the tests and the build scripts use is not handed to anybody.
$app = $metadata.packages | Where-Object { $_.name -eq 'fate-app' } | Select-Object -First 1
$found = [System.Collections.Generic.HashSet[string]]::new()
$waiting = [System.Collections.Generic.Stack[string]]::new()
$waiting.Push($app.id)
while ($waiting.Count -gt 0) {
    $id = $waiting.Pop()
    if (-not $found.Add($id)) { continue }
    foreach ($dependency in $nodes[$id].deps) {
        if ($dependency.dep_kinds | Where-Object { $null -eq $_.kind }) {
            $waiting.Push($dependency.pkg)
        }
    }
}

# No source means it is one of this repository's own.
$crates = @($found | ForEach-Object { $packages[$_] } | Where-Object { $_.source } |
        Sort-Object name, version)

# ---------------------------------------------------------------- their licences

$texts = [ordered]@{}
$bare = @()

foreach ($crate in $crates) {
    $label = "$($crate.name) $($crate.version)"
    $folder = Split-Path -Parent $crate.manifest_path
    $files = @(Get-ChildItem $folder -File |
            Where-Object { $_.Name -match '^(licen[cs]e|copying|notice|unlicense|copyright)' })

    # Slint is offered under three licences. The GPL is the one that goes with the AGPL.
    $several = Join-Path $folder 'LICENSES'
    if (Test-Path $several) {
        $gpl = Join-Path $several 'GPL-3.0-only.txt'
        $files += if (Test-Path $gpl) { Get-Item $gpl } else { @(Get-ChildItem $several -File) }
    }

    if ($files.Count -eq 0) {
        $bare += $crate
        continue
    }
    foreach ($file in $files) {
        $text = [System.IO.File]::ReadAllText($file.FullName).Trim()
        # The same words are the same licence, however the lines were broken.
        $key = $text -replace '\s+', ' '
        if (-not $texts.Contains($key)) {
            $texts[$key] = @{ Text = $text; Crates = [System.Collections.Generic.List[string]]::new() }
        }
        if (-not $texts[$key].Crates.Contains($label)) { $texts[$key].Crates.Add($label) }
    }
}

$skia = Get-ChildItem $metadata.target_directory -Recurse -File -Filter 'LICENSE_SKIA' `
    -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $skia) {
    throw 'Skia''s licence was not found. Run "cargo build --release -p fate-app" first.'
}

# ---------------------------------------------------------------- the file

$out = [System.Text.StringBuilder]::new()
$rule = '=' * 80
function Add-Line([string]$text = '') { [void]$out.Append($text).Append("`r`n") }
function Add-Part([string]$title, [string]$text) {
    Add-Line $rule
    Add-Line $title
    Add-Line $rule
    Add-Line
    Add-Line ($text -replace "`r?`n", "`r`n")
    Add-Line
}

Add-Line 'Fate Takes You Home: third-party notices'
Add-Line
Add-Line 'Fate Takes You Home is free software under the GNU Affero General Public License,'
Add-Line 'version 3 or later. See LICENSE.txt. It is built from the work of others, listed here'
Add-Line 'with the licences they chose. Where there is a choice, any one of them will do, except'
Add-Line 'for Slint, which is used here under the GNU General Public License, version 3.'
Add-Line

Add-Part 'What is in it' (($crates | ForEach-Object {
            '{0} {1}, {2}' -f $_.name, $_.version, $_.license
        }) -join "`n")

Add-Part 'Skia' ([System.IO.File]::ReadAllText($skia.FullName).Trim())

Add-Part 'Inside Skia' @'
Skia comes as a finished library with these inside it.

libjpeg-turbo: this software is based in part on the work of the Independent JPEG Group.
Copyright (C) 1991-2024 The libjpeg-turbo Project and many others.
https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/LICENSE.md

libpng: Copyright (c) 1995-2026 The PNG Reference Library Authors.
http://www.libpng.org/pub/png/src/libpng-LICENSE.txt

zlib: Copyright (C) 1995-2026 Jean-loup Gailly and Mark Adler.
https://zlib.net/zlib_license.html

Wuffs: Copyright The Wuffs Authors. Apache License 2.0 or MIT License.
https://github.com/google/wuffs

SPIRV-Cross: Copyright Arm Limited and contributors. Apache License 2.0 or MIT License.
https://github.com/KhronosGroup/SPIRV-Cross
'@

foreach ($font in @('Cinzel', 'Inter')) {
    $file = Join-Path $repoRoot "src/FateTakesYouHome/Assets/Fonts/OFL-$font.txt"
    Add-Part "The $font typeface" ([System.IO.File]::ReadAllText($file).Trim())
}

if ($bare.Count -gt 0) {
    Add-Part 'Published without a licence file' (@(
            'These name their licence without including it. The standard texts are at'
            'https://spdx.org/licenses/ and the ones for MIT and Apache-2.0 are also below.'
            ''
            $bare | ForEach-Object {
                $by = ($_.authors | ForEach-Object { $_ -replace '\s*<[^>]*>', '' }) -join ', '
                $line = '{0} {1}, {2}' -f $_.name, $_.version, $_.license
                if ($by) { $line += ", by $by" }
                if ($_.repository) { $line += "`n    $($_.repository)" }
                $line
            }
        ) -join "`n")
}

foreach ($entry in $texts.Values) {
    Add-Part ($entry.Crates -join "`r`n") $entry.Text
}

$path = $PSCmdlet.GetUnresolvedProviderPathFromPSPath($OutFile)
New-Item -ItemType Directory -Path (Split-Path -Parent $path) -Force | Out-Null
# With a mark at the front, so that Notepad and everything else read the names as they are.
[System.IO.File]::WriteAllText($path, $out.ToString(), [System.Text.UTF8Encoding]::new($true))

Write-Host ("    {0} crates, {1} texts, {2} without a file" -f $crates.Count, $texts.Count, $bare.Count)
