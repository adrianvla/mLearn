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
function Wait-State($description, $ready) {
    $limit = [datetime]::UtcNow.AddSeconds(20)
    while (!(& $ready)) {
        if ([datetime]::UtcNow -ge $limit) { throw "Timed out: $description" }
        Start-Sleep -Milliseconds 150
    }
}
function Check-Capture($stage, $window) {
    $file = "C:\School\evidence\$stage.png"
    Add-Type -AssemblyName System.Drawing
    $shot = [Drawing.Bitmap]::new($file)
    try {
        $first = $shot.GetPixel(0,0).ToArgb()
        for ($x = 0; $x -lt $shot.Width; $x += 12) {
            for ($y = 0; $y -lt $shot.Height; $y += 12) {
                if ($shot.GetPixel($x,$y).ToArgb() -ne $first) { return }
            }
        }
    } finally { $shot.Dispose() }
    # On some hosted desktops DevTools captures a black surface. Read the actual window.
    if (!('SchoolScreen' -as [type])) {
        Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class SchoolScreen {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();
    public static void Save(IntPtr h, string path) {
        Rect r;
        SetForegroundWindow(h);
        if (GetForegroundWindow()!=h || DwmFlush()!=0 || !GetWindowRect(h,out r))
            throw new Exception("No foreground mLearn window");
        using (var image = new Bitmap(r.Right-r.Left,r.Bottom-r.Top))
        using (var graphics = Graphics.FromImage(image)) {
            graphics.CopyFromScreen(r.Left,r.Top,0,0,image.Size);
            image.Save(path,System.Drawing.Imaging.ImageFormat.Png);
        }
    }
}
'@
    }
    [SchoolScreen]::Save($window, "C:\School\evidence\$stage-window.png")
}
function Install($version) {
    $setup = Start-Process ".\installers\mLearn-TEST-ONLY-$version.exe" -ArgumentList '/S' -PassThru
    $null = $setup.Handle
    if (!$setup.WaitForExit(240000)) { throw "Setup $version timed out" }
    if ($null -eq $setup.ExitCode) { throw "Setup $version returned no exit code" }
    if ($setup.ExitCode -ne 0) { throw "Setup $version failed: $($setup.ExitCode)" }
    Wait-State "Expected $version in user registry and $exe" {
        (Get-ItemProperty $key -ErrorAction SilentlyContinue).DisplayVersion -eq $version -and (Test-Path $exe)
    }
    Write-Host "Installed $version at $exe"
}
function Launch($stage, $port) {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows"
    $p = Start-Process $exe -PassThru
    $null = $p.Handle
    try {
        $limit = [datetime]::UtcNow.AddSeconds(45)
        while ($p.MainWindowHandle -eq [IntPtr]::Zero -and !$p.HasExited -and [datetime]::UtcNow -lt $limit) {
            Start-Sleep -Milliseconds 150
            $p.Refresh()
        }
        if ($p.MainWindowHandle -eq [IntPtr]::Zero) {
            if (!$p.HasExited) { throw "$stage timed out before showing its window" }
            if ($null -eq $p.ExitCode) { throw "$stage app exited with no exit code" }
            throw "$stage has no window: $($p.ExitCode)"
        }
        Write-Host "$stage PID $($p.Id) window $($p.MainWindowHandle)"
        # Keep the original process handle through exit. Windows PowerShell's redirected
        # Start-Process can return a wrapper with no ExitCode after WaitForExit.
        $info = [Diagnostics.ProcessStartInfo]::new('C:\School\node.exe', "tests/installer/webview.mjs $stage $port")
        $info.WorkingDirectory = 'C:\School'
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $driver = [Diagnostics.Process]::Start($info)
        $null = $driver.Handle
        $stdout = $driver.StandardOutput.ReadToEndAsync()
        $stderr = $driver.StandardError.ReadToEndAsync()
        try {
            if (!$driver.WaitForExit(110000)) { $driver.Kill(); throw "$stage Reader timed out" }
            $code = $driver.ExitCode
            $stdout.Result | Set-Content "evidence\$stage.txt" -Encoding utf8
            $stderr.Result | Set-Content "evidence\$stage.log" -Encoding utf8
            Write-Host "$stage driver exit $code : $($stdout.Result)"
            if ($null -eq $code) { throw "$stage driver returned no exit code" }
            if ($code -ne 0) { throw "$stage Reader exit $code : $($stderr.Result)" }
            $receipt = if ($stage -eq 'first') { 'saved' } else { 'reopened' }
            if (!$stdout.Result.TrimEnd().EndsWith("$stage $receipt")) { throw "Missing $stage $receipt" }
        } finally {
            $driver.Dispose()
        }
        Check-Capture $stage $p.MainWindowHandle
        return $p
    } catch {
        if (!$p.HasExited) { $p.Kill() }
        throw
    }
}
function Close-App($process) {
    $process.Refresh()
    Write-Host "Closing PID $($process.Id) window $($process.MainWindowHandle)"
    if (!$process.CloseMainWindow()) { throw "Cannot close window $($process.Id)" }
    if (!$process.WaitForExit(20000)) { throw "App $($process.Id) did not exit" }
    if ($null -eq $process.ExitCode) { throw "App $($process.Id) returned no exit code" }
    if ($process.ExitCode -ne 0) { throw "App $($process.Id) exited $($process.ExitCode)" }
    Write-Host "App $($process.Id) exited 0"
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
    Wait-State "Missing $db" { Test-Path $db }
    if (Test-Path evidence\missing-test) {
        Close-App $two
        Wait-State 'Student WebView2 registration and binary' {
            $pv = (Get-ItemProperty $runtime -ErrorAction SilentlyContinue).pv
            $pv -and (Test-Path "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application\$pv\msedgewebview2.exe")
        }
        $installed = (Get-ItemProperty $runtime).pv
        Pass webview2 "Installed WebView2 $installed, captured and reopened"
    } else {
        Pass standard-user "$($me.Name) non-admin; $exe"
        Pass accent "$db"
        Pass silent '3.0.1 /S exited 0, Reader saved and reopened'
        $three = Launch concurrent 9342
        $two.Refresh()
        if ($two.HasExited -or $two.MainWindowHandle -eq [IntPtr]::Zero -or $two.Id -eq $three.Id) {
            throw 'The first Reader window did not survive the second launch'
        }
        Close-App $three
        Close-App $two
        Pass twice "Two windows read the card, PIDs $($two.Id), $($three.Id)"
        $old = (Get-FileHash $exe).Hash
        Install '3.0.2'
        Wait-State 'Upgrade left the old binary' { $old -ne (Get-FileHash $exe).Hash }
        Close-App (Launch upgraded 9344)
        Pass upgrade '3.0.2 replaced 3.0.1, same card without recapture'
        $before = (Get-FileHash $db).Hash
        $remove = Start-Process "$app\uninstall.exe" -ArgumentList '/S' -PassThru
        $null = $remove.Handle
        if (!$remove.WaitForExit(60000)) { throw 'Uninstaller timed out' }
        if ($null -eq $remove.ExitCode) { throw 'Uninstaller returned no exit code' }
        if ($remove.ExitCode -ne 0) { throw "Uninstaller exited $($remove.ExitCode)" }
        Wait-State 'Removal incomplete' {
            !(Test-Path $exe) -and !(Test-Path $key) -and !(Test-Path "$app\uninstall.exe")
        }
        if ((Get-FileHash $db).Hash -ne $before) { throw 'Profile changed on removal' }
        Pass uninstall "EXE and registration gone; database unchanged $before; folder remains: $(Test-Path $app)"
    }
} catch {
    "$_ $($_.ScriptStackTrace)" | Set-Content evidence\failure.txt -Encoding utf8
    throw
} finally {
    Stop-Transcript
}
