# Odinstalace „Drive odkaz“ pro Windows
$HostName = 'studio.steezy.drive_odkaz'
foreach ($browserKey in @(
    'HKCU:\Software\Google\Chrome\NativeMessagingHosts',
    'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts',
    'HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts',
    'HKCU:\Software\Chromium\NativeMessagingHosts')) {
    Remove-Item -Path (Join-Path $browserKey $HostName) -Recurse -Force -ErrorAction SilentlyContinue
}
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Drive odkaz.lnk'
Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath (Join-Path $env:LOCALAPPDATA 'DriveOdkaz') -Recurse -Force -ErrorAction SilentlyContinue
Write-Host 'Drive odkaz byl odinstalován. Rozšíření z prohlížeče odeber ručně na stránce s rozšířeními.'
