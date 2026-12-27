$ErrorActionPreference = 'Stop'
if ($args.Count) {
    $socket = [Net.Sockets.TcpClient]::new()
    try {
        if ($socket.ConnectAsync([Net.IPAddress]::Parse($args[0]),443).Wait(4000) -and $socket.Connected) { exit 0 }
        exit 42
    } catch [System.Management.Automation.MethodInvocationException] {
        if ($_.Exception.GetBaseException() -isnot [Net.Sockets.SocketException]) { throw }
        exit 42
    } finally { $socket.Dispose() }
}
Set-Location C:\School
Start-Transcript evidence\student.log
$env:SSL_CERT_FILE = 'C:\School\fixture\ca.pem'
$env:USERPROFILE = [Environment]::GetFolderPath('UserProfile')
$env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
$env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
$env:TEMP = $env:TMP = Join-Path $env:LOCALAPPDATA 'Temp'
New-Item -ItemType Directory -Force $env:TEMP | Out-Null

function Pass($name, $detail) {
    @{status='PASS'; detail=$detail} | ConvertTo-Json | Set-Content "evidence\$name.json" -Encoding utf8
}

$app = "$env:LOCALAPPDATA\mLearn TEST ONLY"
$exe = "$app\mlearn-desktop.exe"
$db = "$env:APPDATA\net.kikan.mlearn.installertest\profile.sqlite3"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\mLearn TEST ONLY'
function Install($version) {
    $setup = Start-Process ".\installers\mLearn-TEST-ONLY-$version.exe" -ArgumentList '/S' -PassThru
    if (!$setup.WaitForExit(240000) -or $setup.ExitCode -ne 0) { throw "Setup $version failed: $($setup.ExitCode)" }
    $registered = (Get-ItemProperty $key).DisplayVersion
    Write-Host "Installed $registered at $exe"
    if ($registered -ne $version -or !(Test-Path $exe)) { throw "Expected $version in user registry and $exe" }
}
function Launch($stage, $port) {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows"
    $p = Start-Process $exe -PassThru
    try {
        $limit = [datetime]::UtcNow.AddSeconds(45)
        while ($p.MainWindowHandle -eq [IntPtr]::Zero -and !$p.HasExited -and [datetime]::UtcNow -lt $limit) {
            Start-Sleep -Milliseconds 150
            $p.Refresh()
        }
        if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw "$stage has no window: $($p.ExitCode)" }
        Write-Host "$stage PID $($p.Id) window $($p.MainWindowHandle)"
        $driver = Start-Process C:\School\node.exe -NoNewWindow -ArgumentList "tests/installer/webview.mjs $stage $port" `
            -RedirectStandardError "evidence\$stage.log" -RedirectStandardOutput "evidence\$stage.txt" -PassThru
        if (!$driver.WaitForExit(110000) -or $driver.ExitCode -ne 0) {
            throw "$stage Reader failed: $(Get-Content "evidence\$stage.log" -Raw)"
        }
        return $p
    } catch {
        if (!$p.HasExited) { $p.Kill() }
        throw
    }
}
function Close-App($process) {
    if (!$process.CloseMainWindow() -or !$process.WaitForExit(20000) -or $process.ExitCode -ne 0) {
        throw "Unclean exit $($process.Id)"
    }
}
try {
    $me = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($me)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Elevated student' }
    $name = "Zo$([char]0xe9) M$([char]0xfc)ller"
    Write-Host "$($me.Name) profile $env:USERPROFILE, non-admin"
    if ([Environment]::UserName -ne $name -or (Split-Path $env:USERPROFILE -Leaf) -ne $name) { throw 'Wrong account or profile' }
    if ((Test-Path $db) -or (Test-Path $exe)) { throw 'Not clean' }
    $runtime = 'HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    if ((Test-Path evidence\missing-test) -and ((Test-Path $runtime) -or (Test-Path "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe"))) {
        throw 'Student already has WebView2'
    }
    Install '3.0.1'
    New-Item evidence\installed -ItemType File | Out-Null
    $one = Launch first 9341
    Close-App $one
    $two = Launch restart 9342
    if (!(Test-Path $db)) { throw "Missing $db" }
    if (Test-Path evidence\missing-test) {
        Close-App $two
        $installed = (Get-ItemProperty $runtime).pv
        if (!(Test-Path "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\$installed\msedgewebview2.exe")) {
            throw 'No matching student WebView2 binary after setup'
        }
        Pass webview2 "Installed WebView2 $installed, captured and reopened"
    } else {
        Pass standard-user "$($me.Name) non-admin; $exe"
        Pass accent "$db"
        Pass silent '3.0.1 /S exited 0, Reader saved and reopened'
        $three = Launch concurrent 9342
        Close-App $three
        Close-App $two
        Pass twice "Two windows read the card, PIDs $($two.Id), $($three.Id)"
        $old = (Get-FileHash $exe).Hash
        Install '3.0.2'
        if ($old -eq (Get-FileHash $exe).Hash) { throw 'Upgrade left the old binary' }
        Close-App (Launch upgraded 9344)
        Pass upgrade '3.0.2 replaced 3.0.1, same card without recapture'
        $before = (Get-FileHash $db).Hash
        $remove = Start-Process "$app\uninstall.exe" -ArgumentList '/S' -Wait -PassThru
        if ($remove.ExitCode -ne 0 -or (Test-Path $exe) -or (Test-Path $key)) { throw 'Removal incomplete' }
        if ((Get-FileHash $db).Hash -ne $before) { throw 'Profile changed on removal' }
        Pass uninstall "EXE and registration gone; database unchanged $before; folder remains: $(Test-Path $app)"
    }
} catch {
    "$_ $($_.ScriptStackTrace)" | Set-Content evidence\failure.txt -Encoding utf8
    throw
} finally {
    Stop-Transcript
}
