# Windows PowerShell 5.1. Requires explicit approval for temporary accounts.
[CmdletBinding()]
param(
    [ValidateSet('A','B')][string]$Case,
    [string]$ExpectedSid,
    [string]$RunId,
    [switch]$FollowUp,
    [switch]$FinalChecks
)
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$packages = "$repo\src-tauri\target\release\bundle\nsis"
$hashes = @{
    '0.9.0' = '7802C78CE1633DA286B26B6B3FAA8EEBA8ACA4EA7747483DF3B5C1913C013056'
    '1.0.0' = '3D627E0E9A5E0E19F95C8F5776FE39EA6A4369C932D635D227E435AAD8A7810C'
}
function Confirm-Case($ok, $label) {
    if (!$ok) { throw "Failed $label" }
}
function Get-Package($version) {
    $path = "$packages\NEXUS_${version}_x64-setup.exe"
    Confirm-Case ((Get-FileHash -LiteralPath $path).Hash -eq $hashes[$version]) "installer identity $version"
    return $path
}
if (!$Case) {
    Confirm-Case ($admin -and $RunId -cmatch '^[a-f0-9]{10}$') 'approved elevated coordinator and unique run ID'
    foreach ($version in $hashes.Keys) { $null = Get-Package $version }
    $log = "$repo\test-results\m10-$RunId.txt"
    New-Item -ItemType File -Path $log | Out-Null
    function Write-Result($text) { Add-Content -LiteralPath $log -Value $text }
    $failed = $false
    foreach ($letter in 'A','B') {
        if ($FinalChecks -and $letter -eq 'B') { break }
        $name = "NxM10$RunId$letter"
        $profileDir = "$env:SystemDrive\Users\$name"
        Confirm-Case (!(Test-Path $profileDir) -and !(Get-LocalUser -Name $name -ErrorAction SilentlyContinue)) 'unused account'
        $password = ConvertTo-SecureString ("Aa7!" + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
        $user = New-LocalUser -Name $name -Password $password -Description "Temporary NEXUS M10 $letter"
        $finished = $true
        try {
            Write-Result "$letter created $name"
            $users = Get-LocalGroup -SID 'S-1-5-32-545'
            if (!(Get-LocalGroupMember -Group $users | Where-Object SID -eq $user.SID)) {
                Add-LocalGroupMember -Group $users -Member $user
            }
            $cred = [pscredential]::new("$env:COMPUTERNAME\$name",$password)
            $argsList = "-NoProfile -NonInteractive -File `"$PSCommandPath`" -Case $letter -ExpectedSid $($user.SID.Value) -RunId $RunId"
            if ($FollowUp -or $FinalChecks) { $argsList += ' -FollowUp' }
            if ($FinalChecks) { $argsList += ' -FinalChecks' }
            $worker = Start-Process "$PSHOME\powershell.exe" -Credential $cred -LoadUserProfile -WorkingDirectory $env:SystemRoot -ArgumentList $argsList -WindowStyle Hidden -PassThru
            if (!$FinalChecks -and $letter -eq 'A') {
                $signal = "$profileDir\m10-ready.txt"
                for ($j=0; $j -lt 135; $j++) {
                    if ($worker.WaitForExit(1000)) { break }
                    if (Test-Path -LiteralPath $signal) { Write-Result 'A ready for manual verification'; break }
                }
            }
            $finished = $worker.WaitForExit(340000)
            Write-Result "$letter worker finished=$finished"
            $report = "$profileDir\m10-result.txt"
            $lines = @(Get-Content -LiteralPath $report -TotalCount 60)
            $lines | ForEach-Object { Write-Result "$letter $_" }
            if (!$finished -or $lines[-1] -ne 'script complete' -or ($lines -match 'acquired=False|free=False| gap ')) {
                $failed = $true
            }
        } catch {
            Write-Result "$letter coordinator error $($_.Exception.Message)"
            throw
        } finally {
            if (!$finished) { throw 'Worker timeout. Inspect isolated profile before removal.' }
            $sid = $user.SID.Value
            for ($i=0; $i -lt 15; $i++) {
                $profile = Get-CimInstance Win32_UserProfile -Filter "SID='$sid'"
                if (!$profile.Loaded) { break }
                Start-Sleep 1
            }
            if ($profile) {
                Confirm-Case (!$profile.Special -and !$profile.Loaded -and $profile.LocalPath -eq $profileDir -and $profile.SID -eq $sid) 'disposable profile cleanup guard'
                $profile | Remove-CimInstance
            }
            Remove-LocalUser -SID $user.SID
            Write-Result "$letter temporary account removed"
        }
    }
    if ($failed) { throw 'Review incomplete packaged evidence' }
    return
}

Confirm-Case (!$admin -and $identity.User.Value -eq $ExpectedSid -and $RunId -cmatch '^[a-f0-9]{10}$' -and $identity.Name -eq "$env:COMPUTERNAME\NxM10$RunId$Case") 'isolated standard user'
$homePath = [Environment]::GetFolderPath('UserProfile')
Confirm-Case ($homePath -eq "$env:SystemDrive\Users\NxM10$RunId$Case") 'profile root'
function Write-Check($line) { Add-Content -LiteralPath "$homePath\m10-result.txt" -Value $line }
try {
    $env:USERPROFILE = $homePath
    $env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
    $env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
    $env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
    Confirm-Case ($env:LOCALAPPDATA -eq "$homePath\AppData\Local" -and $env:APPDATA -eq "$homePath\AppData\Roaming") 'app data directories'
    $links = @([Environment]::GetFolderPath('Programs'),[Environment]::GetFolderPath('DesktopDirectory')) | ForEach-Object {
        Confirm-Case ($_.StartsWith("$homePath\",[StringComparison]::OrdinalIgnoreCase)) 'per-user shell folders'
        "$_\NEXUS.lnk"
    }
    $dir = "$env:LOCALAPPDATA\NEXUS"
    $exe = "$dir\nexus.exe"
    $un = "$dir\uninstall.exe"
    $data = "$env:LOCALAPPDATA\dev.nexus.workspace"
    $db = "$data\nexus.db"
    $prefs = "$env:APPDATA\dev.nexus.workspace"
    $shortcut = "$prefs\palette-shortcut.txt"
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXUS'
    foreach ($path in (@($dir,$data,$prefs,$entry,'HKCU:\Software\nexus') + $links)) {
        Confirm-Case (!(Test-Path -LiteralPath $path)) 'empty profile'
    }
    $runtime = Get-ItemPropertyValue 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' pv
    Confirm-Case ([version]$runtime -gt [version]'0.0.0.0') 'existing runtime'
    Write-Check "clean profile, WebView2 $runtime"
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class M10Native {
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, uint mod, uint vk);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);
    public static bool Free(uint vk) {
        if (!RegisterHotKey(IntPtr.Zero, 1531, 3, vk)) return false;
        return UnregisterHotKey(IntPtr.Zero, 1531);
    }
    [DllImport("winsqlite3.dll", CharSet=CharSet.Unicode, ExactSpelling=true, CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_open16(string name, out IntPtr db);
    [DllImport("winsqlite3.dll", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_exec(IntPtr db, string sql, IntPtr callback, IntPtr context, IntPtr error);
    [DllImport("winsqlite3.dll", CallingConvention=CallingConvention.Cdecl)]
    static extern int sqlite3_close(IntPtr db);
    public static int Exec(string file, string sql) {
        IntPtr db;
        int rc = sqlite3_open16(file, out db);
        try {return rc == 0 ? sqlite3_exec(db, sql, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero) : rc;}
        finally { sqlite3_close(db); }
    }
}
"@
    . "$PSScriptRoot\PackagedUI.ps1"
    function Invoke-Setup($file,$options,$expected) {
        $proc = Start-Process -FilePath $file -ArgumentList $options -PassThru
        Confirm-Case ($proc.WaitForExit(25000)) 'installer timeout'
        Write-Check "$([IO.Path]::GetFileName($file)) exit $($proc.ExitCode)"
        Confirm-Case ($proc.ExitCode -eq $expected) 'NSIS status'
    }
    function Install-Candidate($version) {
        if (!$FollowUp -and $version -eq '1.0.0' -and !$script:wizardDone) {
            $script:wizardDone = $true
            Invoke-Wizard (Get-Package $version)
        } else { Invoke-Setup (Get-Package $version) '/S' 0 }
        Confirm-Case ((Get-Item $exe).VersionInfo.ProductVersion -eq $version -and (Get-ItemPropertyValue $entry DisplayVersion) -eq $version -and (Test-Path $un)) 'registration'
        $shell = New-Object -ComObject WScript.Shell
        foreach ($link in $links) {
            Confirm-Case ((Test-Path $link) -and $shell.CreateShortcut($link).TargetPath -eq $exe) 'link target'
        }
        Write-Check "$version registered, Start and desktop targets verified"
    }
    function Test-Launch([int]$key,[switch]$Guard) {
        $available = [M10Native]::Free($key)
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--force-renderer-accessibility'
        $app = Start-Process $exe -PassThru
        try {
            for ($i=0; $i -lt 40; $i++) {
                Start-Sleep -Milliseconds 250
                $app.Refresh()
                if ($app.HasExited -or ($app.MainWindowHandle -ne 0 -and (Test-Path $db))) { break }
            }
            Start-Sleep 2
            $app.Refresh()
            Confirm-Case (!$app.HasExited -and $app.MainWindowHandle -ne 0 -and $app.Responding -and (Test-Path $db)) 'responsive window and storage'
            Write-Check "responsive window, DB, hotkey $key acquired=$($available -and ![M10Native]::Free($key))"
            if ($Guard -and !$FollowUp) {
                $before = (Get-FileHash $exe).Hash
                Invoke-Setup (Get-Package '1.0.0') '/S' 2
                Invoke-Setup $un "/S _?=$dir" 2
                Confirm-Case (!$app.HasExited -and $app.Responding -and (Get-FileHash $exe).Hash -eq $before -and (Test-Path $entry)) 'running instance survived'
                Write-Check 'running app survived both guards'
            }
            if ((Get-Item $exe).VersionInfo.ProductVersion -eq '1.0.0') {
                try { Test-Workspace $app -Chat:$Guard }
                catch { Write-Check "workspace gap $($_.InvocationInfo.ScriptLineNumber) $($_.Exception.Message)" }
                if ($Guard) {
                    try { Exit-Workspace $app }
                    catch { Write-Check "exit gap $($_.InvocationInfo.ScriptLineNumber) $($_.Exception.Message)" }
                }
            }
        } finally {
            if (!$app.HasExited) {
                $null = $app.CloseMainWindow()
                if (!$app.WaitForExit(1300)) {
                    # Close hides to tray. Only this child handle may be terminated.
                    Confirm-Case ($app.MainModule.FileName -eq $exe) 'child identity'
                    $app.Kill()
                    Write-Check 'test child terminated after close-to-tray'
                }
                Confirm-Case ($app.WaitForExit(5000)) 'test child exited'
            }
        }
        Confirm-Case (!$available -or [M10Native]::Free($key)) 'hotkey release'
        Write-Check "process gone, hotkey free=$([M10Native]::Free($key))"
    }
    function Invoke-FixtureSql($sql) {
        Confirm-Case (Test-Path $db) 'existing test database'
        $rc = [M10Native]::Exec($db,$sql)
        Confirm-Case ($rc -eq 0) "fixture SQL ($rc)"
    }
    function Test-Retention {
        Confirm-Case ((Get-FileHash $backup).Hash -eq $digest -and [IO.File]::ReadAllText($shortcut) -ceq 'Ctrl+Alt+J') 'backup and shortcut'
        Invoke-FixtureSql @"
CREATE TEMP TABLE ok(v INTEGER NOT NULL CHECK(v=1));
INSERT INTO ok SELECT
 (SELECT count(*) FROM threads WHERE id='t' AND title='Upgrade fixture')=1
 AND (SELECT count(*) FROM messages WHERE thread_id='t' AND ((role='user' AND content='Synthetic question') OR (role='assistant' AND content='Synthetic answer')))=2
 AND (SELECT count(*) FROM preferences WHERE (key='selected_model' AND value_json='"fixture"') OR (key='reduced_motion' AND value_json='true'))=2
 AND (SELECT count(*) FROM app_policy WHERE catalog_id='calculator' AND policy='disabled')=1
 AND (SELECT count(*) FROM audit_events)=1
 AND (SELECT count(*) FROM audit_events WHERE id='e' AND result_code='disabled')=1
 AND (SELECT integrity_check FROM pragma_integrity_check)='ok';
"@
        Write-Check 'DB integrity, thread, messages, settings, policy, audit, backup hash and shortcut retained'
    }
    if ($FinalChecks) {
        . "$PSScriptRoot\FinalChecks.ps1"
        Invoke-FinalChecks
        Write-Check 'script complete'
        return
    }
    if ($Case -eq 'A') {
        Install-Candidate '1.0.0'
        Test-Launch 32 -Guard
    } else {
        Install-Candidate '0.9.0'
        Test-Launch 32
        $null = [IO.Directory]::CreateDirectory($prefs)
        [IO.File]::WriteAllText($shortcut,'Ctrl+Alt+J')
        $null = [IO.Directory]::CreateDirectory("$data\backups")
        $backup = "$data\backups\nexus-backup-2026-000000001.db"
        Invoke-FixtureSql @"
BEGIN;
INSERT INTO threads VALUES ('t','Upgrade fixture','2026','2026',NULL);
INSERT INTO messages VALUES ('u','t',1,'user','Synthetic question',NULL,'completed','2026',NULL);
INSERT INTO messages VALUES ('a','t',2,'assistant','Synthetic answer','fixture','completed','2026',NULL);
INSERT OR REPLACE INTO preferences VALUES ('reduced_motion','true','2026'),('selected_model','"fixture"','2026');
INSERT INTO app_policy VALUES ('calculator','disabled','2026');
INSERT INTO audit_events VALUES ('e','r','2026','settings','policy_update','calculator','committed','disabled');
COMMIT;
VACUUM INTO '$backup';
"@
        $digest = (Get-FileHash $backup).Hash
        Write-Check "synthetic backup $digest"
        Test-Retention
        Install-Candidate '1.0.0'
        Test-Launch 74
        Test-Retention
    }
    if ($Case -eq 'B') { Invoke-Wizard $un -Remove }
    else { Invoke-Setup $un '/S' 0 }
    for ($i=0; $i -lt 40 -and ((Test-Path $entry) -or (Test-Path $un)); $i++) { Start-Sleep -Milliseconds 250 }
    foreach ($path in (@($entry,$exe,$un) + $links)) { Confirm-Case (!(Test-Path $path)) 'uninstall cleanup' }
    Write-Check 'registration, binaries, Start and desktop links removed'
    if ($Case -eq 'B') {
        Test-Retention
        Install-Candidate '1.0.0'
        Test-Launch 74
        Test-Retention
    }
    Write-Check 'script complete'
} catch {
    Write-Check "line $($_.InvocationInfo.ScriptLineNumber) $($_.Exception.Message)"
    exit 1
}
