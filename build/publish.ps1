<#
.SYNOPSIS
    Builds what is handed out: a portable zip, an MSI and their SHA-256 sums.

.DESCRIPTION
    Produces everything in artifacts/. Nothing is installed and nothing outside the repository
    and cargo's target folder is touched. Run the MSI yourself when you are ready.

    The version is the one in Cargo.toml. There is no way to give another, because the program says
    that one about itself and looks for updates by it.

    To sign the program and the MSI, set these before running it:

        FATE_SIGN_CERTIFICATE   a .pfx file, or the thumbprint of a certificate in the Windows store
        FATE_SIGN_PASSWORD      the password of the .pfx, if it has one
        FATE_SIGN_TIMESTAMP     a timestamp server instead of DigiCert's, or "none"

.PARAMETER OutDir
    Where to put the results. artifacts unless given.

.PARAMETER SkipInstaller
    Produce only the portable build. Useful when the WiX toolset is not installed.

.PARAMETER SkipTests
    Leave the tests out, for CI, where they have just been run.

.EXAMPLE
    ./build/publish.ps1
    ./build/publish.ps1 -SkipInstaller
#>
#Requires -Version 7
[CmdletBinding()]
param(
    [string]$OutDir,
    [switch]$SkipInstaller,
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repoRoot = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $repoRoot 'Cargo.toml'
if (-not $OutDir) { $OutDir = Join-Path $repoRoot 'artifacts' }
$OutDir = $PSCmdlet.GetUnresolvedProviderPathFromPSPath($OutDir)

$appDir = Join-Path $OutDir 'app'
$portableDir = Join-Path $OutDir 'portable'
$workDir = Join-Path $OutDir 'installer'

# crates/fate-app/src/folders.rs has it too.
$programName = 'FateTakesYouHome.exe'

function Write-Step($message) {
    Write-Host ''
    Write-Host "==> $message" -ForegroundColor Cyan
}

# ---------------------------------------------------------------- version

if ((Get-Content $manifest -Raw) -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
    throw 'Could not read the version from [workspace.package] in Cargo.toml.'
}
$version = $Matches[1]

# Windows Installer takes numbers only, and compares the first three.
$msiVersion = ($version -split '[-+]')[0]

Write-Host "Fate Takes You Home $version" -ForegroundColor White

# ---------------------------------------------------------------- signing

$certificate = $env:FATE_SIGN_CERTIFICATE
$signtool = $null

if ($certificate) {
    $signtool = (Get-Command signtool -ErrorAction SilentlyContinue)?.Source
    if (-not $signtool) {
        # The Windows SDK does not put it on PATH.
        $signtool = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/10.*/x64/signtool.exe" `
            -ErrorAction SilentlyContinue |
            Sort-Object { [version]$_.Directory.Parent.Name } |
            Select-Object -Last 1 -ExpandProperty FullName
    }
    # Asked for and not possible is a failure. Handing out an unsigned build would go unnoticed, and
    # a signed copy of the app refuses to update to one.
    if (-not $signtool) { throw 'FATE_SIGN_CERTIFICATE is set, but signtool was not found. Install the Windows SDK.' }
}

function Set-Signature([string]$file) {
    if (-not $certificate) { return }

    $options = @('sign', '/q', '/fd', 'SHA256', '/d', 'Fate Takes You Home')
    if ($certificate -match '^[0-9a-fA-F]{40}$') {
        $options += @('/sha1', $certificate)
    } else {
        $options += @('/f', $certificate)
        if ($env:FATE_SIGN_PASSWORD) { $options += @('/p', $env:FATE_SIGN_PASSWORD) }
    }
    $server = if ($env:FATE_SIGN_TIMESTAMP) { $env:FATE_SIGN_TIMESTAMP } else { 'http://timestamp.digicert.com' }
    if ($server -ne 'none') { $options += @('/tr', $server, '/td', 'SHA256') }

    # Shown and not returned: it says a few things even when it is asked to be quiet.
    & $signtool @options $file | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "Signing $(Split-Path -Leaf $file) failed." }
    Write-Host "    Signed $(Split-Path -Leaf $file)"
}

# ---------------------------------------------------------------- clean

Write-Step 'Cleaning previous results'

# Only what this script makes, since -OutDir may be a folder with other things in it.
foreach ($folder in @($appDir, $portableDir, $workDir)) {
    if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
}
New-Item -ItemType Directory -Path $appDir -Force | Out-Null
Get-ChildItem $OutDir -File -Filter 'FateTakesYouHome-*' | Remove-Item -Force

# ---------------------------------------------------------------- test

if (-not $SkipTests) {
    Write-Step 'Running tests'
    cargo test --workspace --locked --quiet --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed. Not packaging a build that does not pass.' }
}

# ---------------------------------------------------------------- build

Write-Step 'Building the program'

cargo build --release --locked -p fate-app --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }

$metadata = cargo metadata --no-deps --locked --format-version 1 --manifest-path $manifest | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }

$program = Join-Path $appDir $programName
Copy-Item (Join-Path $metadata.target_directory 'release/FateTakesYouHome.exe') $program
Copy-Item (Join-Path $repoRoot 'LICENSE') (Join-Path $appDir 'LICENSE.txt')

Write-Step 'Collecting licences'
& (Join-Path $PSScriptRoot 'third-party-notices.ps1') -OutFile (Join-Path $appDir 'THIRD-PARTY-NOTICES.txt')

# Before anything is packed, or a signed MSI would carry an unsigned program.
Set-Signature $program

Write-Host ("    {0} ({1:N1} MB)" -f $programName, ((Get-Item $program).Length / 1MB))

# ---------------------------------------------------------------- portable zip

Write-Step 'Packing the portable build'

Copy-Item $appDir $portableDir -Recurse
Set-Content -Path (Join-Path $portableDir 'README.txt') -Encoding UTF8 -Value @"
Fate Takes You Home $version, portable build

Run $programName. Nothing is installed and nothing is written to Program Files.

Settings, themes and logs live in your user profile, and an installed copy shares them:

    %APPDATA%\VagueDustin Enterprises\Fate Takes You Home
    %LOCALAPPDATA%\VagueDustin Enterprises\Fate Takes You Home

Start with Windows works from here too, with whatever path it is running from.

Updating from the About page runs the installer. After that there is an installed copy, and this
folder can be deleted.

Command line:
    $programName            open the full window
    $programName --panel    open the tray panel
    $programName --tray     start into the tray with no window

Licence: GNU Affero General Public License v3 or later. See LICENSE.txt, and
         THIRD-PARTY-NOTICES.txt for the work of others inside it.
Source:  https://github.com/VagueDustin/fate-takes-you-home
"@

$results = @()
$zip = Join-Path $OutDir "FateTakesYouHome-$version-portable-win-x64.zip"
Compress-Archive -Path (Join-Path $portableDir '*') -DestinationPath $zip -CompressionLevel Optimal
$results += $zip

# ---------------------------------------------------------------- installer

function New-Installer {
    if ($SkipInstaller) {
        Write-Step 'Skipping the installer'
        return
    }

    Write-Step 'Building the installer'

    if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
        Write-Warning 'The WiX toolset is not on PATH, so there is no MSI. Install it with:'
        Write-Warning 'dotnet tool install --global wix --version 5.0.2'
        return
    }

    # An extension from another major version fails with WIX6101, which names neither the extension
    # nor the cure.
    $wixPin = ((& wix --version) -split '\+')[0]
    foreach ($line in (& wix extension list -g)) {
        if ($line -match '(WixToolset\.\S+\.wixext)\s+v?(\d+)\.' -and $Matches[2] -ne $wixPin.Split('.')[0]) {
            Write-Warning "$($Matches[1]) is $($Matches[2]).x, but the toolset is $wixPin."
            Write-Warning "Reinstall it pinned: wix extension add -g $($Matches[1])/$wixPin"
        }
    }

    New-Item -ItemType Directory -Path $workDir -Force | Out-Null

    # The licence page wants RTF. Wrapping the plain text keeps one copy of it.
    $rtf = Join-Path $workDir 'LICENSE.rtf'
    $escaped = (Get-Content (Join-Path $repoRoot 'LICENSE') -Raw).
    Replace('\', '\\').Replace('{', '\{').Replace('}', '\}') -replace '\r?\n', "\par`r`n"
    Set-Content -Path $rtf -Encoding ASCII -Value @"
{\rtf1\ansi\deff0{\fonttbl{\f0\fnil\fcharset0 Consolas;}}
\fs16 $escaped
}
"@

    $artDir = Join-Path $workDir 'art'
    & (Join-Path $PSScriptRoot 'make-installer-art.ps1') -OutDir $artDir | Out-Null

    $msi = Join-Path $OutDir "FateTakesYouHome-$version-win-x64.msi"
    & wix build `
        (Join-Path $repoRoot 'installer/wix/Package.wxs') `
        -define "ProductVersion=$msiVersion" `
        -define "AppDir=$appDir" `
        -define "IconFile=$(Join-Path $repoRoot 'src/FateTakesYouHome/Assets/Icons/app.ico')" `
        -define "LicenseRtf=$rtf" `
        -define "ArtDir=$artDir" `
        -ext WixToolset.UI.wixext `
        -ext WixToolset.Util.wixext `
        -arch x64 `
        -pdbtype none `
        -intermediatefolder (Join-Path $workDir 'obj') `
        -out $msi | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'The installer build failed.' }

    Set-Signature $msi
    $msi
}

$msi = New-Installer
if ($msi) { $results += $msi }

# ---------------------------------------------------------------- sums

Write-Step 'Adding up'

# After signing, which changes the files. The form sha256sum and most other tools read.
$sums = Join-Path $OutDir "FateTakesYouHome-$version-SHA256SUMS.txt"
$lines = $results | ForEach-Object {
    '{0}  {1}' -f (Get-FileHash $_ -Algorithm SHA256).Hash.ToLowerInvariant(), (Split-Path -Leaf $_)
}
[System.IO.File]::WriteAllText($sums, ($lines -join "`n") + "`n")

Write-Step 'Done'
Write-Host "In $OutDir" -ForegroundColor Green
Get-ChildItem $OutDir -File | ForEach-Object {
    Write-Host ("  {0,-56} {1,8:N1} MB" -f $_.Name, ($_.Length / 1MB))
}
if (-not $certificate) {
    Write-Host ''
    Write-Host 'These are unsigned, so SmartScreen will warn on first run. "Signing" in docs/BUILDING.md' -ForegroundColor Yellow
    Write-Host 'says how to sign them.' -ForegroundColor Yellow
}
