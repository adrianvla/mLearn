# Run only on a disposable hosted machine. The runner prepares it, the student installs.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_ACTIONS -ne 'true') { throw 'Hosted CI only' }
$root = 'C:\School'
New-Item -ItemType Directory $root | Out-Null
New-Item -ItemType Directory "$root\evidence" | Out-Null
$out = "$root\evidence"
$missing = $env:SCENARIO -eq 'missing'
$rule = 'mLearn temporary isolation'
function Runtime-State {
    $roots = @(${env:ProgramFiles(x86)}, $env:ProgramFiles, $env:LOCALAPPDATA)
    foreach ($dir in $roots) {
        Get-ChildItem "$dir\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -ErrorAction SilentlyContinue |
            Select-Object -ExpandProperty FullName
    }
    foreach ($hive in @('HKLM:\SOFTWARE\WOW6432Node','HKLM:\SOFTWARE','HKCU:\SOFTWARE')) {
        Get-ItemProperty "$hive\Microsoft\EdgeUpdate\Clients\*" -ErrorAction SilentlyContinue |
            Where-Object { $_.PSChildName -eq '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -and $_.pv -and $_.pv -ne '0.0.0.0' } |
            ForEach-Object { "$($_.PSPath) $($_.pv)" }
    }
}
function Probe {
    $original = $start.Arguments
    $start.Arguments += " $ip"
    try {
        $test = [Diagnostics.Process]::Start($start)
        $null = $test.Handle
        if (!$test.WaitForExit(20000)) { throw 'Probe timed out' }
        if ($null -eq $test.ExitCode) { throw 'Probe returned no exit code' }
        if ($test.ExitCode -notin 0,42) { throw "Probe failed: $($test.ExitCode)" }
        return $test.ExitCode -eq 0
    } finally { $start.Arguments = $original }
}
try {
    foreach ($path in @('tests/installer','tests/fixtures/reader','tools','fixture','installers')) {
        New-Item -ItemType Directory -Force "$root\$path" | Out-Null
    }
    Copy-Item tests/installer/* "$root\tests\installer"
    Copy-Item tests/fixtures/reader/continuity.txt "$root\tests\fixtures\reader"
    Copy-Item tools/catalog-server.mjs "$root\tools"
    Copy-Item fixture/catalog "$root\fixture" -Recurse
    node tests/installer/https.mjs certificates
    if ($LASTEXITCODE -ne 0) { throw 'TLS fixture failed' }
    Copy-Item fixture/ca.pem,fixture/server.pem,fixture/server.key "$root\fixture"
    Copy-Item installers/*.exe "$root\installers"
    Copy-Item (Get-Command node.exe).Source "$root\node.exe"
    $name = 'Zoé Müller'
    $password = ConvertTo-SecureString ("A!8a" + [guid]::NewGuid()) -AsPlainText -Force
    $user = New-LocalUser -Name $name -Password $password
    Add-LocalGroupMember -Group Users -Member $user
    icacls $root /grant "*$($user.SID):(OI)(CI)RX"
    icacls $out /grant "*$($user.SID):(OI)(CI)M"
    # Leave Environment untouched so Windows builds it from the student's loaded profile.
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    $start.WorkingDirectory = $root
    $start.Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\School\tests\installer\student.ps1'
    $start.UseShellExecute = $false
    $start.UserName = $name
    $start.Domain = '.'
    $start.Password = $password
    $start.LoadUserProfile = $true
    $before = @(Runtime-State)
    Write-Host "WebView2 before: $before"
    if ($missing) {
        New-Item "$out\missing-test" -ItemType File | Out-Null
        foreach ($file in $before | Where-Object { $_ -like '*.exe' }) {
            $setup = Join-Path (Split-Path $file) 'Installer\setup.exe'
            if (Test-Path $setup) {
                $p = Start-Process $setup -ArgumentList '--uninstall --msedgewebview --system-level --force-uninstall --verbose-logging' -PassThru
                $null = $p.Handle
                if (!$p.WaitForExit(120000)) { throw 'WebView2 removal timed out' }
                if ($null -eq $p.ExitCode) { throw 'WebView2 removal returned no exit code' }
                Write-Host "WebView2 uninstall exit $($p.ExitCode)"
            }
        }
        $deadline = [datetime]::UtcNow.AddSeconds(30)
        $left = @(Runtime-State)
        while ($left.Count -and [datetime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 250
            $left = @(Runtime-State)
        }
        @{before=$before; remaining=$left} | ConvertTo-Json | Set-Content "$out\runtime.json"
        Write-Host "WebView2 remaining: $left"
    }
    $ip = [Net.Dns]::GetHostAddresses('github.com').Where({$_.AddressFamily -eq 'InterNetwork'})[0]
    if (!(Probe)) { throw "No baseline TCP connection to ${ip}:443" }
    # A full runtime install can outlast the runner heartbeat. Keep the control account online
    # there, but block all student programs, including the embedded setup and its children.
    $scope = @{}
    if ($missing) { $scope.LocalUser = "D:(A;;CC;;;$($user.SID))" }
    try {
        New-NetFirewallRule @scope -DisplayName $rule -Direction Outbound -Action Block -Profile Any `
            -RemoteAddress '0.0.0.1-126.255.255.255','128.0.0.0-255.255.255.254','::2-ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff' | Out-Null
        if (Probe) { throw 'Firewall did not block baseline' }
        $student = [Diagnostics.Process]::Start($start)
        $null = $student.Handle
        $end = [datetime]::UtcNow.AddSeconds(260)
        while (!(Test-Path "$out\installed") -and !$student.HasExited -and [datetime]::UtcNow -lt $end) {
            Start-Sleep -Milliseconds 200
        }
        if (!(Test-Path "$out\installed")) { throw 'Student setup failed or timed out' }
        if (Probe) { throw 'Block did not last through setup' }
    } finally {
        Remove-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue
    }
    if (!(Probe)) { throw 'Baseline failed after firewall removal' }
    $proof = "${ip}:443 connected before, blocked before and after /S, connected after rule removal"
    Write-Host $proof
    if (!$student.WaitForExit(540000)) { throw 'Student test timed out' }
    if ($null -eq $student.ExitCode) { throw 'Student test returned no exit code' }
    if ($student.ExitCode -ne 0) { throw "Student test exited $($student.ExitCode)" }
    if ($missing -and $left.Count) { throw "Cannot prove absence: $left" }
    if ($missing) { $proof += '. Only the programs of the student were blocked' }
    @{status='PASS'; detail=$proof} | ConvertTo-Json | Set-Content "$out\offline.json"
} catch {
    "$_ $($_.ScriptStackTrace)" | Add-Content "$out\failure.txt"
    if ($missing) {
        @{status='FAIL'; reason="$_"} | ConvertTo-Json | Set-Content "$out\webview2.json"
    }
    throw
} finally {
    Copy-Item $out evidence -Recurse
    if (Test-Path evidence/student.log) { Get-Content evidence/student.log -Tail 60 }
}
