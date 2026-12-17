# A private NVDA process observes focus on the synthetic WebView2 window.
# Verify generated speech sequences before synthesis. No microphone, global
# keystrokes, installation, screen reader flag or raw desktop logs in CI.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:ROUTESMITH_SMOKE_HOST -cne 'github-hosted' -or
    $env:RUNNER_OS -cne 'Windows' -or !$env:RUNNER_TEMP -or $env:OS -cne 'Windows_NT' -or
    $PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess -or
    [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
    throw 'Run this check only in a disposable GitHub-hosted Windows desktop.'
}

function Assert-NoExistingReader {
    # NVDA can replace a running instance. Never start it on such a host or
    # where a registered NVDA installation participates in Ease of Access.
    if ((Get-Process -Name nvda,nvda_noUIAccess,nvda_uiAccess,nvda_service,Narrator -ErrorAction SilentlyContinue) -or
        (Test-Path -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility\ATs\nvda_nvda_v1')) {
        throw 'A screen reader is already running or NVDA is installed.'
    }
}

function Assert-ReaderSignature([string]$Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or !$signature.SignerCertificate -or
        $signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -ine 'NV Access Limited') {
        throw 'The NV Access signature or publisher did not verify.'
    }
}

function Start-ReaderProcess([string]$Path, [string]$Options) {
    $info = [Diagnostics.ProcessStartInfo]::new($Path)
    $info.UseShellExecute = $false
    $info.WorkingDirectory = Split-Path -LiteralPath $Path
    $info.Arguments = '--minimal --no-sr-flag --disable-addons --lang=en --config-path="' + $config + '" ' + $Options
    foreach ($key in @($info.EnvironmentVariables.Keys)) {
        if ($key -match '^(ACTIONS_|GITHUB_|GH_|WEBVIEW2_|ROUTESMITH_)') {
            $info.EnvironmentVariables.Remove($key)
        }
    }
    foreach ($key in @('HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY')) {
        $info.EnvironmentVariables[$key] = 'http://127.0.0.1:9'
    }
    $info.EnvironmentVariables['NO_PROXY'] = '127.0.0.1,localhost,::1'
    $info.EnvironmentVariables['TEMP'] = $work
    $info.EnvironmentVariables['TMP'] = $work
    Assert-NoExistingReader
    return [Diagnostics.Process]::Start($info)
}

function Read-ReaderLog {
    if ($reader.HasExited) { throw "Portable NVDA exited with code $($reader.ExitCode)." }
    if (!(Test-Path -LiteralPath $speechLog)) { return '' }
    $file = [IO.File]::Open($speechLog, 'Open', 'Read', 'ReadWrite')
    try {
        $text = [IO.StreamReader]::new($file, [Text.Encoding]::UTF8)
        try { return $text.ReadToEnd() } finally { $text.Dispose() }
    } finally { $file.Dispose() }
}

# NVDA 2026.3.2 source/speech/speech.py logs "Speaking %r" via log.io.
# Match only a fresh NVDA speech record, never a UIA label, debug event,
# control dump or earlier mention of the same name.
function Test-Announcement([string]$Log, [int]$Offset, [string]$Name, [string]$Role) {
    if ($Log.Length -lt $Offset) { throw 'The NVDA log was replaced during verification.' }
    $pattern = '(?m)^IO - speech[^\r\n]*\r?\nSpeaking \[([^\r\n]*)\]\r?$'
    foreach ($entry in [regex]::Matches($Log.Substring($Offset), $pattern)) {
        $words = $entry.Groups[1].Value -replace '\s+', ' '
        if ($words.Contains($Name) -and $words -match $Role) { return $true }
    }
    return $false
}

function Wait-ReaderIdle {
    # WebView2 can expose the next page before NVDA processes the events
    # from closing its navigation drawer. Separate these focus transitions.
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $offset = (Read-ReaderLog).Length
        Start-Sleep -Milliseconds 500
        if (!(Test-Announcement (Read-ReaderLog) $offset '' '.')) { return }
    } while ($timer.Elapsed.TotalSeconds -lt 4)
    throw 'NVDA kept announcing changes while the offline page was settling.'
}

function Wait-Announcement([int]$Offset, [string]$Name, [string]$Role = '\bbutton\b', [string]$RefocusFrom) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $log = Read-ReaderLog
        if (Test-Announcement $log $Offset $Name $Role) {
            # Print only the expected offline control name. The raw log is
            # local to this process and removed after the disposable run.
            $speechChecks.Count += 1
            Write-Host "NVDA speech verified for '$Name'."
            return
        }
        # A newly mounted button can miss its first focus event in the
        # WebView accessibility tree. Try one fresh transition from another
        # button on that page. Never retry a toggle, invocation or dialog.
        if ($RefocusFrom -and $timer.Elapsed.TotalSeconds -ge 4) {
            Write-Host "Repeating the focus transition to '$Name' from '$RefocusFrom'."
            $anchor = Wait-RoutesmithControl $RefocusFrom
            $anchor.SetFocus()
            Wait-ReaderIdle
            if (!$anchor.Current.HasKeyboardFocus) { throw "Could not move focus to '$RefocusFrom'." }
            $target = Wait-RoutesmithControl $Name
            $offset = (Read-ReaderLog).Length
            $target.SetFocus()
            $RefocusFrom = $null
            continue
        }
        Start-Sleep -Milliseconds 125
    } while ($timer.Elapsed.TotalSeconds -lt 15)
    $anySpeech = Test-Announcement $log $Offset '' '.'
    $hasName = Test-Announcement $log $Offset $Name '.'
    $hasRole = Test-Announcement $log $Offset '' $Role
    throw "No fresh NVDA speech sequence for '$Name'. Speech=$anySpeech Name=$hasName Role/State=$hasRole."
}

function Confirm-SpokenButton([string]$Name, [switch]$Press, [string]$RefocusFrom) {
    $element = Wait-RoutesmithControl $Name
    Wait-ReaderIdle
    $offset = (Read-ReaderLog).Length
    $element.SetFocus()
    Wait-Announcement $offset $Name -RefocusFrom $RefocusFrom
    if (!$element.Current.HasKeyboardFocus) { throw "Focus left '$Name'." }
    if ($Press) { $element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
}

# Called only from the Build parameter set of windows-accessibility.ps1, with
# the same HWND-scoped UIA helpers and the freshly built synthetic executable.
function Invoke-RoutesmithSpeechCheck {
    Invoke-RoutesmithButton 'Open offline library'
    $null = Wait-RoutesmithControl 'Refresh'
    Confirm-SpokenButton ("View River meadows Road cycling " + [char]0x00b7 + " Tyniec")
    Invoke-RoutesmithButton 'Settings' -Navigation
    Confirm-SpokenButton 'Automation' -Press -RefocusFrom 'Open library'
    Confirm-SpokenButton 'How it works'
    Invoke-RoutesmithButton 'Full Auto' -Navigation
    Confirm-SpokenButton 'Run Full Auto' -RefocusFrom 'Manage automation'
    Invoke-RoutesmithButton 'Library' -Navigation
    Confirm-SpokenButton ("Analyze routes" + [char]0x2026) -Press -RefocusFrom 'Refresh'
    Confirm-SpokenButton 'Preview suggestions' -Press
    Invoke-RoutesmithButton 'Review 8 routes'
    $null = Wait-RoutesmithControl 'Inspect distance along route' -Role ([System.Windows.Automation.ControlType]::Slider)
    $title = Wait-RoutesmithControl 'Title' -Role ([System.Windows.Automation.ControlType]::CheckBox)
    Wait-ReaderIdle
    $offset = (Read-ReaderLog).Length
    $title.SetFocus()
    Wait-Announcement $offset 'Title' '(?=.*\bcheck\s*box\b)(?=.*(?<!not )\bchecked\b)'
    $toggle = $title.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if (!$title.Current.HasKeyboardFocus -or $toggle.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) {
        throw 'Expected a focused, checked Title proposal.'
    }
    $offset = (Read-ReaderLog).Length
    $toggle.Toggle()
    Wait-Announcement $offset 'not checked' '\bnot checked\b'
    if (!$title.Current.HasKeyboardFocus -or $toggle.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::Off) {
        throw 'The Title proposal did not stay focused and unchecked.'
    }
    $null = Wait-RoutesmithControl 'Apply 2 edits'
    Confirm-SpokenButton 'Apply 2 edits'

    # The dialog and its caller must restore focus themselves. Never send
    # keyboard input to the desktop or invoke the commit action in the dialog.
    $apply = Wait-RoutesmithControl 'Apply 2 edits'
    Wait-ReaderIdle
    $offset = (Read-ReaderLog).Length
    $apply.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $cancel = Wait-RoutesmithControl 'Cancel'
    Wait-Announcement $offset 'Cancel'
    if (!$cancel.Current.HasKeyboardFocus) { throw 'Cancel did not receive focus.' }
    Wait-ReaderIdle
    $offset = (Read-ReaderLog).Length
    $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Announcement $offset 'Apply 2 edits'
    $returned = Wait-RoutesmithControl 'Apply 2 edits'
    if (!$returned.Current.HasKeyboardFocus) { throw 'Cancelling did not return focus to Review.' }
}

# Pin both installer bytes and publisher. Digest from NV Access release assets:
# https://github.com/nvaccess/nvda/releases/expanded_assets/release-2026.3.2
$release = 'https://github.com/nvaccess/nvda/releases/download/release-2026.3.2/nvda_2026.3.2.exe'
$sha256 = 'daf2abfe6f94ba4cb842d39f1a65224a6c6954ad1cb965332d554b70169bd13e'
Assert-NoExistingReader
$work = Join-Path $env:RUNNER_TEMP ("routesmith-speech-" + [guid]::NewGuid())
$null = New-Item -Path $work -ItemType Directory
$reader = $null
try {
    $installer = Join-Path $work 'nvda_2026.3.2.exe'
    Invoke-WebRequest -UseBasicParsing -Uri $release -OutFile $installer -TimeoutSec 120
    if ((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ine $sha256) {
        throw 'NVDA installer SHA-256 mismatch.'
    }
    Assert-ReaderSignature $installer
    $config = Join-Path $work 'config'
    $portable = Join-Path $work 'portable'
    $speechLog = Join-Path $work 'reader.log'
    $null = New-Item -Path $config -ItemType Directory
    # The silent synth uses NVDA's actual speech pipeline without requiring
    # an audio endpoint. Do not claim to verify audio quality on this runner.
    @'
schemaVersion = 25
[general]
saveConfigurationOnExit = False
showWelcomeDialogAtStartup = False
playStartAndExitSounds = False
preventDisplayTurningOff = False
[speech]
synth = silence
[braille]
display = noBraille
[mouse]
enableMouseTracking = False
[virtualBuffers]
autoSayAllOnPageLoad = False
enableOnPageLoad = False
passThroughAudioIndication = False
[update]
autoCheck = False
startupNotification = False
allowUsageStats = False
askedAllowUsageStats = True
[addonStore]
automaticUpdates = disabled
[remote]
enabled = False
'@ | Set-Content -LiteralPath (Join-Path $config 'nvda.ini') -Encoding Ascii
    $bootstrap = Start-ReaderProcess $installer ('--no-logging --create-portable-silent --portable-path="' + $portable + '"')
    try {
        if (!$bootstrap.WaitForExit(90000)) { throw 'Portable NVDA preparation timed out.' }
        if ($bootstrap.ExitCode -ne 0) { throw "Portable NVDA preparation exited with code $($bootstrap.ExitCode)." }
    } finally {
        if (!$bootstrap.HasExited) { $bootstrap.Kill() }
        $bootstrap.Dispose()
    }
    $binary = Join-Path $portable 'nvda.exe'
    Assert-ReaderSignature $binary
    $reader = Start-ReaderProcess $binary ('--log-level=12 --log-file="' + $speechLog + '"')
    $started = [Diagnostics.Stopwatch]::StartNew()
    while ((Read-ReaderLog) -notmatch '(?m)^NVDA initialized\r?$') {
        if ($started.Elapsed.TotalSeconds -gt 40) { throw 'NVDA startup did not complete.' }
        Start-Sleep -Milliseconds 200
    }
    Write-Host 'Verified portable NVDA 2026.3.2. Checking speech text without audio playback.'
    $speechChecks = [pscustomobject]@{ Count = 0 }
    & (Join-Path $PSScriptRoot 'windows-accessibility.ps1') -Nvda
    if ($speechChecks.Count -ne 11) { throw 'The complete NVDA verification did not run.' }
    Write-Host 'Confirmed 11 ordered NVDA speech sequences in the offline library, Settings, Full Auto and Review.'
} finally {
    # Only terminate this exact process, never send a global NVDA quit command.
    if ($reader) {
        if (!$reader.HasExited) { $reader.Kill() }
        $reader.WaitForExit(5000) | Out-Null
        $reader.Dispose()
    }
    # NVDA helper DLLs can be locked briefly during process teardown.
    for ($retry = 0; Test-Path -LiteralPath $work; $retry++) {
        try {
            Remove-Item -LiteralPath $work -Recurse -Force
        } catch {
            if ($retry -ge 10) { throw }
            Start-Sleep -Milliseconds 300
        }
    }
}
