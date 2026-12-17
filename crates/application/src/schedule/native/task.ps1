function Set-RoutesmithDailySchedule($Settings, $Trigger, [DateTime]$When) {
    $Settings.Enabled = $true
    $Settings.StartWhenAvailable = $false
    $Settings.DisallowStartIfOnBatteries = $false
    $Settings.StopIfGoingOnBatteries = $false
    $Settings.RunOnlyIfIdle = $false
    $Settings.RunOnlyIfNetworkAvailable = $false
    $Settings.WakeToRun = $false
    $Settings.MultipleInstances = 2 # TASK_INSTANCES_IGNORE_NEW
    $Trigger.Enabled = $true
    $Trigger.StartBoundary = $When.ToString('yyyy-MM-ddTHH:mm:ss', [cultureinfo]::InvariantCulture)
    $Trigger.DaysInterval = 1
}

function Test-RoutesmithDailySchedule($Registered, [DateTime]$When) {
    $definition = $Registered.Definition
    $settings = $definition.Settings
    if (!$Registered.Enabled -or !$settings.Enabled -or
        $definition.Principal.LogonType -ne 3 -or $definition.Principal.RunLevel -ne 0 -or
        $settings.StartWhenAvailable -ne $false -or
        $settings.DisallowStartIfOnBatteries -ne $false -or
        $settings.StopIfGoingOnBatteries -ne $false -or
        $settings.RunOnlyIfIdle -ne $false -or $settings.RunOnlyIfNetworkAvailable -ne $false -or
        $settings.WakeToRun -ne $false -or $settings.MultipleInstances -ne 2 -or
        $definition.Triggers.Count -ne 1) { return $false }

    $trigger = $definition.Triggers.Item(1)
    if ($trigger.Type -ne 2 -or !$trigger.Enabled -or $trigger.DaysInterval -ne 1 -or
        $trigger.Repetition.Interval -or $trigger.EndBoundary) { return $false }
    if ($trigger.RandomDelay) {
        try {
            if ([Xml.XmlConvert]::ToTimeSpan($trigger.RandomDelay) -ne [TimeSpan]::Zero) { return $false }
        } catch { return $false }
    }

    # A local calendar trigger has no UTC suffix or offset. An older anchor
    # remains valid, and today's trigger may still be ahead of the current time.
    $anchor = [DateTime]::MinValue
    if (![DateTime]::TryParseExact($trigger.StartBoundary, 'yyyy-MM-ddTHH:mm:ss',
            [cultureinfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$anchor)) {
        return $false
    }
    return $anchor.Date -le $When.Date -and $anchor.TimeOfDay -eq $When.TimeOfDay
}

# Only the caller supplies the COM folder and task name. The desktop entry
# point below always targets the current user's fixed name in the root.
function Invoke-RoutesmithTaskRegistration($scheduler, $folder, $name, $sid, $request) {
    $marker = 'Routesmith Desktop daily sync ' + $request.revision
    $when = [DateTime]::Today.AddMinutes([double]$request.minute)
    $registered = $null
    try {
        $registered = $folder.GetTask($name)
    } catch {
        # HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND) is the only proven absence.
        if ($_.Exception.GetBaseException().HResult -ne -2147024894) { throw }
    }

    if ($request.operation -eq 'install') {
        if ($registered -or !$request.worker -or !$request.revision) { throw 'Registration conflict' }
        $definition = $scheduler.NewTask(0)
        $definition.RegistrationInfo.Description = $marker
        $definition.Principal.UserId = $sid
        $definition.Principal.LogonType = 3 # TASK_LOGON_INTERACTIVE_TOKEN
        $definition.Principal.RunLevel = 0
        $trigger = $definition.Triggers.Create(2) # TASK_TRIGGER_DAILY
        Set-RoutesmithDailySchedule $definition.Settings $trigger $when
        $action = $definition.Actions.Create(0) # TASK_ACTION_EXEC
        $action.Path = $request.worker
        $action.Arguments = $request.revision
        # TASK_CREATE refuses a colliding registration. No password or elevation.
        $registered = $folder.RegisterTaskDefinition($name,$definition,2,$sid,$null,3)
    }
    if (!$registered) {
        return 'Absent'
    }

    $definition = $registered.Definition
    $owner = $definition.Principal.UserId
    if ($owner -and $owner -notlike 'S-1-*') {
        $account = [System.Security.Principal.NTAccount]::new($owner)
        $owner = $account.Translate([System.Security.Principal.SecurityIdentifier]).Value
    }
    if ($owner -ne $sid -or !$request.revision -or $definition.RegistrationInfo.Description -cne $marker -or
        $definition.Actions.Count -ne 1 -or $definition.Actions.Item(1).Type -ne 0 -or
        $definition.Actions.Item(1).Path -ne $request.worker -or
        $definition.Actions.Item(1).Arguments -cne $request.revision) {
        throw 'Unowned task'
    }
    if ($request.operation -eq 'remove') {
        $folder.DeleteTask($name,0)
        return 'Absent'
    }
    if (Test-RoutesmithDailySchedule $registered $when) {
        'Active'
    } else {
        'Inactive'
    }
}

# Dot-sourcing exports only the helpers. The native adapter runs
# the script with -Command and supplies the request through standard input.
if ($MyInvocation.InvocationName -eq '.') { return }

$ErrorActionPreference = 'Stop'
# A windowless worker has redirected standard input but no console code page.
$reader = [System.IO.StreamReader]::new([Console]::OpenStandardInput(), [System.Text.Encoding]::UTF8)
$request = $reader.ReadToEnd() | ConvertFrom-Json

if ($request.operation -eq 'notify') {
    $null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
    $null = [Windows.UI.Notifications.ToastNotification, Windows.UI.Notifications, ContentType = WindowsRuntime]
    $xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(4)
    $xml.GetElementsByTagName('text').Item(0).InnerText = $request.message
    $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
    [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('org.routesmith.desktop').Show($toast)
    'Active'
    exit 0
}

$scheduler = New-Object -ComObject 'Schedule.Service'
$scheduler.Connect()
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$name = 'RoutesmithDesktop-Daily-' + $sid
Invoke-RoutesmithTaskRegistration $scheduler ($scheduler.GetFolder('\')) $name $sid $request
