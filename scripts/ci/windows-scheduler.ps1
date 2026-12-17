# Windows PowerShell only. Use the actual Task Scheduler COM service on a
# disposable runner or a verified Windows 11 kit's fresh test profile.
[CmdletBinding()]
param([switch]$DisposableWindows11, [string]$TaskSha256)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -cne 'Windows_NT' -or $PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess) {
    throw 'Use 64-bit Windows PowerShell for the Task Scheduler check.'
}
if ($DisposableWindows11) {
    # Verify.ps1 checks every kit file and the disposable installation before
    # reaching this step. Do not expose a standalone local registration path.
    $launcher = [IO.Path]::GetFullPath("$PSScriptRoot\..\..\Verify.ps1")
    if ($MyInvocation.ScriptName -ine $launcher -or $TaskSha256 -notmatch '^[a-fA-F0-9]{64}$') {
        throw 'Use Verify.ps1 -DisposableWindows11 from the verified kit.'
    }
    Assert-RoutesmithWindows11
    $taskHelper = Join-Path $PSScriptRoot 'task.ps1'
    if ((Get-FileHash -LiteralPath $taskHelper -Algorithm SHA256).Hash -ine $TaskSha256) {
        throw 'Task Scheduler helper verification failed. Nothing was registered.'
    }
} else {
    if ($PSBoundParameters.Count -ne 0 -or $env:GITHUB_ACTIONS -cne 'true' -or
        $env:ROUTESMITH_SMOKE_HOST -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or !$env:RUNNER_TEMP) {
        throw 'Use a disposable GitHub-hosted runner or the verified Windows 11 kit.'
    }
    $taskHelper = "$PSScriptRoot\..\..\crates\application\src\schedule\native\task.ps1"
}
. $taskHelper

$scheduler = New-Object -ComObject 'Schedule.Service'
$scheduler.Connect()
$root = $scheduler.GetFolder('\')
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$id = [guid]::NewGuid().ToString('N')
$folderName = "Routesmith-CI-$id"
$taskName = "Test-Daily-$id"
$first = [guid]::NewGuid().ToString('N')
$second = [guid]::NewGuid().ToString('N')
# Neither trigger is due for hours, even across midnight. Never call Run.
# A random argument to whoami is harmless even if scheduling misbehaves.
$worker = Join-Path ([Environment]::SystemDirectory) 'whoami.exe'
$minute = [int][Math]::Floor([DateTime]::Now.TimeOfDay.TotalMinutes)
$early = ($minute + 360) % 1440
$late = ($minute + 720) % 1440

function Assert-RoutesmithRegistration([string]$Operation, [string]$Revision, [int]$At, [string]$Expected) {
    $request = [pscustomobject]@{
        operation = $Operation
        worker = $worker
        revision = $Revision
        minute = $At
    }
    try {
        $actual = Invoke-RoutesmithTaskRegistration $scheduler $folder $taskName $sid $request
    } catch {
        if ($Expected -in @('Registration conflict', 'Unowned task') -and $_.Exception.Message -ceq $Expected) {
            Write-Host "Rejected $Operation as expected ($Expected)."
            return
        }
        throw
    }
    if ($actual -isnot [string] -or $actual -cne $Expected) {
        throw "Unexpected $Operation result. Expected '$Expected', got '$actual'."
    }
    Write-Host "Verified $Operation ($actual)."
}

function Assert-RoutesmithNextRun([int]$At) {
    $expected = [DateTime]::Today.AddMinutes($At)
    if ($expected -le [DateTime]::Now) { $expected = $expected.AddDays(1) }
    $actual = $folder.GetTask($taskName).NextRunTime
    if ($actual -ne $expected) { throw "Expected next local run $expected, got $actual." }
}

# CreateFolder fails on collision. Only clean up a folder we created, and
# never remove a registration outside this single unpredictable task path.
$folder = $root.CreateFolder($folderName, $null)
try {
    if ($folder.Path -cne "\$folderName" -or $folder.GetTasks(1).Count -ne 0) {
        throw 'Expected a new, empty task folder.'
    }
    Assert-RoutesmithRegistration inspect $first $early Absent
    Assert-RoutesmithRegistration install $first $early Active
    Assert-RoutesmithRegistration inspect $first $early Active
    Assert-RoutesmithNextRun $early
    Assert-RoutesmithRegistration install $second $late 'Registration conflict'
    Assert-RoutesmithRegistration inspect $first $late Inactive
    $registered = $folder.GetTask($taskName)
    $registered.Enabled = $false
    Assert-RoutesmithRegistration inspect $first $early Inactive
    Assert-RoutesmithRegistration remove $first $early Absent
    Assert-RoutesmithRegistration inspect $first $early Absent

    Assert-RoutesmithRegistration install $second $late Active
    Assert-RoutesmithRegistration inspect $first $early 'Unowned task'
    Assert-RoutesmithRegistration remove $first $early 'Unowned task'
    Assert-RoutesmithRegistration inspect $second $late Active
    Assert-RoutesmithNextRun $late
    Assert-RoutesmithRegistration remove $second $late Absent
    Assert-RoutesmithRegistration inspect $second $late Absent
    if ($folder.GetTasks(1).Count -ne 0) { throw 'Registration was left behind.' }
} finally {
    # Also handle registration succeeding but a subsequent assertion failing.
    # The worker, name and both revisions are confined to this invocation.
    foreach ($remaining in $folder.GetTasks(1)) {
        if ($remaining.Name -ceq $taskName -and
            $remaining.Definition.Actions.Count -eq 1 -and
            $remaining.Definition.Actions.Item(1).Path -eq $worker -and
            $remaining.Definition.Actions.Item(1).Arguments -cin @($first, $second)) {
            $folder.DeleteTask($taskName, 0)
        }
    }
    $root.DeleteFolder($folderName, 0)
}
Write-Host 'Verified native task registration, disable, reschedule, stale ownership and removal.'
