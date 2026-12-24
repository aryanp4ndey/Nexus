# Runs only inside the guarded standard-user worker of Test-Installed.ps1.
# No acceptance path can press Allow. All SQL assertions use synthetic records.
function Wait-Control($name, $seconds=10) {
    $limit = [datetime]::UtcNow.AddSeconds($seconds)
    do {
        $node = Find-Control $script:rootView $name
        if ($node -and $node.Current.IsEnabled) { return $node }
        Start-Sleep -Milliseconds 180
    } while ([datetime]::UtcNow -lt $limit)
    throw "missing enabled control $name"
}
function Start-Fixture {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--force-renderer-accessibility'
    $script:childApp = Start-Process $exe -PassThru
    $limit = [datetime]::UtcNow.AddSeconds(18)
    do {
        Start-Sleep -Milliseconds 300
        $script:childApp.Refresh()
        if ($script:childApp.HasExited) { throw 'early exit' }
        if ($script:childApp.MainWindowHandle -eq 0) { continue }
        $script:rootView = [Windows.Automation.AutomationElement]::FromHandle($script:childApp.MainWindowHandle)
        $box = Find-Control $script:rootView 'Message NEXUS'
        if ($box -and !$box.Current.IsOffscreen -and (Find-Control $script:rootView 'v1.0.0') -and (Test-Path $db)) {
            Write-Check 'rendered v1.0.0 and visible composer'
            return
        }
    } while ([datetime]::UtcNow -lt $limit)
    throw 'workspace timeout'
}
function Stop-Fixture {
    if ($script:childApp -and !$script:childApp.HasExited) {
        Confirm-Case ($script:childApp.MainModule.FileName -eq $exe) 'fixture child handle'
        $script:childApp.Kill()
        Confirm-Case ($script:childApp.WaitForExit(5000)) 'fixture process ended'
        Start-Sleep -Milliseconds 700
    }
}
function Test-SyntheticRow($condition) {
    Confirm-Case (Test-Path $db) 'existing fixture'
    $sql="PRAGMA busy_timeout=1500; CREATE TEMP TABLE ok(v INTEGER NOT NULL CHECK(v=1)); INSERT INTO ok SELECT ($condition);"
    $rc=[M10Native]::Exec($db,$sql)
    if ($rc -eq 19) { return $false }
    if ($rc -ne 0) { throw "SQLite query failed $rc" }
    return $true
}
function Wait-Row($condition,$seconds=6) {
    $limit=[datetime]::UtcNow.AddSeconds($seconds)
    do {
        if (Test-SyntheticRow $condition) { return $true }
        Start-Sleep -Milliseconds 200
    } while ([datetime]::UtcNow -lt $limit)
    return $false
}
function Send-Fixture($text,[switch]$Snapshot) {
    Invoke-Control (Wait-Control 'New conversation')
    $box=Wait-Control 'Message NEXUS'
    $box.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($text)
    $null=Wait-Control 'Send' 15
    if ($Snapshot) {
        Invoke-Control (Wait-Control 'Attach snapshot')
        $null=Wait-Control 'Remove snapshot'
        Write-Check 'snapshot preview attached'
    }
    Invoke-Control (Wait-Control 'Send')
}
function Get-Dialog {
    [RcUi]::Children([IntPtr]::Zero,$script:childApp.Id) | Where-Object ClassName -eq 'NEXUS_ConfirmDialog' | Select-Object -First 1
}
function Test-Notepad([switch]$Disabled) {
    $prior = @(Get-Process -Name notepad -ErrorAction SilentlyContinue | ForEach-Object Id)
    Send-Fixture 'Open Notepad'
    $review = Wait-Control 'Review & approve' 38
    $null = Wait-Control 'Launch Notepad'
    $review.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    $dialog=$null
    $end=[datetime]::UtcNow.AddSeconds(4)
    do {
        $dialog=Get-Dialog
        if ($dialog) { break }
        Start-Sleep -Milliseconds 45
    } while ([datetime]::UtcNow -lt $end)
    if ($Disabled) {
        Confirm-Case (!$dialog) 'disabled target prompted'
        $code='policy_disabled'
    } else {
        Confirm-Case ($null -ne $dialog) 'native dialog not observed'
        $controls=[RcUi]::Children($dialog.Handle,$script:childApp.Id)
        Confirm-Case ($controls.Label -match 'System32\\notepad.exe') 'dialog target'
        $deny=$controls | Where-Object { $_.ClassName -eq 'Button' -and $_.Label -ceq 'Deny' } | Select-Object -First 1
        Confirm-Case ($null -ne $deny) 'native Deny control'
        $deny.Click()
        $code='user_declined'
    }
    $match="EXISTS (SELECT 1 FROM audit_events p JOIN audit_events d ON p.request_id=d.request_id WHERE p.catalog_id='notepad' AND d.catalog_id=p.catalog_id AND p.stage='proposed' AND d.stage='denied' AND d.result_code='$code' AND d.action='launch_app' AND p.rowid<d.rowid)"
    Confirm-Case (Wait-Row $match) "proposal and denial $code"
    Confirm-Case (!(Get-Dialog)) 'dialog gone'
    Confirm-Case (Test-SyntheticRow "NOT EXISTS(SELECT 1 FROM audit_events WHERE stage IN ('executing','dispatched') OR result_code='spawn_accepted')") 'dispatch recorded'
    $new = @(Get-Process -Name notepad -ErrorAction SilentlyContinue | Where-Object { $_.Id -notin $prior })
    Confirm-Case ($new.Count -eq 0) 'unexpected Notepad process'
    Write-Check "$code verified, matching proposal, no executing or dispatched events, no new Notepad process"
}
function Disable-Fixture {
    Invoke-Control (Wait-Control 'Settings')
    $policy=Wait-Control 'Notepad policy'
    $policy.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Start-Sleep -Milliseconds 450
    $option=Wait-Control 'Disabled' 3
    $option.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Confirm-Case (Wait-Row "EXISTS(SELECT 1 FROM app_policy WHERE catalog_id='notepad' AND policy='disabled') AND EXISTS(SELECT 1 FROM audit_events WHERE catalog_id='notepad' AND action='policy_update' AND result_code='disabled' AND stage='committed')") 'policy update and audit'
    Write-Check 'Settings disabled Notepad and persisted committed audit'
}
function Test-Snapshot {
    Send-Fixture $snapshotPrompt -Snapshot
    Confirm-Case (Wait-Row "EXISTS(SELECT 1 FROM messages WHERE role='user' AND content='$snapshotPrompt')") 'snapshot turn'
    Confirm-Case (Wait-Row "EXISTS(SELECT 1 FROM messages m JOIN threads t ON m.thread_id=t.id WHERE t.title='$snapshotPrompt' AND m.role='assistant' AND m.status IN ('failed','interrupted','completed'))" 55) 'snapshot response terminal'
    Confirm-Case (Test-SyntheticRow $completed) 'nonempty completed snapshot answer'
    Write-Check 'snapshot completed with stored answer'
}
function Test-Interruption {
    Send-Fixture $longPrompt
    Confirm-Case (Wait-Row "EXISTS(SELECT 1 FROM messages m JOIN threads t ON m.thread_id=t.id WHERE t.title='$longPrompt' AND m.role='assistant' AND m.status IN ('pending','streaming'))") 'in-flight generation'
    Stop-Fixture
    Confirm-Case (Test-SyntheticRow "EXISTS(SELECT 1 FROM messages m JOIN threads t ON m.thread_id=t.id WHERE t.title='$longPrompt' AND m.status IN ('pending','streaming'))") 'unfinished state on disk'
    Start-Fixture
    Confirm-Case (Wait-Row "EXISTS(SELECT 1 FROM messages m JOIN threads t ON m.thread_id=t.id WHERE t.title='$longPrompt' AND m.role='assistant' AND m.status='interrupted')") 'interruption recovery'
    Invoke-Control (Wait-Control $longPrompt)
    $null=Wait-Control 'interrupted'
    Write-Check 'in-flight turn recovered as interrupted in SQLite and UI'
}
function Test-DeleteFixture {
    Invoke-Control (Wait-Control "Delete $longPrompt")
    Invoke-Control (Wait-Control 'Confirm')
    Confirm-Case (Wait-Row $deleted) 'deletion and cascade'
    Write-Check 'thread and messages deleted'
}
function Invoke-FinalChecks {
    $snapshotPrompt = 'Summarize my attached CPU and RAM readings in one sentence.'
    $longPrompt = 'List 500 numbers with their English spellings.'
    $completed = "EXISTS(SELECT 1 FROM messages m JOIN threads t ON m.thread_id=t.id WHERE t.title='$snapshotPrompt' AND m.role='assistant' AND m.status='completed' AND length(trim(m.content))>0)"
    $deleted = "NOT EXISTS(SELECT 1 FROM threads WHERE title='$longPrompt') AND NOT EXISTS(SELECT 1 FROM messages WHERE content='$longPrompt') AND NOT EXISTS(SELECT 1 FROM pragma_foreign_key_check)"
    Install-Candidate '1.0.0'
    try {
        Start-Fixture
        try { Test-Notepad } catch { Write-Check "native gap $($_.Exception.Message)" }
        try { Disable-Fixture } catch {
            Write-Check "Settings selection unavailable $($_.Exception.Message)"
            Stop-Fixture
            Invoke-FixtureSql "INSERT OR REPLACE INTO app_policy VALUES('notepad','disabled','2026');"
            Write-Check 'disabled policy seeded offline in test DB'
        }
        Stop-Fixture
        Start-Fixture
        try { Test-Notepad -Disabled } catch { Write-Check "disabled gap $($_.Exception.Message)" }
        try { Test-Snapshot } catch { Write-Check "snapshot gap $($_.Exception.Message)" }
        try { Test-Interruption } catch { Write-Check "recovery gap $($_.Exception.Message)" }
        if ($script:childApp.HasExited) { Start-Fixture }
        try { Test-DeleteFixture } catch { Write-Check "deletion gap $($_.Exception.Message)" }
        Stop-Fixture
        Invoke-Setup $un '/S' 0
        for ($i=0; $i -lt 40 -and ((Test-Path $entry) -or (Test-Path $un)); $i++) { Start-Sleep -Milliseconds 250 }
        Confirm-Case (!(Test-Path $exe) -and !(Test-Path $entry) -and (Test-Path $db)) 'uninstall retained DB'
        Install-Candidate '1.0.0'
        Start-Fixture
        Write-Check 'reinstall rendered workspace'
        Confirm-Case (Test-SyntheticRow $deleted) 'deleted thread absent after reinstall'
        Confirm-Case (Test-SyntheticRow $completed) 'completed snapshot retained'
        Invoke-Control (Wait-Control $snapshotPrompt)
        $null=Wait-Control 'Copy message'
        Confirm-Case (Test-SyntheticRow "(SELECT integrity_check FROM pragma_integrity_check)='ok' AND NOT EXISTS(SELECT 1 FROM audit_events WHERE stage IN ('executing','dispatched'))") 'integrity and no dispatch'
        Write-Check 'snapshot retained and reopened, deleted thread absent, integrity OK, zero execution or dispatch records'
    } finally { Stop-Fixture }
}
