<#
.SYNOPSIS
    Installs an older release, updates it to the MSI just built, and checks that nothing was lost.

.DESCRIPTION
    Does what the updater in the app does: runs the new MSI with /passive while the old version is
    still in the tray, then starts whatever is installed. The settings it plants are invented.

    It installs and removes programs and writes to the user's profile and startup entries, so it
    refuses to run anywhere but on a GitHub runner, which is thrown away afterwards.

.PARAMETER Msi
    The installer to update to.

.PARAMETER From
    The release to update from. 0.6.1 is the last one that was a .NET app.
#>
#Requires -Version 7
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Msi,
    [string]$From = '0.6.1'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This replaces the installed app and its settings. It only runs on a GitHub runner.'
}

$product = 'Fate Takes You Home'
$company = 'VagueDustin Enterprises'
$folder = Join-Path $env:ProgramFiles "$company\$product"
$program = Join-Path $folder 'FateTakesYouHome.exe'
$data = Join-Path $env:APPDATA "$company\$product"
$settings = Join-Path $data 'settings.json'
$logs = Join-Path $env:LOCALAPPDATA "$company\$product\Logs"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$work = Join-Path $env:RUNNER_TEMP 'upgrade'
New-Item -ItemType Directory -Force $work | Out-Null

$Msi = (Resolve-Path $Msi).Path
if ((Split-Path -Leaf $Msi) -notmatch '^FateTakesYouHome-(\d+\.\d+\.\d+)-win-x64\.msi$') {
    throw "The updater before 1.0.0 would not take $(Split-Path -Leaf $Msi) for an installer."
}
$version = $Matches[1]
$script:failed = 0

function Assert([string]$what, [bool]$holds, [string]$detail = '') {
    if ($holds) {
        Write-Host "  ok      $what"
    } else {
        Write-Host "::error title=Upgrade::$what. $detail"
        $script:failed++
    }
}

function Invoke-Installer([string[]]$arguments, [string]$name) {
    $log = Join-Path $work "$name.log"
    $installer = Start-Process msiexec.exe -ArgumentList ($arguments + @('/l*v', "`"$log`"")) -PassThru
    if (-not $installer.WaitForExit(300000)) { throw "$name did not finish within five minutes." }
    if ($installer.ExitCode -ne 0) {
        Get-Content $log -Tail 60 | Write-Host
        throw "$name ended with $($installer.ExitCode)."
    }
}

function Get-Installed {
    @(Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like "$product*" })
}

# ---------------------------------------------------------------- the old version, in use

Write-Host "==> Installing $From"
gh release download "v$From" --repo $env:GITHUB_REPOSITORY --pattern '*-win-x64.msi' --dir $work --clobber
if ($LASTEXITCODE -ne 0) { throw "Could not download $From." }
Invoke-Installer @('/i', "`"$work\FateTakesYouHome-$From-win-x64.msi`"", '/qn') 'install-old'

Add-Type -AssemblyName System.Security.Cryptography.ProtectedData
$entropy = [Text.Encoding]::UTF8.GetBytes('VagueDustin Enterprises/Fate Takes You Home/token/v1')
$token = [Convert]::ToBase64String([Security.Cryptography.ProtectedData]::Protect(
        [Text.Encoding]::UTF8.GetBytes('an-invented-token'), $entropy, 'CurrentUser'))

New-Item -ItemType Directory -Force $data | Out-Null
@{
    version = 1; serverUrl = 'http://127.0.0.1:9'; protectedToken = $token; themeId = 'nord'
    hasCompletedOnboarding = $true; lastRunVersion = $From; checkForUpdates = $false
    startWithWindows = $true
    pinned = @(@{ entityId = 'light.long_table'; label = 'Long table' })
} | ConvertTo-Json -Depth 5 | Set-Content $settings -Encoding utf8
$startup = "`"$program`" --tray"
New-Item -Force $run -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $run -Name 'FateTakesYouHome' -Value $startup

$old = Start-Process $program -ArgumentList '--tray' -PassThru
Start-Sleep 8
Assert "$From is running when the update begins" (-not $old.HasExited)
$before = Get-Content $settings -Raw

# ---------------------------------------------------------------- the update

Write-Host "==> Updating to $version"
Invoke-Installer @('/i', "`"$Msi`"", '/passive') 'update'

Assert 'The old version was closed' ($old.WaitForExit(5000))
$found = (Get-Item $program).VersionInfo.FileVersion
Assert "The program is $version" ($found -like "$version*") "It is $found."
$files = @(Get-ChildItem $folder -Recurse -File)
Assert 'Nothing of the old version is left' ($files.Count -le 4) "There are $($files.Count) files."
$installed = @(Get-Installed)
Assert 'Windows lists the app once' ($installed.Count -eq 1) "It lists $($installed.Count)."
Assert 'Windows lists the new version' ($installed[0].DisplayVersion -eq $version)
Assert 'It still starts with Windows' ((Get-ItemProperty $run).FateTakesYouHome -eq $startup)
Assert 'The installer left the settings alone' ((Get-Content $settings -Raw) -eq $before)
$menu = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\$company"
Assert 'It is in the Start menu' (Test-Path (Join-Path $menu "$product.lnk"))

# ---------------------------------------------------------------- the new version, on the old settings

Write-Host '==> Starting it, as the old updater does'
Get-ChildItem $logs -Filter 'fate.log' -ErrorAction SilentlyContinue | Remove-Item
$new = Start-Process $program -PassThru
Start-Sleep 12
Assert "$version runs" (-not $new.HasExited)
$log = Join-Path $logs 'fate.log'
$said = if (Test-Path $log) { Get-Content $log -Raw } else { '' }
Write-Host $said
Assert 'It says so in the log' ($said -match [regex]::Escape("Version $version starting."))
Assert 'It reported no errors of its own' ($said -notmatch 'panicked|had to stop')
$aside = "$settings.before-1.0.0"
Assert 'The old settings are kept' ((Test-Path $aside) -and (Get-Content $aside -Raw) -eq $before)
$now = Get-Content $settings -Raw | ConvertFrom-Json
Assert 'The pin is there' ($now.pinned[0].entityId -eq 'light.long_table')
Assert 'The theme is there' ($now.themeId -eq 'nord')
Assert 'The token is there' ($now.protectedToken -eq $token)
if (-not $new.HasExited) { $new.Kill(); $new.WaitForExit() }

# ---------------------------------------------------------------- and away again

Write-Host '==> Removing it'
Invoke-Installer @('/x', "`"$Msi`"", '/qn') 'remove'
Assert 'The program is gone' (-not (Test-Path $program))
Assert 'The settings are not' (Test-Path $settings)

if ($script:failed) { throw "$script:failed of these did not hold." }
Write-Host 'The update works.'
