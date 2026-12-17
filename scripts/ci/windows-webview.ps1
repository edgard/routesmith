# Shared by the hosted checks and the Windows 11 acceptance kit. Loading the
# helper alone does not download, run, install or register anything.
function Assert-RoutesmithWindows11 {
    if ($env:OS -ne 'Windows_NT' -or ![Environment]::Is64BitProcess -or
        $env:PROCESSOR_ARCHITECTURE -ne 'AMD64' -or $env:PROCESSOR_ARCHITEW6432 -or
        ![Environment]::UserInteractive -or [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
        throw 'Open 64-bit Windows PowerShell in a signed-in Windows 11 x64 desktop.'
    }
    $os = Get-CimInstance Win32_OperatingSystem
    $processor = Get-CimInstance Win32_Processor | Select-Object -First 1
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if ($processor.Architecture -ne 9 -or $os.ProductType -ne 1 -or [int]$os.BuildNumber -lt 22000 -or
        $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Use an unelevated Windows 11 client session in a disposable profile.'
    }
    Write-Host "Testing $($os.Caption) x64, build $($os.BuildNumber)."
}

function Resolve-RoutesmithExecutable([string]$Path, [string]$Digest) {
    if (!$Path -or $Digest -notmatch '^[A-Fa-f0-9]{64}$') {
        throw 'Provide a local executable and its trusted SHA-256 digest.'
    }
    $item = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($item -isnot [System.IO.FileInfo] -or $item.Extension -ine '.exe' -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.FullName.StartsWith('\\')) {
        throw 'Choose a regular local executable from the verified kit.'
    }
    if ((Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash -ine $Digest) {
        throw 'The executable does not match the trusted digest. Nothing was started.'
    }
    Write-Host "Verified $($item.Name) SHA-256 $Digest"
    return $item.FullName
}

function Get-RoutesmithWebViewVersion {
    # Microsoft Evergreen detection for 64-bit Windows (machine or user).
    # https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution
    $client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($path in @("HKLM:\SOFTWARE\WOW6432Node\$client", "HKCU:\Software\$client")) {
        $raw = Get-ItemPropertyValue -LiteralPath $path -Name 'pv' -ErrorAction SilentlyContinue
        $version = [version]'0.0.0.0'
        if ($raw -and [version]::TryParse([string]$raw, [ref]$version) -and $version -gt [version]'0.0.0.0') {
            return $version
        }
    }
}

function Initialize-RoutesmithWebView([switch]$InstallOnHostedRunner) {
    if ($env:OS -ne 'Windows_NT' -or ![Environment]::Is64BitProcess) {
        throw 'WebView2 checks require 64-bit Windows PowerShell.'
    }
    $version = Get-RoutesmithWebViewVersion
    if (!$version) {
        # The Edge Updater can promote per-user installs to machine-wide.
        # Never bootstrap on a test device outside the disposable CI runner.
        if (!$InstallOnHostedRunner -or $env:GITHUB_ACTIONS -cne 'true' -or
            $env:ROUTESMITH_SMOKE_HOST -cne 'github-hosted' -or
            $env:RUNNER_OS -cne 'Windows' -or !$env:RUNNER_TEMP) {
            throw 'Microsoft WebView2 Evergreen is missing. Use a disposable profile on a device with WebView2.'
        }
        $bootstrap = Join-Path $env:RUNNER_TEMP ("WebView2-" + [guid]::NewGuid() + ".exe")
        try {
            Invoke-WebRequest -UseBasicParsing -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $bootstrap
            $signed = Get-AuthenticodeSignature -LiteralPath $bootstrap
            if ($signed.Status -ne 'Valid' -or !$signed.SignerCertificate -or
                $signed.SignerCertificate.Subject -notmatch '(^|,\s*)CN=Microsoft Corporation(,|$)' -or
                $signed.SignerCertificate.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)') {
                throw 'Microsoft WebView2 bootstrapper signature or publisher verification failed.'
            }
            $setup = Start-Process -FilePath $bootstrap -ArgumentList '/silent', '/install' -Wait -PassThru
            if ($setup.ExitCode -ne 0) { throw "WebView2 setup exited with code $($setup.ExitCode)." }
        } finally {
            if (Test-Path -LiteralPath $bootstrap) { Remove-Item -LiteralPath $bootstrap }
        }
        $version = Get-RoutesmithWebViewVersion
        if (!$version) { throw 'Evergreen did not register a usable WebView2 runtime.' }
    }
    Write-Host "WebView2 Evergreen $version"
}
