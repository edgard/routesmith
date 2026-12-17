[CmdletBinding(DefaultParameterSetName = 'Build')]
param(
    [Parameter(ParameterSetName = 'Build')][switch]$BuildFromSource,
    [Parameter(ParameterSetName = 'Preview')][string]$PreviewPath,
    [Parameter(ParameterSetName = 'Preview')][string]$PreviewSha256
)

# Exercise the native WebView2 accessibility provider without global input
# or changes to Narrator or desktop preferences.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\windows-webview.ps1"
if ($PSCmdlet.ParameterSetName -eq 'Preview') {
    Assert-RoutesmithWindows11
    $executable = Resolve-RoutesmithExecutable -Path $PreviewPath -Digest $PreviewSha256
} else {
    # Build without the automatic smoke driver. Only start the freshly reported
    # executable, even when a different build already exists in target/debug.
    $build = cargo build --frozen -p routesmith-desktop --bin routesmith-desktop --features 'synthetic,custom-protocol' --message-format json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'Synthetic desktop build failed.' }
    $artifacts = @(
        foreach ($line in $build) {
            if ($line -notmatch 'routesmith-desktop') { continue }
            $message = $line | ConvertFrom-Json
            if ($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'routesmith-desktop' -and
                $message.executable -and $message.features -contains 'synthetic' -and
                $message.features -contains 'custom-protocol' -and $message.features -notcontains 'smoke') {
                $message.executable
            }
        }
    )
    if ($artifacts.Count -ne 1) { throw 'Expected one offline desktop executable.' }
    $executable = $artifacts[0]
}
Initialize-RoutesmithWebView
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

function Wait-RoutesmithControl {
    param([string[]]$Names, [System.Windows.Automation.ControlType]$Role = [System.Windows.Automation.ControlType]::Button)
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $window = $null
    $scrolled = $false
    do {
        $app.Refresh()
        if ($app.HasExited) { throw "Offline desktop exited with code $($app.ExitCode)." }
        $handle = $app.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero) {
            try {
                # The document lives in a WebView2 child process. Anchor the
                # search to the host's own HWND instead of scanning the desktop.
                $window = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
                if ($window.Current.ProcessId -ne $app.Id) { throw 'Unexpected window owner.' }
                foreach ($name in $Names) {
                    $match = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@(
                        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Role)
                        [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, $name)
                    ))
                    $element = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $match)
                    if (!$element -or !$element.Current.IsEnabled -or !$element.Current.IsKeyboardFocusable) {
                        continue
                    }
                    if ($element.Current.IsOffscreen) {
                        # A compact desktop can put a control inside a scroll pane.
                        # Require a fresh, visible match after scrolling it into view.
                        $scroll = $null
                        if (!$scrolled -and $element.TryGetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern, [ref]$scroll)) {
                            $scroll.ScrollIntoView()
                            $scrolled = $true
                        }
                        continue
                    }
                    Write-Host "Found $($Role.ProgrammaticName) '$name'"
                    return $element
                }
            } catch [System.Windows.Automation.ElementNotAvailableException] {
                # The document was replaced while reading the tree.
            } catch [System.Runtime.InteropServices.COMException] {
                # The WebView2 provider may still be attaching.
            }
        }
        Start-Sleep -Milliseconds 200
    } while ($timer.Elapsed.TotalSeconds -lt 30)
    if ($window) {
        # Restrict diagnostics to the offline fixture's controls in our HWND.
        $type = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Role)
        $peers = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $type)
        Write-Host "Offline window has $($peers.Count) controls of type $($Role.ProgrammaticName)."
        foreach ($peer in $peers) {
            $info = $peer.Current
            Write-Host "'$($info.Name)' enabled=$($info.IsEnabled) focusable=$($info.IsKeyboardFocusable) offscreen=$($info.IsOffscreen)"
        }
    }
    throw "No ready $($Role.ProgrammaticName) named '$($Names -join ' or ')' in the offline desktop."
}

function Invoke-RoutesmithButton {
    param([string]$Name, [switch]$Navigation)
    $names = @($Name)
    if ($Navigation) { $names += 'Menu' }
    $button = Wait-RoutesmithControl -Names $names
    if ($button.Current.Name -eq 'Menu') {
        $button.SetFocus()
        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $button = Wait-RoutesmithControl -Names $Name
    }
    $button.SetFocus()
    $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

$launch = [System.Diagnostics.ProcessStartInfo]::new($executable)
$launch.UseShellExecute = $false
$launch.CreateNoWindow = $true
$launch.WorkingDirectory = Split-Path -LiteralPath $executable
foreach ($key in @($launch.EnvironmentVariables.Keys)) {
    if ($key -match '^(ACTIONS_|GITHUB_|GH_|ROUTESMITH_|WEBVIEW2_)') {
        $launch.EnvironmentVariables.Remove($key)
    }
}
$launch.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--force-renderer-accessibility --disable-background-networking'
$launch.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path ([IO.Path]::GetTempPath()) ("routesmith-uia-" + [guid]::NewGuid())
$app = [System.Diagnostics.Process]::Start($launch)
try {
    Invoke-RoutesmithButton 'Open offline library'
    $null = Wait-RoutesmithControl 'Refresh'
    $null = Wait-RoutesmithControl 'Select River meadows' -Role ([System.Windows.Automation.ControlType]::CheckBox)
    $null = Wait-RoutesmithControl ("View River meadows Road cycling " + [char]0x00b7 + " Tyniec")
    Invoke-RoutesmithButton 'Full Auto' -Navigation
    $null = Wait-RoutesmithControl 'Run Full Auto'
    Invoke-RoutesmithButton 'Library' -Navigation
    Invoke-RoutesmithButton ("Analyze routes" + [char]0x2026)
    Invoke-RoutesmithButton 'Preview suggestions'
    Invoke-RoutesmithButton 'Review 8 routes'
    $null = Wait-RoutesmithControl 'Inspect distance along route' -Role ([System.Windows.Automation.ControlType]::Slider)
    $title = Wait-RoutesmithControl 'Title' -Role ([System.Windows.Automation.ControlType]::CheckBox)
    $toggle = $title.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -ne [System.Windows.Automation.ToggleState]::On) { throw 'Expected a checked title proposal.' }
    $null = Wait-RoutesmithControl 'Apply 3 edits'
    $toggle.Toggle()
    $null = Wait-RoutesmithControl 'Apply 2 edits'
    Write-Host 'Windows UI Automation verified the offline library, Full Auto and a Review draft.'
} finally {
    if (-not $app.HasExited) {
        $null = $app.CloseMainWindow()
        if (-not $app.WaitForExit(5000)) { $app.Kill() }
    }
    $app.Dispose()
}
