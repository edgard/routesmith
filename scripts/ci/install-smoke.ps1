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
function Assert-WelcomeScreen([System.Diagnostics.Process]$Application) {
    # WebView2 also creates a window and child process for navigation errors.
    # Wait for the app's own button without invoking it or entering an account.
    $match = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@(
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, 'Connect Komoot')
    ))
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $Application.Refresh()
        if ($Application.HasExited) { throw "The installed app exited during startup with code $($Application.ExitCode)." }
        $handle = $Application.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero -and $Application.MainWindowTitle -eq 'Routesmith') {
            try {
                $window = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
                if ($window.Current.ProcessId -ne $Application.Id) { throw 'Unexpected window owner.' }
                $button = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $match)
                if ($button -and $button.Current.IsEnabled -and $button.Current.IsKeyboardFocusable) {
                    $filter = "Name='msedgewebview2.exe' AND ParentProcessId=$($Application.Id)"
                    if (Get-CimInstance Win32_Process -Filter $filter) { return }
                }
            } catch [System.Windows.Automation.ElementNotAvailableException] {
                # The document changed while reading the tree.
            } catch [System.Runtime.InteropServices.COMException] {
                # The WebView2 accessibility provider may still be attaching.
            }
        }
        Start-Sleep -Milliseconds 250
    } while ($timer.Elapsed.TotalSeconds -lt 90)
    throw "The installed WebView2 window did not show an enabled 'Connect Komoot' button within 90 seconds."
}

Assert-NoDailyRegistration
Initialize-RoutesmithWebView -InstallOnHostedRunner:(!$DisposableWindows11)
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$markers = @(
    (Join-Path $profileRoot 'Data\writer.lock'),
    (Join-Path $profileRoot 'Cache\retained.fixture')
)
$hidden = @{}
$installed = $false
$app = $null
$failure = $null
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
    $start = [Diagnostics.ProcessStartInfo]::new($desktop)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $installDir
    # Expose WebView2 controls on headless runners even without a screen reader.
    $start.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--force-renderer-accessibility'
    $app = [Diagnostics.Process]::Start($start)
    Assert-WelcomeScreen $app
    $app.Refresh()
    if (!$app.CloseMainWindow()) { throw 'Windows could not send the close request to Routesmith.' }
    if (!$app.WaitForExit(15000)) { throw 'Routesmith did not close within 15 seconds.' }
    if ($app.ExitCode -ne 0) { throw "Routesmith exited with code $($app.ExitCode)." }
    Assert-NoDailyRegistration
    if (Test-Path (Join-Path $profileRoot 'Data\device.sqlite')) { throw 'Unexpected account database.' }
    # The worker treats a lone writer.lock as uninitialized. This harmless
    # marker exercises preservation in the actual data directory without
    # constructing an account or registering any job.
    foreach ($marker in $markers) {
        $null = New-Item -ItemType Directory -Force -Path (Split-Path $marker)
        $null = New-Item -ItemType File -Path $marker -Value 'preserve'
    }
} catch {
    $failure = $_
} finally {
    # Attempt every cleanup step without replacing the original test failure.
    foreach ($cleanup in @(
        {
            if ($app -and !$app.HasExited) {
                $app.Kill()
                if (!$app.WaitForExit(15000)) { throw 'Unable to stop the failed test process.' }
            }
        }
        { if ($app) { $app.Dispose() } }
        { if ($installed) { Invoke-SilentSetup $uninstaller } }
        { foreach ($name in $hidden.Keys) { Set-Item -LiteralPath ("Env:" + $name) -Value $hidden[$name] } }
    )) {
        try { & $cleanup } catch {
            if ($failure) { Write-Warning $_.Exception.Message } else { $failure = $_ }
        }
    }
}
if ($failure) { throw $failure }

foreach ($item in @($desktop, $worker, $uninstaller, $registration)) {
    if (Test-Path -LiteralPath $item) { throw "Uninstall left $item in place." }
}
foreach ($marker in $markers) {
    if ((Get-Content -LiteralPath $marker -Raw) -cne 'preserve') { throw 'Uninstall changed retained data.' }
}
Assert-NoDailyRegistration
Write-Output 'Verified per-user setup, Connect Komoot welcome screen, normal exit, uninstall and retained private files.'
