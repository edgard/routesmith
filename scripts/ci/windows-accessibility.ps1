[CmdletBinding(DefaultParameterSetName = 'Build')]
param(
    [Parameter(ParameterSetName = 'Build')][switch]$BuildFromSource,
    [Parameter(ParameterSetName = 'Build')][switch]$Nvda,
    [Parameter(ParameterSetName = 'Preview')][string]$PreviewPath,
    [Parameter(ParameterSetName = 'Preview')][string]$PreviewSha256
)

# Exercise the native WebView2 accessibility provider without global input
# or changes to Narrator or desktop preferences.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($Nvda -and ($MyInvocation.ScriptName -ine (Join-Path $PSScriptRoot 'windows-speech.ps1') -or
    $env:ROUTESMITH_SMOKE_HOST -cne 'github-hosted' -or $env:GITHUB_ACTIONS -cne 'true')) {
    throw 'The NVDA check requires the disposable hosted speech runner.'
}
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

function Save-RoutesmithHostedWindow {
    # Print only the synthetic host's HWND, including its non-client frame.
    # Never fall back to reading screen pixels if WebView2 cannot be printed.
    try {
        $destination = Join-Path $env:RUNNER_TEMP 'window-windows.png'
        Add-Type -ReferencedAssemblies 'System.Drawing.dll' -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

public static class RoutesmithHostedWindow {
    [StructLayout(LayoutKind.Sequential)]
    private struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr window, out Rect bounds);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] private static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);

    public static Task<byte[]> Start(IntPtr window, uint pid) {
        return Task.Run(() => Capture(window, pid));
    }

    private static byte[] Capture(IntPtr window, uint pid) {
        uint owner;
        Rect bounds;
        if (window == IntPtr.Zero || !GetWindowRect(window, out bounds)) return null;
        int w = bounds.Right - bounds.Left, h = bounds.Bottom - bounds.Top;
        if (w < 700 || h < 500 || w > 6000 || h > 4000) return null;
        using (var image = new Bitmap(w, h, PixelFormat.Format24bppRgb)) {
            using (var graphics = Graphics.FromImage(image)) {
                var dc = graphics.GetHdc();
                try {
                    if (GetWindowThreadProcessId(window, out owner) == 0 || owner != pid) return null;
                    if (!PrintWindow(window, dc, 2)) return null; // PW_RENDERFULLCONTENT
                    if (GetWindowThreadProcessId(window, out owner) == 0 || owner != pid) return null;
                } finally { graphics.ReleaseHdc(dc); }
            }
            // Some graphics drivers return success but leave the WebView blank.
            int low = 765, high = 0;
            for (int y = h / 3; y < h * 9 / 10; y += 9) {
                for (int x = w / 4; x < w * 9 / 10; x += 9) {
                    var c = image.GetPixel(x, y);
                    int sum = c.R + c.G + c.B;
                    low = Math.Min(low, sum);
                    high = Math.Max(high, sum);
                }
            }
            if (high - low < 200) return null;
            using (var bytes = new MemoryStream()) {
                image.Save(bytes, ImageFormat.Png);
                return bytes.ToArray();
            }
        }
    }
}
'@
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited -or $app.MainWindowTitle -cne 'Routesmith') { throw 'Offline window unavailable.' }
        $capture = [RoutesmithHostedWindow]::Start($app.MainWindowHandle, $app.Id)
        if (!$capture.Wait(5000) -or !$capture.Result) { throw 'No rendered WebView2 image was returned.' }
        $file = [IO.File]::Open($destination, [IO.FileMode]::CreateNew)
        try { $file.Write($capture.Result, 0, $capture.Result.Length) } finally { $file.Dispose() }
        Write-Host 'Saved the decorated offline library window.'
    } catch {
        Write-Warning "Offline window image unavailable. $($_.Exception.Message)"
    }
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
if ($Nvda) {
    foreach ($key in @('HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY')) {
        $launch.EnvironmentVariables[$key] = 'http://127.0.0.1:9'
    }
    $launch.EnvironmentVariables['NO_PROXY'] = '127.0.0.1,localhost,::1'
}
$app = [System.Diagnostics.Process]::Start($launch)
try {
    if ($Nvda) {
        Invoke-RoutesmithSpeechCheck
        return
    }
    Invoke-RoutesmithButton 'Open offline library'
    $null = Wait-RoutesmithControl 'Refresh'
    $null = Wait-RoutesmithControl 'Select River meadows' -Role ([System.Windows.Automation.ControlType]::CheckBox)
    $null = Wait-RoutesmithControl ("View River meadows Road cycling " + [char]0x00b7 + " Tyniec")
    if ($PSCmdlet.ParameterSetName -eq 'Build' -and $env:GITHUB_ACTIONS -ceq 'true' -and
        $env:ROUTESMITH_SMOKE_HOST -ceq 'github-hosted' -and $env:RUNNER_OS -ceq 'Windows' -and
        $env:RUNNER_TEMP) {
        Save-RoutesmithHostedWindow
    }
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
