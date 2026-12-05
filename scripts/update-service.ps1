#Requires -RunAsAdministrator
#Requires -Version 7.2
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot\service-update-files.ps1"
if (-not [Environment]::Is64BitProcess) { throw '64-bit PowerShell gerekli.' }
function Wait-TairaService([string]$Status) {
    $state = Get-Service -Name TairaDPI
    try { $state.WaitForStatus($Status, [TimeSpan]::FromSeconds(20)) } finally { $state.Dispose() }
}
function Open-TairaParameters([bool]$Writable) {
    # The settings key in the 64-bit view, as the installer writes it; $null when it is absent.
    $registry = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)
    try { $registry.OpenSubKey('SYSTEM\CurrentControlSet\Services\TairaDPI\Parameters', $Writable) } finally { $registry.Dispose() }
}
$source = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\taira-service.exe'
if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'taira-service.exe')) { $source = Join-Path $PSScriptRoot 'taira-service.exe' }
$destination = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)) 'TairaDPI'
$binary = Join-Path $destination 'taira-service.exe'
$backup = Join-Path $destination 'taira-service.exe.update-backup'
$stage = Join-Path $destination 'taira-service.exe.update-stage'
$marker = Join-Path $destination 'install-owner.sid'
foreach ($path in @($source,$binary,$marker)) { Assert-TairaRegularPath $path }
foreach ($path in @($destination,$binary,$marker)) { Assert-TairaProtectedAcl (Get-Acl -LiteralPath $path) }
if (-not (Get-Acl -LiteralPath $destination).AreAccessRulesProtected) { throw 'Kurulum ACL kalıtımı açık; güncelleme durduruldu.' }
if ((Get-Item -LiteralPath $marker).Length -gt 68) { throw 'Geçersiz kurulum sahibi.' }
$ownerSid = Get-Content -LiteralPath $marker -Raw
if ($ownerSid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$') { throw 'Geçersiz kurulum sahibi.' }
$null = [Security.Principal.SecurityIdentifier]::new($ownerSid)
$service = Get-CimInstance -ClassName Win32_Service -Filter "Name='TairaDPI'"
$expected = '"' + $binary + '" --owner-sid=' + $ownerSid
if (-not $service -or -not [string]::Equals($service.PathName,$expected,[StringComparison]::OrdinalIgnoreCase) -or $service.StartName -ne 'LocalSystem') { throw 'Kurulu hizmet kimliği uyuşmuyor.' }
if ($service.State -notin @('Running','Stopped')) { throw 'Hizmet geçiş durumunda; güncelleme durduruldu.' }
foreach ($path in @($backup,$stage)) {
    if (Test-Path -LiteralPath $path) { throw "Önceki güncelleme dosyası var; kurtarma için korundu: $path" }
}
# Stage and verify BEFORE stopping a working service.
$hash = New-TairaUpdateStage $source $stage
Assert-TairaProtectedAcl (Get-Acl -LiteralPath $stage)
$oldHash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
$wasRunning = $service.State -eq 'Running'
# The new service may rewrite the stored settings in a format the old one cannot read: keep the exact value for a rollback.
$settingsKey = Open-TairaParameters $false
try {
    $savedSettings = if ($settingsKey) { $settingsKey.GetValue('Settings', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
} finally { if ($settingsKey) { $settingsKey.Dispose() } }
$hadSettings = $null -ne $savedSettings
try {
    Stop-Service -Name TairaDPI
    Wait-TairaService 'Stopped'
    Switch-TairaServiceBinary $stage $binary $backup $hash
    Assert-TairaProtectedAcl (Get-Acl -LiteralPath $binary)
    Start-Service -Name TairaDPI
    Wait-TairaService 'Running'
} catch {
    $failure = $_
    try {
        if (Test-Path -LiteralPath $backup) {
            Stop-Service -Name TairaDPI
            Wait-TairaService 'Stopped'
            Restore-TairaServiceBinary $binary $backup $oldHash
            Assert-TairaProtectedAcl (Get-Acl -LiteralPath $binary)
        } elseif ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -cne $oldHash) {
            throw 'Eski EXE veya doğrulanmış yedek bulunamadı; otomatik başlatma reddedildi.'
        }
        # Put the stored settings back exactly as they were before the old service starts.
        $settingsKey = Open-TairaParameters $true
        if ($settingsKey) {
            try {
                if ($hadSettings) { $settingsKey.SetValue('Settings', $savedSettings, [Microsoft.Win32.RegistryValueKind]::String) } else { $settingsKey.DeleteValue('Settings', $false) }
            } finally { $settingsKey.Dispose() }
        } elseif ($hadSettings) { throw 'Hizmet ayarları geri yüklenemedi.' }
        if ($wasRunning) { Start-Service -Name TairaDPI; Wait-TairaService 'Running' }
    } catch {
        throw "Güncelleme başarısız: $($failure.Exception.Message). Geri dönüş başarısız: $($_.Exception.Message). Kalan dosyalar kurtarma için korundu."
    }
    throw $failure
}
Assert-TairaRegularPath $backup
Remove-Item -LiteralPath $backup
Write-Host 'Hizmet güncellendi. Ayarlar ve sahip korundu. Arayüzü yeni sürümden açın.'
