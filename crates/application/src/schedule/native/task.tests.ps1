# Windows PowerShell, no Pester dependency. Dot-sourcing imports only the
# definition helpers. The fixture never connects to Task Scheduler.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot\task.ps1"

$when = [DateTime]::new(2026, 12, 17, 8, 2, 0, [DateTimeKind]::Local)
$checks = 0

function New-RoutesmithTaskFixture {
    # Deliberately start with every installed property set incorrectly.
    $settings = [pscustomobject]@{
        Enabled = $false
        StartWhenAvailable = $true
        DisallowStartIfOnBatteries = $true
        StopIfGoingOnBatteries = $true
        RunOnlyIfIdle = $true
        RunOnlyIfNetworkAvailable = $true
        WakeToRun = $true
        MultipleInstances = 0
    }
    $trigger = [pscustomobject]@{
        Type = 2
        Enabled = $false
        StartBoundary = ''
        EndBoundary = ''
        DaysInterval = 7
        Repetition = [pscustomobject]@{ Interval = '' }
        RandomDelay = $null
    }
    Set-RoutesmithDailySchedule $settings $trigger $when
    if ($trigger.StartBoundary -cne '2026-12-17T08:02:00') {
        throw 'Installation did not preserve the local calendar boundary.'
    }
    $triggers = [pscustomobject]@{ Count = 1; Daily = $trigger }
    Add-Member -InputObject $triggers -MemberType ScriptMethod -Name Item -Value {
        param([int]$Index)
        if ($Index -ne 1) { throw 'Unexpected trigger index.' }
        return $this.Daily
    }
    $definition = [pscustomobject]@{
        Principal = [pscustomobject]@{ LogonType = 3; RunLevel = 0 }
        Settings = $settings
        Triggers = $triggers
    }
    return [pscustomobject]@{ Enabled = $true; Definition = $definition }
}

function Assert-RoutesmithSchedule([string]$Case, [bool]$Expected, [scriptblock]$Change) {
    $fixture = New-RoutesmithTaskFixture
    & $Change $fixture $fixture.Definition.Settings $fixture.Definition.Triggers.Daily
    $actual = Test-RoutesmithDailySchedule $fixture $when
    if ($actual -isnot [bool] -or $actual -ne $Expected) {
        throw "Unexpected schedule status for $Case. Expected $Expected, received $actual."
    }
    $script:checks++
}

Assert-RoutesmithSchedule 'freshly installed' $true { return }
Assert-RoutesmithSchedule 'older local anchor' $true {
    param($task, $settings, $trigger)
    $trigger.StartBoundary = '2024-01-03T08:02:00'
}
foreach ($boundary in @(
    '2026-12-18T08:02:00',
    '2099-12-17T08:02:00',
    '2026-12-17T08:02:00Z',
    '2026-12-17T08:02:00+00:00',
    '2026-12-17T08:02:00-03:00',
    '2026-12-17T08:03:00',
    '2026-12-17T08:02:01',
    '2026-02-31T08:02:00',
    '12/17/2026 08:02:00',
    ''
)) {
    Assert-RoutesmithSchedule "changed boundary '$boundary'" $false {
        param($task, $settings, $trigger)
        $trigger.StartBoundary = $boundary
    }
}
foreach ($delay in @('', 'PT0S', 'PT0M')) {
    Assert-RoutesmithSchedule "zero delay '$delay'" $true {
        param($task, $settings, $trigger)
        $trigger.RandomDelay = $delay
    }
}
foreach ($delay in @('PT1S', 'PT30M', 'invalid')) {
    Assert-RoutesmithSchedule "invalid or nonzero delay '$delay'" $false {
        param($task, $settings, $trigger)
        $trigger.RandomDelay = $delay
    }
}
foreach ($condition in @(
    'StartWhenAvailable', 'DisallowStartIfOnBatteries', 'StopIfGoingOnBatteries',
    'RunOnlyIfIdle', 'RunOnlyIfNetworkAvailable', 'WakeToRun'
)) {
    Assert-RoutesmithSchedule $condition $false {
        param($task, $settings)
        $settings.$condition = $true
    }
}
Assert-RoutesmithSchedule 'parallel runs' $false { param($task, $settings) $settings.MultipleInstances = 0 }
Assert-RoutesmithSchedule 'disabled settings' $false { param($task, $settings) $settings.Enabled = $false }
Assert-RoutesmithSchedule 'disabled registration' $false { param($task) $task.Enabled = $false }
Assert-RoutesmithSchedule 'noninteractive token' $false { param($task) $task.Definition.Principal.LogonType = 1 }
Assert-RoutesmithSchedule 'elevated' $false { param($task) $task.Definition.Principal.RunLevel = 1 }
Assert-RoutesmithSchedule 'extra trigger' $false { param($task) $task.Definition.Triggers.Count = 2 }
Assert-RoutesmithSchedule 'disabled trigger' $false { param($task, $settings, $trigger) $trigger.Enabled = $false }
Assert-RoutesmithSchedule 'weekly trigger' $false { param($task, $settings, $trigger) $trigger.Type = 3 }
Assert-RoutesmithSchedule 'skipped days' $false { param($task, $settings, $trigger) $trigger.DaysInterval = 2 }
Assert-RoutesmithSchedule 'repeated trigger' $false { param($task, $settings, $trigger) $trigger.Repetition.Interval = 'PT5M' }
Assert-RoutesmithSchedule 'scheduled end' $false { param($task, $settings, $trigger) $trigger.EndBoundary = '2026-12-19T08:02:00' }
Write-Output "Verified $checks Windows task definitions with no OS registration."
