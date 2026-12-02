# Instalace „Drive odkaz“ pro Windows
$ErrorActionPreference = 'Stop'

$HostName = 'studio.steezy.drive_odkaz'
$ExtId    = 'cjmehkejbhccdplfenoimgnkihioblbg'
$src      = $PSScriptRoot
$dir      = Join-Path $env:LOCALAPPDATA 'DriveOdkaz'
$ps       = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'

New-Item -ItemType Directory -Force -Path $dir | Out-Null
Get-ChildItem -LiteralPath $dir -Filter 'DriveOdkazSqlite_*.dll' -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue

# 1) hlavní skript
$script = Join-Path $dir 'drive-odkaz.ps1'
Copy-Item -LiteralPath (Join-Path $src 'drive-odkaz.ps1') -Destination $script -Force
Unblock-File -LiteralPath $script
& $ps -NoProfile -ExecutionPolicy Bypass -File $script -Warmup | Out-Null

# 2) spouštěč DriveOdkaz.exe (bez blikajícího okna + most pro prohlížeč)
$exe = Join-Path $dir 'DriveOdkaz.exe'
if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe -Force -ErrorAction SilentlyContinue }
try {
    Add-Type -LiteralPath (Join-Path $src 'DriveOdkaz.cs') -OutputAssembly $exe -OutputType WindowsApplication -ErrorAction Stop
} catch {
    Write-Host "Spouštěč se nepodařilo zkompilovat: $($_.Exception.Message)" -ForegroundColor Yellow
}
$haveExe = Test-Path -LiteralPath $exe

# 3) most pro rozšíření prohlížeče (native messaging)
if ($haveExe) {
    $manifest = Join-Path $dir "$HostName.json"
    $json = [ordered]@{
        name            = $HostName
        description     = 'Drive odkaz'
        path            = $exe
        type            = 'stdio'
        allowed_origins = @("chrome-extension://$ExtId/")
    } | ConvertTo-Json
    [System.IO.File]::WriteAllText($manifest, $json, (New-Object System.Text.UTF8Encoding($false)))
    foreach ($browserKey in @(
        'HKCU:\Software\Google\Chrome\NativeMessagingHosts',
        'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts',
        'HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts',
        'HKCU:\Software\Chromium\NativeMessagingHosts')) {
        $k = Join-Path $browserKey $HostName
        New-Item -Path $k -Force | Out-Null
        Set-Item -Path $k -Value $manifest
    }
}

# 4) rozšíření prohlížeče
$ext = Join-Path $dir 'rozsireni'
if (Test-Path -LiteralPath $ext) { Remove-Item -LiteralPath $ext -Recurse -Force }
Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $src) 'rozsireni') -Destination $ext -Recurse -Force

# 5) klávesová zkratka v nabídce Start
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Drive odkaz.lnk'
$ws = New-Object -ComObject WScript.Shell
$s = $ws.CreateShortcut($lnk)
if ($haveExe) {
    $s.TargetPath = $exe
    $s.Arguments = ''
    $s.WindowStyle = 1
} else {
    $s.TargetPath = $ps
    $s.Arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$script`""
    $s.WindowStyle = 7
}
$s.WorkingDirectory = $dir
$s.Hotkey = 'Ctrl+Alt+Shift+D'
$s.IconLocation = "$env:SystemRoot\System32\shell32.dll,4"
$s.Description = 'Otevře umístění souboru z odkazu Google Drive'
$s.Save()

if (-not (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Google\DriveFS'))) {
    Write-Host ''
    Write-Host 'Pozor: nenašla se data Google Drive for desktop. Nainstaluj a přihlas Drive for desktop.' -ForegroundColor Yellow
}

Set-Clipboard -Value $ext

Write-Host ''
Write-Host 'Hotovo.' -ForegroundColor Green
Write-Host ''
Write-Host 'Klávesová zkratka: zkopíruj odkaz (Ctrl+C) a stiskni Ctrl+Alt+Shift+D.'
Write-Host ''
Write-Host 'Pravý klik v prohlížeči (Chrome, Edge, Brave) – jednou nastav rozšíření:'
Write-Host '  1. Otevři chrome://extensions (v Edge edge://extensions).'
Write-Host '  2. Zapni „Režim pro vývojáře“.'
Write-Host '  3. Klikni na „Načíst rozbalené“ a vyber složku:'
Write-Host "     $ext" -ForegroundColor Cyan
Write-Host '     (cesta je ve schránce – v dialogu ji vlož do řádku s adresou)'
if (-not $haveExe) {
    Write-Host ''
    Write-Host 'Pozor: bez spouštěče DriveOdkaz.exe rozšíření prohlížeče fungovat nebude.' -ForegroundColor Yellow
}
