#Requires -RunAsAdministrator
[CmdletBinding()]
param([string]$OwnerSid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
function Assert-RegularPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    while ($null -ne $item) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Bağlantı/reparse point reddedildi: $($item.FullName)" }
        $item = if ($item -is [IO.DirectoryInfo]) { $item.Parent } else { $item.Directory }
    }
}
$repo = Split-Path -Parent $PSScriptRoot
$programFiles = [Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)
$destination = [IO.Path]::GetFullPath((Join-Path $programFiles 'TairaDPI'))
$binary = Join-Path $repo 'target\release\taira-service.exe'
$driverDirectory = Join-Path $repo 'vendor\windivert'
# Release packages place scripts and binaries together; checkout paths remain supported.
if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'taira-service.exe') -PathType Leaf) {
    $binary = Join-Path $PSScriptRoot 'taira-service.exe'
    $driverDirectory = $PSScriptRoot
}
if (-not [Environment]::Is64BitOperatingSystem -or -not [Environment]::Is64BitProcess) { throw 'Windows x64 ve 64-bit PowerShell gereklidir.' }
if ($OwnerSid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$' -or $OwnerSid.Length -gt 68) { throw 'Geçerli bir Windows kullanıcı SID değeri gerekli.' }
$owner = [System.Security.Principal.SecurityIdentifier]::new($OwnerSid)
if ($owner.Value -cne $OwnerSid) { throw 'Kanonik Windows kullanıcı SID değeri gerekli.' }
$null = $owner.Translate([System.Security.Principal.NTAccount])
Assert-RegularPath $programFiles
if (Get-Service -Name TairaDPI -ErrorAction SilentlyContinue) { throw 'TairaDPI hizmeti zaten kurulu. Önce uninstall-service.ps1 ile kaldırın.' }
if (Test-Path -LiteralPath $destination) { throw "Hedef dizin zaten var; üzerine yazılmadı: $destination" }
if (-not (Test-Path -LiteralPath $binary)) { throw 'Önce scripts\build.ps1 ile release derlemesi oluşturun.' }
Assert-RegularPath $binary
$binaryHash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
$hashes = @{
    'WinDivert.dll' = 'C1E060EE19444A259B2162F8AF0F3FE8C4428A1C6F694DCE20DE194AC8D7D9A2'
    'WinDivert64.sys' = '8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2'
}
foreach ($name in $hashes.Keys) {
    $source = Join-Path $driverDirectory $name
    Assert-RegularPath $source
    if (-not (Test-Path -LiteralPath $source) -or (Get-FileHash -LiteralPath $source).Hash -ne $hashes[$name]) { throw "$name eksik veya doğrulanamadı. scripts\fetch-driver.ps1 çalıştırın." }
}
if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $driverDirectory 'WinDivert64.sys')).Status -ne 'Valid') { throw 'Sürücü imzası doğrulanamadı.' }
$createdService = $false
$createdDirectory = $false
try {
    New-Item -ItemType Directory -Path $destination | Out-Null
    $createdDirectory = $true
    Assert-RegularPath $destination
    # Remove inherited write permissions; unprivileged users may only read/execute binaries.
    $acl = [System.Security.AccessControl.DirectorySecurity]::new()
    $acl.SetAccessRuleProtection($true, $false)
    $admins = [System.Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $acl.SetOwner($admins)
    foreach ($principal in @('S-1-5-18', 'S-1-5-32-544', 'S-1-5-32-545')) {
        $rights = if ($principal -eq 'S-1-5-32-545') { 'ReadAndExecute' } else { 'FullControl' }
        $rule = [System.Security.AccessControl.FileSystemAccessRule]::new([System.Security.Principal.SecurityIdentifier]::new($principal), $rights, 'ContainerInherit,ObjectInherit', 'None', 'Allow')
        $acl.AddAccessRule($rule)
    }
    Set-Acl -LiteralPath $destination -AclObject $acl
    Set-Content -LiteralPath (Join-Path $destination 'install-owner.sid') -Value $OwnerSid -NoNewline -Encoding ascii
    Copy-Item -LiteralPath $binary -Destination (Join-Path $destination 'taira-service.exe')
    if ((Get-FileHash -LiteralPath (Join-Path $destination 'taira-service.exe') -Algorithm SHA256).Hash -ne $binaryHash) { throw 'Hizmet dosyası kopyalama sırasında değişti; kurulum durduruldu.' }
    foreach ($name in $hashes.Keys) {
        $target = Join-Path $destination $name
        Copy-Item -LiteralPath (Join-Path $driverDirectory $name) -Destination $target
        if ((Get-FileHash -LiteralPath $target).Hash -ne $hashes[$name]) { throw 'Kurulan dosya doğrulanamadı.' }
    }
    foreach ($name in @('LICENSE','WINDIVERT-LICENSE')) {
        $source = Join-Path $driverDirectory $name
        if (Test-Path -LiteralPath $source) {
            Assert-RegularPath $source
            Copy-Item -LiteralPath $source -Destination (Join-Path $destination $name)
        }
    }
    if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $destination 'WinDivert64.sys')).Status -ne 'Valid') { throw 'Kurulan sürücü imzası doğrulanamadı.' }
    $command = '"' + (Join-Path $destination 'taira-service.exe') + '" --owner-sid=' + $OwnerSid
    New-Service -Name TairaDPI -BinaryPathName $command -DisplayName 'TairaDPI yerel paket motoru' -Description 'TairaDPI yerel kontrol hizmeti. DPI motoru varsayılan olarak kapalıdır.' -StartupType Automatic | Out-Null
    $createdService = $true
    # Owner may query identity/status; all motor commands use the private pipe.
    & "$env:SystemRoot\System32\sc.exe" sdset TairaDPI "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;LC;;;$OwnerSid)" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Hizmet erişim listesi ayarlanamadı.' }
    & "$env:SystemRoot\System32\sc.exe" privs TairaDPI 'SeChangeNotifyPrivilege/SeLoadDriverPrivilege' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Hizmet ayrıcalık sınırı ayarlanamadı.' }
    $registryAcl = [System.Security.AccessControl.RegistrySecurity]::new()
    $registryAcl.SetAccessRuleProtection($true, $false)
    $registryAcl.SetOwner($admins)
    foreach ($principal in @('S-1-5-18', 'S-1-5-32-544')) {
        $registryAcl.AddAccessRule([System.Security.AccessControl.RegistryAccessRule]::new([System.Security.Principal.SecurityIdentifier]::new($principal), 'FullControl', 'ContainerInherit', 'None', 'Allow'))
    }
    # Apply the ACL to an open registry handle. PowerShell's Set-Acl provider
    # can misresolve HKLM: paths; never fall back to a less restrictive ACL.
    $registryBase = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)
    try {
        $settingsKey = $registryBase.CreateSubKey('SYSTEM\CurrentControlSet\Services\TairaDPI\Parameters', $true)
        try {
            [Microsoft.Win32.RegistryAclExtensions]::SetAccessControl($settingsKey, $registryAcl)
            $actualAcl = [Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($settingsKey)
            if (-not $actualAcl.AreAccessRulesProtected) { throw 'Registry ACL kalıtımı kapatılamadı.' }
            $settingsKey.SetValue('Settings', '{"autoConnect":false,"method":"auto","manual":{"splitAt":"record2","order":"normal","fakeMode":"off","fakeTtl":3,"tcpReassembly":false},"dns":"cloudflare"}', [Microsoft.Win32.RegistryValueKind]::String)
        } finally { if ($settingsKey) { $settingsKey.Dispose() } }
    } finally { $registryBase.Dispose() }
    Start-Service -Name TairaDPI
    $installedService = Get-Service -Name TairaDPI
    try { $installedService.WaitForStatus('Running', [TimeSpan]::FromSeconds(15)) } finally { $installedService.Dispose() }
    Write-Host "TairaDPI hizmeti kuruldu. Yetkili kullanıcı: $OwnerSid"
    Write-Host 'DPI motoru KAPALI. TairaDPI arayüzünü normal kullanıcı olarak açıp başlatın.'
} catch {
    $failure = $_
    $canRemoveFiles = -not $createdService
    if ($createdService) {
        try {
            Stop-Service -Name TairaDPI -ErrorAction Stop
            $failedService = Get-Service -Name TairaDPI
            try { $failedService.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15)) } finally { $failedService.Dispose() }
            & "$env:SystemRoot\System32\sc.exe" delete TairaDPI | Out-Null
            $canRemoveFiles = $LASTEXITCODE -eq 0
        } catch { Write-Warning 'Hizmet temizlenemedi; korumalı dosyalar korundu. uninstall-service.ps1 ile kaldırın.' }
    }
    # Delete only our known files; never recurse over a computed destination.
    if ($createdDirectory -and $canRemoveFiles) {
        Assert-RegularPath $destination
        foreach ($name in @('taira-service.exe','WinDivert.dll','WinDivert64.sys','LICENSE','WINDIVERT-LICENSE','install-owner.sid')) {
            $target = Join-Path $destination $name
            if (Test-Path -LiteralPath $target -PathType Leaf) { Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue }
        }
        if ((Test-Path -LiteralPath $destination) -and -not (Get-ChildItem -LiteralPath $destination -Force)) { Remove-Item -LiteralPath $destination -Force }
    }
    throw $failure
}
