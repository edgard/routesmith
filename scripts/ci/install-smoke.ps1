[CmdletBinding()]
param([switch]$DisposableWindows11, [string]$InstallerPath, [string]$ExpectedSha256)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot\windows-webview.ps1"
if ($DisposableWindows11) {
    # Explicitly selected, clean, disposable Windows 11 user. No elevation,
    # account creation, system runtime changes or automatic job registration.
    Assert-RoutesmithWindows11
    $installer = Resolve-RoutesmithExecutable -Path $InstallerPath -Digest $ExpectedSha256
} else {
    $branchCheck = $env:GITHUB_EVENT_NAME -ceq 'push' -and
        $env:GITHUB_REF -ceq 'refs/heads/codex-desktop-verification'
    if ($PSBoundParameters.Count -ne 0 -or $env:GITHUB_ACTIONS -cne 'true' -or
        ($env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -and !$branchCheck) -or
        $env:ROUTESMITH_SMOKE_HOST -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
        !$env:RUNNER_TEMP) {
        throw 'Use an isolated hosted runner or explicitly select a disposable Windows 11 test profile.'
    }
    $installers = @(Get-ChildItem (Join-Path $env:RUNNER_TEMP 'installer') -File -Filter 'Routesmith_*_x64-setup.exe')
    if ($installers.Count -ne 1) { throw 'Expected one NSIS setup program.' }
    $installer = $installers[0].FullName
}

if (!$env:LOCALAPPDATA -or $env:LOCALAPPDATA -ne [Environment]::GetFolderPath('LocalApplicationData')) {
    throw 'Expected a local application directory for the signed-in test user.'
}
$installDir = Join-Path $env:LOCALAPPDATA 'Routesmith'
$profileRoot = Join-Path $env:LOCALAPPDATA 'Routesmith Desktop'
$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Routesmith'
$desktop = Join-Path $installDir 'routesmith-desktop.exe'
$worker = Join-Path $installDir 'routesmith-worker.exe'
$uninstaller = Join-Path $installDir 'uninstall.exe'
$job = 'RoutesmithDesktop-Daily-' + [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
foreach ($item in @(
    $installDir, $profileRoot, $registration,
    'HKCU:\Software\Routesmith\Routesmith',
    'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Routesmith',
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Routesmith',
    (Join-Path $env:LOCALAPPDATA 'org.routesmith.desktop'),
    (Join-Path $env:APPDATA 'org.routesmith.desktop'),
    (Join-Path ([Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')) 'Routesmith.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Programs', 'DoNotVerify')) 'Routesmith.lnk')
)) {
    if (Test-Path -LiteralPath $item) { throw 'A prior installation or user profile was found.' }
}
if (Get-Process -Name @('routesmith-desktop', 'routesmith-worker') -ErrorAction SilentlyContinue) {
    throw 'Another Routesmith process is active. Use a clean test machine.'
}
function Assert-NoDailyRegistration {
    if (Get-ScheduledTask | Where-Object { $_.TaskPath -eq '\' -and $_.TaskName -eq $job }) {
        throw 'First launch must not register scheduled work.'
    }
}
function Invoke-SilentSetup([string]$File) {
    $operation = Start-Process -FilePath $File -ArgumentList '/S' -Wait -PassThru
    if ($operation.ExitCode -ne 0) { throw "Setup exited with code $($operation.ExitCode)." }
}
function Assert-VisibleWebView([System.Diagnostics.Process]$Application) {
    for ($i = 0; $i -lt 120; $i++) {
        $Application.Refresh()
        if ($Application.HasExited) { throw 'The installed app stopped during first launch.' }
        if ($Application.MainWindowHandle -ne [IntPtr]::Zero -and $Application.MainWindowTitle -eq 'Routesmith') {
            # Inspect only the WebView2 process associated with this app.
            $filter = "Name='msedgewebview2.exe' AND ParentProcessId=$($Application.Id)"
            if (Get-CimInstance Win32_Process -Filter $filter) {
                Start-Sleep -Seconds 2
                $Application.Refresh()
                if (!$Application.HasExited -and $Application.MainWindowHandle -ne [IntPtr]::Zero) { return }
            }
        }
        Start-Sleep -Milliseconds 250
    }
    throw 'The installed desktop window and WebView2 runtime did not appear.'
}

Assert-NoDailyRegistration
Initialize-RoutesmithWebView -InstallOnHostedRunner:(!$DisposableWindows11)
$markers = @(
    (Join-Path $profileRoot 'Data\writer.lock'),
    (Join-Path $profileRoot 'Cache\retained.fixture')
)
$hidden = @{}
$installed = $false
try {
    # Never leave the caller's environment altered, including on failure.
    foreach ($variable in @(Get-ChildItem Env:)) {
        if ($variable.Name -match '^(ACTIONS_|GITHUB_|GH_|ROUTESMITH_|WEBVIEW2_)') {
            $hidden[$variable.Name] = $variable.Value
            Remove-Item -LiteralPath ("Env:" + $variable.Name)
        }
    }
    Invoke-SilentSetup $installer
    $installed = $true
    $record = Get-ItemProperty -LiteralPath $registration
    if ($record.InstallLocation.Trim('"') -ne $installDir) { throw 'Expected a current-user installation.' }
    if ((Split-Path -Leaf $installer) -cne "Routesmith_$($record.DisplayVersion)_x64-setup.exe") {
        throw 'The installed Windows version does not match the setup filename.'
    }
    foreach ($item in @($desktop, $worker, $uninstaller)) {
        if (!(Test-Path -LiteralPath $item -PathType Leaf)) { throw "Missing $item." }
    }
    $app = Start-Process -FilePath $desktop -PassThru
    try {
        Assert-VisibleWebView $app
    } finally {
        if (!$app.HasExited) {
            $null = $app.CloseMainWindow()
            if (!$app.WaitForExit(15000)) {
                $app.Kill()
                throw 'The clean desktop did not close normally.'
            }
        }
    }
    Assert-NoDailyRegistration
    if (Test-Path (Join-Path $profileRoot 'Data\device.sqlite')) { throw 'Unexpected account database.' }
    # The worker treats a lone writer.lock as uninitialized. This harmless
    # marker exercises preservation in the actual data directory without
    # constructing an account or registering any job.
    foreach ($marker in $markers) {
        $null = New-Item -ItemType Directory -Force -Path (Split-Path $marker)
        $null = New-Item -ItemType File -Path $marker -Value 'preserve'
    }
} finally {
    try {
        if ($installed) { Invoke-SilentSetup $uninstaller }
    } finally {
        foreach ($name in $hidden.Keys) { Set-Item -LiteralPath ("Env:" + $name) -Value $hidden[$name] }
    }
}

foreach ($item in @($desktop, $worker, $uninstaller, $registration)) {
    if (Test-Path -LiteralPath $item) { throw "Uninstall left $item in place." }
}
foreach ($marker in $markers) {
    if ((Get-Content -LiteralPath $marker -Raw) -cne 'preserve') { throw 'Uninstall changed retained data.' }
}
Assert-NoDailyRegistration
Write-Output 'Verified per-user setup, visible WebView2 window, uninstall and retained private files.'
