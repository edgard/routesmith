# Verify.ps1 travels at the root of the Windows acceptance kit. Before running
# this script, check the ZIP against the trusted SHA-256 supplied separately,
# as described in README.md. The enclosed manifest cannot authenticate itself.
[CmdletBinding()]
param([switch]$DisposableWindows11)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$DisposableWindows11 -or $env:OS -ne 'Windows_NT') {
    throw 'Check the ZIP hash per README.md. Only run with -DisposableWindows11 in a fresh Windows 11 test profile.'
}
# Reject an incompatible shell before installing anything in the fresh profile.
# The scheduler check uses Windows PowerShell's Task Scheduler COM support.
if ($PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess) {
    throw 'Run Verify.ps1 in unelevated 64-bit Windows PowerShell (powershell.exe).'
}
$root = $PSScriptRoot
$entryScript = $PSCommandPath
$installer = 'Routesmith_0.1.0_x64-setup.exe'
$preview = 'preview/routesmith-desktop.exe'
$smoke = 'smoke/routesmith-desktop.exe'
$required = @(
    'Verify.ps1', 'README.md', $installer, $preview, $smoke,
    'preview/WebView2Loader.dll', 'smoke/WebView2Loader.dll',
    'scripts/ci/install-smoke.ps1', 'scripts/ci/windows-webview.ps1',
    'scripts/ci/windows-accessibility.ps1', 'scripts/ci/windows-scheduler.ps1',
    'scripts/ci/task.ps1'
)

function Confirm-RoutesmithKit {
    # Never resolve an arbitrary filename supplied by the checksum file.
    $folders = @('', 'preview', 'smoke', 'scripts', 'scripts/ci')
    if ($root.StartsWith('\\') -or $entryScript -ine (Join-Path $root 'Verify.ps1')) {
        throw 'Extract the verified ZIP locally and use its original Verify.ps1.'
    }
    foreach ($folder in $folders) {
        $path = if ($folder) { Join-Path $root $folder } else { $root }
        $dir = Get-Item -LiteralPath $path
        if (!$dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'The verification kit contains a redirected or missing directory.'
        }
        foreach ($entry in Get-ChildItem -Force -LiteralPath $path) {
            $name = if ($folder) { "$folder/$($entry.Name)" } else { $entry.Name }
            if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                ($entry.PSIsContainer -and $folders -cnotcontains $name) -or
                (!$entry.PSIsContainer -and $name -cne 'SHA256SUMS' -and $required -cnotcontains $name)) {
                throw 'An unexpected file or link was found. Extract the verified ZIP into an empty directory.'
            }
        }
    }
    $digests = @{}
    foreach ($line in [IO.File]::ReadAllLines((Join-Path $root 'SHA256SUMS'))) {
        if ($line -cnotmatch '^([a-fA-F0-9]{64})  (?:\./)?(.+)$') {
            throw 'Invalid SHA256SUMS format.'
        }
        $name = $Matches[2]
        if ($required -cnotcontains $name -or $digests.ContainsKey($name)) {
            throw 'Unknown or duplicate SHA256SUMS entry.'
        }
        $digests[$name] = $Matches[1]
    }
    foreach ($name in $required) {
        if (!$digests.ContainsKey($name)) { throw "Missing SHA-256 for $name." }
        $file = Join-Path $root $name
        if (!(Test-Path -LiteralPath $file -PathType Leaf) -or
            (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ine $digests[$name]) {
            throw "Kit verification failed for $name. Nothing was started."
        }
    }
    return $digests
}

function Write-RoutesmithVerification([string]$Message) {
    $line = [DateTime]::UtcNow.ToString('u') + '  ' + $Message
    [IO.File]::AppendAllText($report, $line + [Environment]::NewLine)
    Write-Host $line
}

function Invoke-RoutesmithNativeChecks {
    $binary = Resolve-RoutesmithExecutable -Path (Join-Path $root $smoke) -Digest $digests[$smoke]
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.WorkingDirectory = Split-Path -LiteralPath $binary
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardError = $true
    foreach ($key in @($start.EnvironmentVariables.Keys)) {
        if ($key -match '^(ACTIONS_|GITHUB_|GH_|WEBVIEW2_|ROUTESMITH_)') {
            $start.EnvironmentVariables.Remove($key)
        }
    }
    $start.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path ([IO.Path]::GetTempPath()) ("routesmith-smoke-" + [guid]::NewGuid())
    $start.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--disable-background-networking'
    $start.EnvironmentVariables['ROUTESMITH_NATIVE_ACCEPTANCE'] = '1'
    $process = [Diagnostics.Process]::Start($start)
    try {
        $messages = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit(540000)) {
            throw 'The native WebView test exceeded 540 seconds.'
        }
        if (!$messages.Wait(5000)) { throw 'Timed out collecting native WebView results.' }
        $lines = $messages.Result -split '\r?\n'
        foreach ($line in $lines) {
            if ($line -match '^(Offline WebView|Testing WebView)') {
                Write-RoutesmithVerification $line
            }
        }
        if ($process.ExitCode -ne 0) { throw "Native WebView exit code $($process.ExitCode)." }
        # Closing the window early may yield a clean process exit.
        if ($lines -cnotcontains 'Offline WebView smoke test reached step 9' -or
            $lines -cnotcontains 'Offline WebView: 12/12 layout cases passed') {
            throw 'The native test closed before confirming all nine steps and 12 layouts.'
        }
        foreach ($viewport in @('1440 x 940', '1280 x 800', '1024 x 720')) {
            foreach ($units in @('metric', 'imperial')) {
                foreach ($scale in @(100, 150)) {
                    $expected = "Testing WebView $viewport, $units, $scale% text"
                    if ($lines -cnotcontains $expected) { throw "Missing layout report for $expected" }
                }
            }
        }
        Write-RoutesmithVerification 'Native WebView confirmed nine steps, 12 layouts and exit code 0.'
    } finally {
        if (!$process.HasExited) { $process.Kill() }
        $process.Dispose()
    }
}

$digests = Confirm-RoutesmithKit
. (Join-Path $root 'scripts/ci/windows-webview.ps1')
Assert-RoutesmithWindows11
$report = Join-Path ([IO.Path]::GetTempPath()) ("Routesmith-verification-" + [guid]::NewGuid() + ".txt")
[IO.File]::Open($report, [IO.FileMode]::CreateNew).Dispose()
Write-Host "Verification report: $report"
$phase = 'Installation and removal'
try {
    Write-RoutesmithVerification "All $($required.Count) files match SHA256SUMS."
    Write-RoutesmithVerification 'The NVDA and high-contrast title bar checks require a manual walkthrough.'
    Write-RoutesmithVerification 'Checking current-user setup, WebView2 launch, removal and retained data.'
    $setupParameters = @{
        DisposableWindows11 = $true
        InstallerPath = Join-Path $root $installer
        ExpectedSha256 = $digests[$installer]
    }
    & (Join-Path $root 'scripts/ci/install-smoke.ps1') @setupParameters 6>&1 |
        ForEach-Object { Write-RoutesmithVerification ([string]$_) }

    # Install-smoke verifies that the profile started clean and that the
    # installer left no registration. Only then create a temporary test task.
    $phase = 'Task Scheduler'
    Write-RoutesmithVerification 'Checking a temporary task without running its action.'
    $schedulerParameters = @{
        DisposableWindows11 = $true
        TaskSha256 = $digests['scripts/ci/task.ps1']
    }
    & (Join-Path $root 'scripts/ci/windows-scheduler.ps1') @schedulerParameters 6>&1 |
        ForEach-Object { Write-RoutesmithVerification ([string]$_) }

    $phase = 'Windows UI Automation'
    Write-RoutesmithVerification 'Checking the offline preview through Windows UI Automation.'
    $previewParameters = @{
        PreviewPath = Join-Path $root $preview
        PreviewSha256 = $digests[$preview]
    }
    & (Join-Path $root 'scripts/ci/windows-accessibility.ps1') @previewParameters 6>&1 |
        ForEach-Object { Write-RoutesmithVerification ([string]$_) }

    $phase = 'Native WebView'
    Write-RoutesmithVerification 'Checking the offline workflow and 12 native WebView layouts.'
    Invoke-RoutesmithNativeChecks
    Write-RoutesmithVerification 'Automated checks passed. Complete the manual NVDA and high-contrast title bar checks.'
} catch {
    Write-RoutesmithVerification "FAILED during $phase. $($_.Exception.Message)"
    throw
} finally {
    Write-Host "Verification report: $report"
}
