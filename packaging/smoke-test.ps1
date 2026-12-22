param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Zip,
    [Parameter(Mandatory)] [string] $Version
)

$ErrorActionPreference = 'Stop'

$Setup = (Resolve-Path $Setup).Path
$bundle = "$env:LOCALAPPDATA\Programs\Common\VST3\DeviceOut.vst3"
$dll = "$bundle\Contents\x86_64-win\DeviceOut.vst3"
$data = "$env:LOCALAPPDATA\DeviceOut"
$updater = "$data\deviceout-updater.exe"
$pending = "$data\pending"
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

$oldSetup = "$env:TEMP\DeviceOut-Setup-1.2.0.exe"
$oldUrl = 'https://github.com/MindsMaster/DeviceOut/releases/download/v1.2.0/DeviceOut-Setup-1.2.0.exe'
$oldHash = '018155461725b9cead20ca081fc56847c52cf63c0cb166e424586bada4dd790b'

function Assert([bool] $condition, [string] $message) {
    if (-not $condition) { throw "FAILED: $message" }
    Write-Host "  ok: $message"
}

function Wait-Until([scriptblock] $condition, [int] $seconds, [int] $pollMs = 200) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while (-not (& $condition)) {
        if ((Get-Date) -gt $deadline) { return $false }
        Start-Sleep -Milliseconds $pollMs
    }
    return $true
}

function Get-Version([string] $path) {
    if (-not (Test-Path $path)) { return '' }
    $v = [Diagnostics.FileVersionInfo]::GetVersionInfo($path)
    return "$($v.FileMajorPart).$($v.FileMinorPart).$($v.FileBuildPart)"
}

function Invoke-Setup([string] $path, [string[]] $arguments) {
    $p = Start-Process $path -ArgumentList $arguments -PassThru
    if (-not $p.WaitForExit(120000)) {
        $p.Kill()
        throw "FAILED: $path did not finish"
    }
    return $p.ExitCode
}

function Set-Pending {
    New-Item $pending -ItemType Directory -Force | Out-Null
    Copy-Item $Setup "$pending\setup.exe"
    @{
        version     = $Version
        sha256      = (Get-FileHash $Setup -Algorithm SHA256).Hash.ToLower()
        bundle_path = $bundle
    } | ConvertTo-Json | Set-Content "$pending\manifest.json" -Encoding utf8
}

function Test-Log([string] $log, [string[]] $patterns) {
    if (-not (Test-Path $log)) { return $false }
    $content = Get-Content $log -Raw
    return -not ($patterns | Where-Object { $content -notmatch $_ })
}

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Windows {
    delegate bool Visit(IntPtr window, IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr context);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);

    public static string[] Topmost(int[] processes) {
        var titles = new List<string>();
        EnumWindows((window, _) => {
            uint process;
            GetWindowThreadProcessId(window, out process);
            const int GWL_EXSTYLE = -20, WS_EX_TOPMOST = 8;
            if (Array.IndexOf(processes, (int)process) >= 0 && IsWindowVisible(window)
                && (GetWindowLong(window, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0) {
                var text = new StringBuilder(256);
                GetWindowText(window, text, text.Capacity);
                titles.Add(text.ToString());
            }
            return true;
        }, IntPtr.Zero);
        return titles.ToArray();
    }
}
'@

function Test-Topmost([string] $title) {
    $ids = @(Get-Process 'setup', 'setup.tmp' -ErrorAction SilentlyContinue | ForEach-Object Id)
    return [Windows]::Topmost($ids) -contains $title
}

function Stop-Dialogs {
    Get-Process 'setup', 'setup.tmp', 'deviceout-updater*', 'DeviceOut-Setup-*' -ErrorAction SilentlyContinue |
        Stop-Process -Force
}

if ((Test-Path $bundle) -or (Test-Path $updater)) {
    throw 'DeviceOut is already installed here. Uninstall it before running this script.'
}

Write-Host 'Standalone vst3'
$unzipped = "$env:TEMP\smoke-vst3"
Expand-Archive $Zip $unzipped -Force
Assert ((Get-Version "$unzipped\DeviceOut.vst3\Contents\x86_64-win\DeviceOut.vst3") -eq $Version) 'the zip holds the whole plugin folder'
Assert (@(Get-ChildItem $unzipped).Count -eq 1) 'the zip holds nothing else'
Assert (-not (Get-ChildItem $unzipped -Recurse -Filter '*updater*')) 'the zip has no updater'

Write-Host 'Fresh install'
Assert ((Invoke-Setup $Setup $quiet) -eq 0) 'the installer exits with 0'
Assert ((Get-Version $dll) -eq $Version) 'the plugin has the new version'
Assert ((Get-Version $updater) -eq $Version) 'the updater has version details'
$newUpdater = "$env:TEMP\smoke-updater.exe"
Copy-Item $updater $newUpdater -Force

Write-Host 'Plugin in use'
$lock = [IO.File]::Open($dll, 'Open', 'Read', 'Read')
Assert ((Invoke-Setup $Setup $quiet) -ne 0) 'a quiet install fails without waiting for a click'
$log = "$env:TEMP\smoke-setup.log"
$p = Start-Process $Setup -ArgumentList '/SILENT', '/NORESTART', '/UPDATE=1', '/LANG=en', "/LOG=`"$log`"" -PassThru
Assert (Wait-Until { Test-Log $log 'Message box \(OK\)', 'in use by a host' } 60) 'an install from the updater shows its error'
Assert (-not $p.HasExited) 'the error stays on screen'
Stop-Dialogs
$lock.Close()

Write-Host 'Updater still running'
$lock = [IO.File]::Open($updater, 'Open', 'Read', 'Read')
$p = Start-Process $Setup -ArgumentList $quiet -PassThru
Assert (-not $p.WaitForExit(5000)) 'the installer waits for the updater to exit'
$lock.Close()
Assert ($p.WaitForExit(60000) -and $p.ExitCode -eq 0) 'the installer goes on once the updater is gone'

Write-Host 'Uninstall'
Set-Content "$bundle\Contents\Resources\deviceout-install.txt" 'left by cargo xtask install'
Start-Process "$data\uninstall\unins000.exe" -ArgumentList $quiet -Wait
Assert (Wait-Until { -not (Test-Path $bundle) -and -not (Test-Path $updater) } 60) 'the plugin and the updater are gone'

Write-Host 'Upgrade with the 1.2.0 updater'
Invoke-WebRequest $oldUrl -OutFile $oldSetup
Assert ((Get-FileHash $oldSetup -Algorithm SHA256).Hash -eq $oldHash) 'the 1.2.0 installer is the published one'
Assert ((Invoke-Setup $oldSetup $quiet) -eq 0) '1.2.0 installs'
Assert ((Get-Version $dll) -eq '1.2.0') '1.2.0 is in place'
Set-Pending
Start-Process $updater -ArgumentList '--apply-pending'
Assert (Wait-Until { Test-Log "$data\update.log" "apply: ok $Version" } 120) 'the 1.2.0 updater reports success'
Assert ((Get-Version $dll) -eq $Version) 'the plugin was upgraded'
Assert ((Get-Version $updater) -eq $Version) 'the updater was upgraded'
Stop-Dialogs

Write-Host 'Upgrade with the new updater'
Assert ((Invoke-Setup $oldSetup $quiet) -eq 0) '1.2.0 installs again'
Copy-Item $newUpdater $updater -Force
Set-Content "$env:TEMP\deviceout-updater-1.exe" 'leftover'
Set-Pending
$p = Start-Process $updater -ArgumentList '--apply-pending' -PassThru
Assert (Wait-Until { Test-Topmost "Setup - DeviceOut $Version" } 30 20) 'the install progress stays above other windows'
Assert ($p.WaitForExit(15000)) 'the updater exits right after starting the installer'
Assert (Wait-Until { (Get-Version $dll) -eq $Version } 120) 'the plugin was upgraded'
Assert (-not (Test-Path "$env:TEMP\deviceout-updater-1.exe")) 'copies left by older updaters are removed'
Assert (Wait-Until { Test-Log "$data\inno-setup.log" 'Reopen the host' } 30) 'the installer tells the user to reopen the host'
Assert (Wait-Until { Test-Topmost 'DeviceOut' } 10) 'that message stays above other windows'
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
@{ last_check = $now; last_attempt = $now; last_install_error = 'stale' } | ConvertTo-Json | Set-Content "$data\state.json"
Start-Process $updater -ArgumentList "`"$bundle`"" -Wait
Assert (Test-Log "$data\update.log" 'settle: installer still open') 'a host opened before the message is closed waits its turn'
Stop-Dialogs
Start-Process $updater -ArgumentList "`"$bundle`"" -Wait
Assert (-not (Test-Path $pending)) 'the next start clears the finished update'
Assert (-not (Get-Content "$data\state.json" -Raw | ConvertFrom-Json).last_install_error) 'the next start clears the old install error'

Start-Process "$data\uninstall\unins000.exe" -ArgumentList $quiet -Wait
Remove-Item $oldSetup, $newUpdater, $log, $unzipped -Recurse
Write-Host 'All installer checks passed'
