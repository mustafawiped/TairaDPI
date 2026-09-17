#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not [Environment]::Is64BitProcess) { throw '64-bit PowerShell gereklidir.' }
$programFiles = [Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)
$destination = [IO.Path]::GetFullPath((Join-Path $programFiles 'TairaDPI'))
$checked = Get-Item -LiteralPath $programFiles -Force
while ($null -ne $checked) {
    if ($checked.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Kurulum yolu reparse point içeriyor; kaldırma durduruldu.' }
    $checked = $checked.Parent
}
if ((Test-Path -LiteralPath $destination) -and ((Get-Item -LiteralPath $destination).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Hedef bir bağlantı/reparse point; işlem durduruldu.' }
if ((Test-Path -LiteralPath $destination) -and -not (Test-Path -LiteralPath (Join-Path $destination 'install-owner.sid'))) { throw 'TairaDPI kurulum işareti bulunamadı; dosyalar silinmedi.' }
$ownerSid = $null
if (Test-Path -LiteralPath $destination) {
    $marker = Join-Path $destination 'install-owner.sid'
    $markerInfo = Get-Item -LiteralPath $marker -Force
    if (($markerInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $markerInfo.Length -gt 68) { throw 'Geçersiz kurulum işareti; kaldırma durduruldu.' }
    $ownerSid = Get-Content -LiteralPath $marker -Raw
    if ($ownerSid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$') { throw 'Kurulum sahibi doğrulanamadı.' }
    $null = [System.Security.Principal.SecurityIdentifier]::new($ownerSid)
}
$service = Get-CimInstance -ClassName Win32_Service -Filter "Name='TairaDPI'"
if ($service) {
    if (-not $ownerSid) { throw 'Hizmet var fakat kurulum işareti yok; kaldırma durduruldu.' }
    $expected = '"' + (Join-Path $destination 'taira-service.exe') + '" --owner-sid=' + $ownerSid
    if (-not [string]::Equals($service.PathName, $expected, [StringComparison]::OrdinalIgnoreCase) -or $service.StartName -ne 'LocalSystem') { throw 'Beklenmeyen hizmet yolu/sahibi; kaldırma durduruldu.' }
    Stop-Service -Name TairaDPI
    $installedService = Get-Service -Name TairaDPI
    try { $installedService.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15)) } finally { $installedService.Dispose() }
    & "$env:SystemRoot\System32\sc.exe" delete TairaDPI
    if ($LASTEXITCODE) { throw 'Hizmet kaydı kaldırılamadı.' }
}
foreach ($name in @('taira-service.exe','WinDivert.dll','WinDivert64.sys','LICENSE','WINDIVERT-LICENSE','install-owner.sid')) {
    $target = Join-Path $destination $name
    if (Test-Path -LiteralPath $target -PathType Leaf) {
        if ((Get-Item -LiteralPath $target -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Beklenmeyen dosya bağlantısı; kaldırma durduruldu.' }
        Remove-Item -LiteralPath $target -Force
    }
}
if ((Test-Path -LiteralPath $destination) -and -not (Get-ChildItem -LiteralPath $destination -Force)) { Remove-Item -LiteralPath $destination }
Write-Host 'TairaDPI hizmeti kaldırıldı. DNS/proxy/güvenlik duvarı ayarları değiştirilmedi.'
Write-Host 'Diğer uygulamaların kullanabileceği paylaşılan WinDivert sürücü hizmetine dokunulmadı.'
Write-Host 'Arayüz otomatik başlangıcını TairaDPI Ayarlar sayfasından ayrıca kapatabilirsiniz.'
