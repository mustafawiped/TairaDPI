#Requires -RunAsAdministrator
[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if (-not [Environment]::Is64BitProcess) { throw '64-bit PowerShell gerekli.' }
function Assert-RegularPath([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    while ($null -ne $item) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse point reddedildi: $($item.FullName)" }
        $item=if($item -is [IO.DirectoryInfo]) {$item.Parent} else {$item.Directory}
    }
}
$source=Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\taira-service.exe'
if(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'taira-service.exe')) {$source=Join-Path $PSScriptRoot 'taira-service.exe'}
$destination=Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)) 'TairaDPI'
$binary=Join-Path $destination 'taira-service.exe'
$backup=Join-Path $destination 'taira-service.exe.update-backup'
$marker=Join-Path $destination 'install-owner.sid'
foreach($path in @($source,$binary,$marker)) {Assert-RegularPath $path}
if((Get-Item -LiteralPath $marker).Length -gt 68) {throw 'Geçersiz kurulum sahibi.'}
$ownerSid=Get-Content -LiteralPath $marker -Raw
if($ownerSid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$') {throw 'Geçersiz kurulum sahibi.'}
$service=Get-CimInstance -ClassName Win32_Service -Filter "Name='TairaDPI'"
$expected='"'+$binary+'" --owner-sid='+$ownerSid
if(-not $service -or -not [string]::Equals($service.PathName,$expected,[StringComparison]::OrdinalIgnoreCase) -or $service.StartName -ne 'LocalSystem') {throw 'Kurulu hizmet kimliği uyuşmuyor.'}
if(Test-Path -LiteralPath $backup) {throw 'Önceki güncelleme yedeği var; üzerine yazılmadı.'}
$hash=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
Stop-Service -Name TairaDPI
$state=Get-Service -Name TairaDPI
try {$state.WaitForStatus('Stopped',[TimeSpan]::FromSeconds(20))} finally {$state.Dispose()}
$saved=$false
try {
    Copy-Item -LiteralPath $binary -Destination $backup
    $saved=$true
    Copy-Item -LiteralPath $source -Destination $binary -Force
    if((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $hash) {throw 'Güncelleme bütünlüğü doğrulanamadı.'}
    Start-Service -Name TairaDPI
    $state=Get-Service -Name TairaDPI
    try {$state.WaitForStatus('Running',[TimeSpan]::FromSeconds(20))} finally {$state.Dispose()}
} catch {
    $failure=$_
    Stop-Service -Name TairaDPI -ErrorAction SilentlyContinue
    if($saved) {
        Copy-Item -LiteralPath $backup -Destination $binary -Force
        Start-Service -Name TairaDPI
    }
    throw $failure
}
Assert-RegularPath $backup
Remove-Item -LiteralPath $backup
Write-Host 'Hizmet güncellendi. Ayarlar ve sahip korundu. Arayüzü yeni sürümden açın.'
