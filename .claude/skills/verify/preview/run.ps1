<#
.SYNOPSIS
    Shows the app's real windows against the fake server and an invented house.

.DESCRIPTION
    Builds the preview and runs it with a temporary folder as its user profile, so it never reads
    or writes the real settings, autostart entry or Home Assistant. The folder is deleted afterwards.

.PARAMETER Shots
    Folder to save one PNG per page in. The window stays off screen.

.PARAMETER Stay
    Open the window and keep it open, to click through by hand or with build/click-element.ps1.
#>
[CmdletBinding()]
param(
    [string]$Shots = (Join-Path ([IO.Path]::GetTempPath()) 'fate-preview-shots'),
    [switch]$Stay
)

$ErrorActionPreference = 'Stop'

dotnet build $PSScriptRoot --nologo -v q
if ($LASTEXITCODE -ne 0) { throw 'The preview did not build.' }

$exe = Join-Path $PSScriptRoot 'bin/Debug/net10.0-windows/win-x64/FatePreview.exe'
$folder = Join-Path ([IO.Path]::GetTempPath()) "fate-preview-$([guid]::NewGuid().ToString('N'))"
$real = @{}

foreach ($name in 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA') {
    $real[$name] = [Environment]::GetEnvironmentVariable($name)
}

New-Item -ItemType Directory -Force "$folder/AppData/Roaming", "$folder/AppData/Local" | Out-Null

try {
    $env:FATE_PREVIEW_PROFILE = $folder
    $env:USERPROFILE = $folder
    $env:APPDATA = "$folder\AppData\Roaming"
    $env:LOCALAPPDATA = "$folder\AppData\Local"

    if ($Stay) { & $exe --stay } else { & $exe ([IO.Path]::GetFullPath($Shots, $PWD.Path)) }
    $code = $LASTEXITCODE
}
finally {
    foreach ($name in $real.Keys) { [Environment]::SetEnvironmentVariable($name, $real[$name]) }
    $env:FATE_PREVIEW_PROFILE = $null
    Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
}

exit $code
