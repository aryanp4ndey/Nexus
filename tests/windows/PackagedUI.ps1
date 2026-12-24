# Loaded only by the standard-user worker after its profile guard.
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public sealed class RcUi {
    delegate bool EnumProc(IntPtr hwnd, IntPtr p);
    [DllImport("user32")] static extern bool EnumChildWindows(IntPtr parent,EnumProc cb,IntPtr p);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern bool IsWindowEnabled(IntPtr h);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr h,out int pid);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int n);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h,int msg,int w,StringBuilder text,int flags,int ms,out IntPtr result);
    [DllImport("user32")] static extern bool PostMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
    [StructLayout(LayoutKind.Sequential)]
    struct IconKey { public uint size; public IntPtr window; public uint id; public Guid guid; }
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left,top,right,bottom; }
    [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref IconKey icon,out Rect rect);
    public bool HasIcon(uint id) {
        var key = new IconKey{size=(uint)Marshal.SizeOf(typeof(IconKey)),window=Handle,id=id};
        Rect rect;
        return Shell_NotifyIconGetRect(ref key,out rect)>=0 && rect.right>rect.left && rect.bottom>rect.top;
    }
    public IntPtr Handle;
    public string Label;
    public string ClassName;
    public bool Enabled;
    public static RcUi[] Children(IntPtr parent,int owner) {
        var items=new List<RcUi>();
        EnumChildWindows(parent,delegate(IntPtr h,IntPtr p) {
            int id;
            GetWindowThreadProcessId(h,out id);
            if(id!=owner || (parent!=IntPtr.Zero && !IsWindowVisible(h))) return true;
            var c=new StringBuilder(80);
            GetClassName(h,c,80);
            var s=new StringBuilder(300);
            IntPtr n;
            if(parent!=IntPtr.Zero) SendMessageTimeout(h,13,300,s,2,300,out n);
            items.Add(new RcUi{Handle=h,ClassName=c.ToString(),Label=s.ToString().Replace("&","").Trim(),Enabled=IsWindowEnabled(h)});
            return true;
        },IntPtr.Zero);
        return items.ToArray();
    }
    public bool Checked() {
        IntPtr n;
        if(SendMessageTimeout(Handle,240,0,null,2,300,out n)==IntPtr.Zero) throw new Exception("checkbox timeout");
        return n.ToInt32()==1;
    }
    public void Click() {
        if(!Enabled || !PostMessage(Handle,245,IntPtr.Zero,IntPtr.Zero)) throw new Exception("button unavailable");
    }
}
"@
function Invoke-Wizard($file,[switch]$Remove) {
    $p = Start-Process -FilePath $file -PassThru
    try {
        if ($Remove) {
            # NSIS starts its uninstaller from a private temporary copy.
            for ($i=0; $i -lt 20; $i++) {
                Start-Sleep -Milliseconds 250
                $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | Where-Object {
                    $_.ExecutablePath -and $_.ExecutablePath.StartsWith("$env:TEMP\",[StringComparison]::OrdinalIgnoreCase) -and $_.Name -like '*.exe'
                } | Select-Object -First 1
                if ($child) { $p = Get-Process -Id $child.ProcessId; $null = $p.Handle; break }
                if (!$p.HasExited -and $p.MainWindowHandle -ne 0) { break }
            }
        }
        $seen = @{}
        for ($i=0; $i -lt 85; $i++) {
            Start-Sleep -Milliseconds 300
            $p.Refresh()
            if ($p.HasExited) { break }
            if ($p.MainWindowHandle -eq [IntPtr]::Zero) { continue }
            $controls = [RcUi]::Children($p.MainWindowHandle,$p.Id)
            $buttons = @($controls | Where-Object { $_.ClassName -eq 'Button' -and $_.Enabled })
            $forward = $buttons | Where-Object Label -Match '^(Next\s*>?|Install|Finish|Uninstall|Close)$' | Select-Object -First 1
            if (!$forward) { continue }
            $action = $forward.Label
            $keep = $buttons | Where-Object Label -eq 'Do not uninstall' | Select-Object -First 1
            if ($keep) {
                if (!$keep.Checked()) { $keep.Click(); Start-Sleep -Milliseconds 250 }
                Confirm-Case ($keep.Checked()) 'upgrade selection'
                $action = 'upgrade in place'
            }
            if ($action -eq 'Uninstall') {
                $delete = $buttons | Where-Object Label -eq 'Delete the application data' | Select-Object -First 1
                Confirm-Case ($delete -and !$delete.Checked()) 'retention default'
                Write-Check 'interactive delete data unchecked'
            }
            if ($action -eq 'Finish') {
                $run = $buttons | Where-Object Label -Match '^Run NEXUS' | Select-Object -First 1
                $desktop = $buttons | Where-Object Label -eq 'Create desktop shortcut' | Select-Object -First 1
                Confirm-Case ($run -and $desktop) 'Finish controls'
                if ($run.Checked()) { $run.Click() }
                if (!$desktop.Checked()) { $desktop.Click() }
                Start-Sleep -Milliseconds 300
                Confirm-Case (!$run.Checked() -and $desktop.Checked()) 'finish selections'
            }
            if ($seen[$action]) { continue }
            $seen[$action]=$true
            Write-Check "interactive $action"
            $forward.Click()
            Start-Sleep -Milliseconds 400
        }
        Confirm-Case ($p.HasExited -and ($seen['Finish'] -or ($seen['Uninstall'] -and $seen['Close']))) 'interactive completion'
        Write-Check "wizard exit=$($p.ExitCode)"
        if ($null -ne $p.ExitCode) { Confirm-Case ($p.ExitCode -eq 0) 'wizard exit status' }
        Write-Check 'wizard completed'
    } catch {
        Write-Check "wizard stopped $($_.Exception.Message) buttons $($buttons.Label -join ',')"
        if (!$p.HasExited) { $null=$p.CloseMainWindow(); if (!$p.WaitForExit(2000)) { $p.Kill() } }
        throw
    }
}
function Find-Control($node,$name) {
    $match = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$name)
    $node.FindFirst([Windows.Automation.TreeScope]::Descendants,$match)
}
function Invoke-Control($node) {
    if (!$node) { throw 'UI control absent' }
    $node.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 350
}
function Test-Record($condition) {
    Confirm-Case (Test-Path $db) 'fixture database'
    $statement = "PRAGMA busy_timeout=700; CREATE TEMP TABLE ok(v INTEGER NOT NULL CHECK(v=1)); INSERT INTO ok SELECT ($condition);"
    return ([M10Native]::Exec($db,$statement) -eq 0)
}
function Test-Workspace($process,[switch]$Chat) {
    $view = [Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
    $box = Find-Control $view 'Message NEXUS'
    Confirm-Case ($box -and !$box.Current.IsOffscreen -and (Find-Control $view 'v1.0.0')) 'rendered composer and version'
    $cpu = Find-Control $view 'CPU utilization history'
    Write-Check "rendered composer and version, CPU chart=$([bool]$cpu)"
    if (!$Chat) { return }
    Invoke-Control (Find-Control $view 'Attach snapshot')
    Confirm-Case (Find-Control $view 'Remove snapshot') 'reviewed snapshot'
    Write-Check 'snapshot attached for one request'
    $box.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('Reply with exactly the word ORCHID.')
    Start-Sleep -Milliseconds 450
    $send = Find-Control $view 'Send'
    Confirm-Case ($send.Current.IsEnabled) 'input accepted'
    Invoke-Control $send
    $complete = $false
    for ($i=0; $i -lt 80; $i++) {
        Start-Sleep -Milliseconds 650
        if (Test-Record "EXISTS (SELECT 1 FROM messages WHERE role='assistant' AND status='completed' AND length(trim(content))>0)") {
            $complete = $true
            break
        }
        if (Test-Record "EXISTS (SELECT 1 FROM messages WHERE role='assistant' AND status='failed')") { break }
    }
    Start-Sleep -Milliseconds 700
    $copies = $view.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'Copy message'))
    $prompt = Test-Record "EXISTS (SELECT 1 FROM messages WHERE role='user' AND content LIKE '%ORCHID%')"
    Write-Check "synthetic prompt persisted=$prompt completed reply=$complete rendered message controls=$($copies.Count)"
    Confirm-Case ($prompt -and $complete -and $copies.Count -ge 2) 'completed reply and rendered turns'
    $box = Find-Control $view 'Message NEXUS'
    $box.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('List all numbers from 1 to 1000 with their English spellings.')
    Start-Sleep -Milliseconds 350
    Invoke-Control (Find-Control $view 'Send')
    Start-Sleep -Milliseconds 1200
    Invoke-Control (Find-Control $view 'Stop')
    Start-Sleep -Milliseconds 750
    Invoke-FixtureSql "CREATE TEMP TABLE ok(v INT CHECK(v=1)); INSERT INTO ok SELECT count(*) FROM messages WHERE role='assistant' AND status IN ('interrupted','cancelled');"
    Write-Check 'Stop persisted incomplete answer'
}
function Exit-Workspace($process) {
    $tray = [RcUi]::Children([IntPtr]::Zero,$process.Id) | Where-Object ClassName -eq 'tray_icon_app' | Select-Object -First 1
    $icon = $null
    if ($tray) {
        $icon = 0..8 | Where-Object { $tray.HasIcon($_) } | Select-Object -First 1
    }
    Write-Check "tray handle=$([bool]$tray) shell rectangle=$($null -ne $icon)"
    Set-Content -LiteralPath "$homePath\m10-ready.txt" -Value 'ready'
    Confirm-Case ($process.WaitForExit(285000) -and $process.ExitCode -eq 0) 'operator quit'
    if ($null -ne $icon) {
        Start-Sleep -Milliseconds 450
        Confirm-Case (!$tray.HasIcon($icon)) 'shell tray rectangle removed'
        Write-Check 'tray shell rectangle gone'
    }
    Write-Check "Quit NEXUS exited normally, windows remaining=$([RcUi]::Children([IntPtr]::Zero,$process.Id).Count)"
    $deny = Test-Record "EXISTS (SELECT 1 FROM audit_events WHERE action='launch_app' AND stage='denied')"
    $dispatch = Test-Record "EXISTS (SELECT 1 FROM audit_events a JOIN audit_events b ON a.request_id=b.request_id WHERE a.stage='executing' AND a.result_code='approved_once' AND b.stage='dispatched' AND b.result_code='spawn_accepted' AND a.catalog_id=b.catalog_id)"
    Write-Check "operator audit denial=$deny authorized dispatch=$dispatch"
    Confirm-Case ($deny -and $dispatch) 'action audit coverage'
}
