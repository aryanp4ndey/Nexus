# Uses the NSIS compiler already cached by Tauri. No setup executable is run.
$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:LOCALAPPDATA 'tauri\NSIS-3.13\makensis.exe'
$run = [guid]::NewGuid().ToString('N')
$directory = Join-Path $PSScriptRoot "..\..\test-results\m9-$run"
$null = New-Item -ItemType Directory -Path $directory
$mutexName = "NEXUS-Test-$run"

function Test-NexusPreflight {
    param([string]$Case, [string]$Runtime, [int]$Expected)
    $out = Join-Path $directory "$Case.exe"
    & $compiler /V1 "/DOUTPUT=$out" "/DTEST_MUTEX=$mutexName" "/DTEST_GUID=$Runtime" "$PSScriptRoot\preflight.nsi"
    if ($LASTEXITCODE -ne 0) { throw "Compilation failed for $Case" }
    $probe = Start-Process -FilePath $out -WindowStyle Hidden -Wait -PassThru
    if ($probe.ExitCode -ne $Expected) { throw "$Case returned $($probe.ExitCode), expected $Expected" }
    Write-Output "$Case passed ($Expected)"
}

$webView = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
Test-NexusPreflight 'missing-runtime' "{$run}" 2
$mutex = [Threading.Mutex]::new($false, $mutexName)
try {
    Test-NexusPreflight 'running' $webView 2
} finally {
    $mutex.Dispose()
}
Test-NexusPreflight 'ready' $webView 0
