# Service steps of the TairaDPI installer. The NSIS hooks run this file with
# 64-bit Windows PowerShell 5.1: -Action Stop|Install|Uninstall -InstallDir <dir>.
# Tests dot-source it; then only the functions below are defined.
# The security model is the one in scripts/install-service.ps1. Keep both in step.
param([string]$Action = '', [string]$InstallDir = '')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-StrictMode -Version Latest
# Started from a PowerShell 7 prompt, Windows PowerShell inherits the PowerShell 7
# module path and cannot load Get-FileHash or Get-CimInstance. Use only its own
# module folder; this also keeps profile modules out of this elevated run.
if ($PSVersionTable.PSVersion.Major -lt 6) { $env:PSModulePath = "$PSHOME\Modules" }

$TairaServiceName = 'TairaDPI'
$TairaDriverHashes = [ordered]@{
    'WinDivert.dll' = 'C1E060EE19444A259B2162F8AF0F3FE8C4428A1C6F694DCE20DE194AC8D7D9A2'
    'WinDivert64.sys' = '8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2'
}
$TairaDefaultSettings = '{"autoConnect":false,"method":"auto","manual":{"splitAt":"record2","order":"normal","fakeMode":"off","fakeTtl":3,"tcpReassembly":false},"dns":"cloudflare"}'

function Get-TairaInstallDir {
    return [IO.Path]::GetFullPath((Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'TairaDPI'))
}

function Assert-TairaInstallDir([string]$InstallDir) {
    if (-not [Environment]::Is64BitOperatingSystem -or -not [Environment]::Is64BitProcess) { throw 'Windows x64 ve 64-bit PowerShell gereklidir.' }
    $expected = Get-TairaInstallDir
    # The service runs as LocalSystem from this folder; a folder chosen by the
    # user could sit under a parent that normal users can write to.
    if ([string]::IsNullOrWhiteSpace($InstallDir)) { throw "TairaDPI yalnız $expected klasörüne kurulabilir." }
    $actual = [IO.Path]::GetFullPath($InstallDir).TrimEnd('\')
    if (-not [string]::Equals($actual, $expected, [StringComparison]::OrdinalIgnoreCase)) { throw "TairaDPI yalnız $expected klasörüne kurulabilir." }
}

function Assert-TairaRegularPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    while ($null -ne $item) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Bağlantı/reparse point reddedildi: $($item.FullName)" }
        $item = if ($item -is [IO.DirectoryInfo]) { $item.Parent } else { $item.Directory }
    }
}

# Same rule as valid_sid in crates/service/src/service.rs.
function Test-TairaOwnerSid([string]$Sid) {
    if ([string]::IsNullOrEmpty($Sid) -or $Sid.Length -gt 68) { return $false }
    if ($Sid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$') { return $false }
    try { return ([System.Security.Principal.SecurityIdentifier]::new($Sid).Value -ceq $Sid) } catch { return $false }
}

function Get-TairaServiceCommand([string]$InstallDir, [string]$Sid) {
    return '"' + (Join-Path $InstallDir 'taira-service.exe') + '" --owner-sid=' + $Sid
}

function Get-TairaServiceOwnerSid([string]$PathName, [string]$InstallDir) {
    $prefix = Get-TairaServiceCommand $InstallDir ''
    if (-not $PathName.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Beklenmeyen hizmet yolu/sahibi; işlem durduruldu.' }
    $sid = $PathName.Substring($prefix.Length)
    # Anything after the SID, such as an extra argument, fails this check.
    if (-not (Test-TairaOwnerSid $sid)) { throw 'Beklenmeyen hizmet yolu/sahibi; işlem durduruldu.' }
    return $sid
}

# Returns the owner SID of an existing service after checking it is ours.
function Get-TairaVerifiedServiceSid([object]$Service, [string]$InstallDir) {
    $sid = Get-TairaServiceOwnerSid $Service.PathName $InstallDir
    if ($Service.StartName -ne 'LocalSystem') { throw 'Beklenmeyen hizmet yolu/sahibi; işlem durduruldu.' }
    return $sid
}

function New-TairaDirectoryAcl {
    # Remove inherited write permissions; normal users may only read and run.
    $acl = New-Object System.Security.AccessControl.DirectorySecurity
    $acl.SetAccessRuleProtection($true, $false)
    $acl.SetOwner([System.Security.Principal.SecurityIdentifier]::new('S-1-5-32-544'))
    foreach ($principal in @('S-1-5-18', 'S-1-5-32-544', 'S-1-5-32-545')) {
        $rights = if ($principal -eq 'S-1-5-32-545') { 'ReadAndExecute' } else { 'FullControl' }
        $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule ([System.Security.Principal.SecurityIdentifier]::new($principal)), $rights, 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
    }
    return $acl
}

function New-TairaRegistryAcl {
    $acl = New-Object System.Security.AccessControl.RegistrySecurity
    $acl.SetAccessRuleProtection($true, $false)
    $acl.SetOwner([System.Security.Principal.SecurityIdentifier]::new('S-1-5-32-544'))
    foreach ($principal in @('S-1-5-18', 'S-1-5-32-544')) {
        $acl.AddAccessRule((New-Object System.Security.AccessControl.RegistryAccessRule ([System.Security.Principal.SecurityIdentifier]::new($principal)), 'FullControl', 'ContainerInherit', 'None', 'Allow'))
    }
    return $acl
}

function Assert-TairaDriverFiles([string]$Directory) {
    foreach ($name in @($TairaDriverHashes.Keys)) {
        $path = Join-Path $Directory $name
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "$name eksik veya doğrulanamadı." }
        Assert-TairaRegularPath $path
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $TairaDriverHashes[$name]) { throw "$name eksik veya doğrulanamadı." }
    }
    if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $Directory 'WinDivert64.sys')).Status -ne 'Valid') { throw 'Sürücü imzası doğrulanamadı.' }
}

# The installer may run under another administrator account (UAC credentials).
# The person who will use the interface owns the desktop shell of this session.
function Get-TairaSessionShellOwnerSid {
    try {
        $session = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
        $owners = New-Object 'System.Collections.Generic.List[string]'
        foreach ($shell in @(Get-CimInstance -ClassName Win32_Process -Filter "Name='explorer.exe' AND SessionId=$session")) {
            $result = Invoke-CimMethod -InputObject $shell -MethodName GetOwnerSid
            if ($result.ReturnValue -eq 0 -and $result.Sid -and -not $owners.Contains([string]$result.Sid)) { $owners.Add([string]$result.Sid) }
        }
        if ($owners.Count -eq 1) { return $owners[0] }
    } catch { }
    return $null
}

function Assert-TairaAccountExists([string]$Sid) {
    try { $null = [System.Security.Principal.SecurityIdentifier]::new($Sid).Translate([System.Security.Principal.NTAccount]) }
    catch { throw 'Yetkili kullanıcı hesabı bulunamadı.' }
}

function Resolve-TairaOwnerSid([string]$InstallDir) {
    $marker = Join-Path $InstallDir 'install-owner.sid'
    if (Test-Path -LiteralPath $marker) {
        Assert-TairaRegularPath $marker
        $item = Get-Item -LiteralPath $marker -Force
        if ($item -isnot [IO.FileInfo] -or $item.Length -gt 68) { throw 'Geçersiz kurulum işareti; işlem durduruldu.' }
        $value = [IO.File]::ReadAllText($marker)
        if (-not (Test-TairaOwnerSid $value)) { throw 'Kurulum sahibi doğrulanamadı.' }
        return $value
    }
    $shellOwner = Get-TairaSessionShellOwnerSid
    if (Test-TairaOwnerSid $shellOwner) { return $shellOwner }
    $current = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    if (Test-TairaOwnerSid $current) { return $current }
    throw 'Yetkili kullanıcı belirlenemedi.'
}

function Write-TairaOwnerMarker([string]$InstallDir, [string]$Sid) {
    Set-Content -LiteralPath (Join-Path $InstallDir 'install-owner.sid') -Value $Sid -NoNewline -Encoding ascii
}

function Set-TairaDirectoryAcl([string]$InstallDir) {
    Assert-TairaRegularPath $InstallDir
    Set-Acl -LiteralPath $InstallDir -AclObject (New-TairaDirectoryAcl)
    if (-not (Get-Acl -LiteralPath $InstallDir).AreAccessRulesProtected) { throw 'Klasör izinleri ayarlanamadı.' }
}

function Get-TairaServiceInfo {
    $service = Get-CimInstance -ClassName Win32_Service -Filter "Name='$TairaServiceName'"
    if ($null -eq $service) { return $null }
    return [pscustomobject]@{ PathName = [string]$service.PathName; StartName = [string]$service.StartName; State = [string]$service.State; ProcessId = [int]$service.ProcessId }
}

function New-TairaServiceEntry([string]$Command) {
    New-Service -Name $TairaServiceName -BinaryPathName $Command -DisplayName 'TairaDPI yerel paket motoru' -Description 'TairaDPI yerel kontrol hizmeti. DPI motoru varsayılan olarak kapalıdır.' -StartupType Automatic | Out-Null
}

function Set-TairaServiceSecurity([string]$Sid) {
    # The SID goes into an SDDL string; never pass one that was not checked.
    if (-not (Test-TairaOwnerSid $Sid)) { throw 'Geçerli bir Windows kullanıcı SID değeri gerekli.' }
    # Owner may query identity/status; all motor commands use the private pipe.
    & "$env:SystemRoot\System32\sc.exe" sdset $TairaServiceName "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;LC;;;$Sid)" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Hizmet erişim listesi ayarlanamadı.' }
    & "$env:SystemRoot\System32\sc.exe" privs $TairaServiceName 'SeChangeNotifyPrivilege/SeLoadDriverPrivilege' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Hizmet ayrıcalık sınırı ayarlanamadı.' }
}

# Tests pass a throwaway HKCU key and an ACL that keeps their own access.
function Initialize-TairaSettings {
    param(
        [Microsoft.Win32.RegistryHive]$Hive = [Microsoft.Win32.RegistryHive]::LocalMachine,
        [string]$Path = "SYSTEM\CurrentControlSet\Services\$TairaServiceName\Parameters",
        [System.Security.AccessControl.RegistrySecurity]$Security = (New-TairaRegistryAcl)
    )
    $base =[Microsoft.Win32.RegistryKey]::OpenBaseKey($Hive, [Microsoft.Win32.RegistryView]::Registry64)
    try {
        # A new key inherits the administrator-only ACL of the service key.
        $created = $base.CreateSubKey($path, $true)
        if ($null -eq $created) { throw 'Ayar anahtarı açılamadı.' }
        $created.Dispose()
        $rights = [System.Security.AccessControl.RegistryRights]'ReadKey, SetValue, ChangePermissions, TakeOwnership'
        $key = $base.OpenSubKey($path, [Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree, $rights)
        if ($null -eq $key) { throw 'Ayar anahtarı açılamadı.' }
        try {
            # Apply the ACL to the open handle; Set-Acl can misresolve HKLM: paths.
            if ($PSVersionTable.PSVersion.Major -ge 6) {
                [Microsoft.Win32.RegistryAclExtensions]::SetAccessControl($key, $Security)
                $actual = [Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($key)
            } else {
                $key.SetAccessControl($Security)
                $actual = $key.GetAccessControl()
            }
            if (-not $actual.AreAccessRulesProtected) { throw 'Registry ACL kalıtımı kapatılamadı.' }
            # Never change saved settings; write the default only when missing.
            if (@($key.GetValueNames()) -notcontains 'Settings') {
                $key.SetValue('Settings', $TairaDefaultSettings, [Microsoft.Win32.RegistryValueKind]::String)
            }
        } finally { $key.Dispose() }
    } finally { $base.Dispose() }
}

function Start-TairaServiceEntry {
    Start-Service -Name $TairaServiceName
    $service = Get-Service -Name $TairaServiceName
    try { $service.WaitForStatus('Running', [TimeSpan]::FromSeconds(15)) } finally { $service.Dispose() }
}

function Stop-TairaServiceEntry {
    $info = Get-TairaServiceInfo
    if ($null -eq $info -or $info.State -eq 'Stopped') { return }
    $processId = $info.ProcessId
    Stop-Service -Name $TairaServiceName
    $service = Get-Service -Name $TairaServiceName
    try { $service.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15)) } finally { $service.Dispose() }
    # The process can hold taira-service.exe open after it reports Stopped.
    if ($processId -gt 0) {
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        while ($null -ne (Get-Process -Id $processId -ErrorAction SilentlyContinue)) {
            if ([DateTime]::UtcNow -ge $deadline) { throw 'Hizmet süreci kapanmadı.' }
            Start-Sleep -Milliseconds 250
        }
    }
}

function Remove-TairaServiceEntry {
    & "$env:SystemRoot\System32\sc.exe" delete $TairaServiceName | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Hizmet kaydı kaldırılamadı.' }
}

# A loaded WinDivert driver keeps WinDivert64.sys mapped until a restart or
# `sc stop WinDivert`: Windows refuses to overwrite or delete the file but allows
# a rename. Delete it when possible; otherwise rename it to a free
# WinDivert64.sys.N.old in the same folder, so the installer can write the new
# file and the hooks can delete the side copy, at restart while it is in use.
function Move-TairaDriverFileAside([string]$InstallDir) {
    $path = Join-Path $InstallDir 'WinDivert64.sys'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return }
    Assert-TairaRegularPath $path
    try { [IO.File]::Delete($path); return } catch { }
    for ($index = 1; $index -le 99; $index++) {
        $aside = Join-Path $InstallDir "WinDivert64.sys.$index.old"
        if (Test-Path -LiteralPath $aside) { continue }
        try { [IO.File]::Move($path, $aside); return } catch { break }
    }
    throw 'WinDivert64.sys kullanımda ve yana alınamadı. Bilgisayarı yeniden başlatıp tekrar deneyin.'
}

function Invoke-TairaStop([string]$InstallDir) {
    $service = Get-TairaServiceInfo
    if ($null -ne $service) {
        $null = Get-TairaVerifiedServiceSid $service $InstallDir
        Stop-TairaServiceEntry
    }
    # The driver can stay loaded without the service (for example after the
    # script uninstall); its file blocks the copy either way.
    Move-TairaDriverFileAside $InstallDir
}

function Invoke-TairaInstall([string]$InstallDir) {
    $binary = Join-Path $InstallDir 'taira-service.exe'
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw 'taira-service.exe bulunamadı.' }
    Assert-TairaRegularPath $binary
    Assert-TairaDriverFiles $InstallDir
    Set-TairaDirectoryAcl $InstallDir
    $sid = Resolve-TairaOwnerSid $InstallDir
    Assert-TairaAccountExists $sid
    if (-not (Test-Path -LiteralPath (Join-Path $InstallDir 'install-owner.sid'))) { Write-TairaOwnerMarker $InstallDir $sid }
    $service = Get-TairaServiceInfo
    $created = $false
    if ($null -ne $service) {
        if ((Get-TairaVerifiedServiceSid $service $InstallDir) -cne $sid) { throw 'Var olan TairaDPI hizmeti başka bir kullanıcıya ait; kurulum durduruldu.' }
    } else {
        New-TairaServiceEntry (Get-TairaServiceCommand $InstallDir $sid)
        $created = $true
    }
    try {
        Set-TairaServiceSecurity $sid
        Initialize-TairaSettings
        Start-TairaServiceEntry
    } catch {
        $failure = $_
        # Remove only a service this run created; an existing one stays.
        if ($created) {
            try { Stop-TairaServiceEntry; Remove-TairaServiceEntry }
            catch { Write-Host 'UYARI: Yarım kalan hizmet kaydı temizlenemedi. TairaDPI uygulamasını kaldırıp yeniden kurun.' }
        }
        throw $failure
    }
}

function Invoke-TairaUninstall([string]$InstallDir) {
    $service = Get-TairaServiceInfo
    if ($null -ne $service) {
        $null = Get-TairaVerifiedServiceSid $service $InstallDir
        Stop-TairaServiceEntry
        Remove-TairaServiceEntry
    }
    $marker = Join-Path $InstallDir 'install-owner.sid'
    if (Test-Path -LiteralPath $marker -PathType Leaf) {
        if (-not ((Get-Item -LiteralPath $marker -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { Remove-Item -LiteralPath $marker -Force }
    }
    # The service is already gone here, so a driver file that cannot be moved
    # must not fail the uninstall; the file and folder then stay behind.
    try { Move-TairaDriverFileAside $InstallDir }
    catch { Write-Host 'UYARI: Kullanımdaki WinDivert64.sys yana alınamadı; dosya ve klasör kalabilir. Bilgisayarı yeniden başlattıktan sonra klasörü elle silebilirsiniz.' }
}

function Test-TairaAdministrator {
    $principal = New-Object System.Security.Principal.WindowsPrincipal ([System.Security.Principal.WindowsIdentity]::GetCurrent())
    return $principal.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Invoke-TairaSetup([string]$Action, [string]$InstallDir) {
    if (@('Stop', 'Install', 'Uninstall') -cnotcontains $Action) {
        Write-Host "HATA: Bilinmeyen eylem: $Action"
        return 1
    }
    if (-not (Test-TairaAdministrator)) {
        Write-Host 'HATA: Yönetici izni gerekli.'
        return 1
    }
    try {
        Assert-TairaInstallDir $InstallDir
        $canonical = Get-TairaInstallDir
        Assert-TairaRegularPath ([Environment]::GetFolderPath('ProgramFiles'))
        if (Test-Path -LiteralPath $canonical) { Assert-TairaRegularPath $canonical }
        if ($Action -ceq 'Stop') {
            Invoke-TairaStop $canonical
            Write-Host 'TairaDPI hizmeti dosya değişikliği için hazır.'
        } elseif ($Action -ceq 'Install') {
            Invoke-TairaInstall $canonical
            Write-Host 'TairaDPI hizmeti kuruldu ve çalışıyor. DPI motorunu arayüzden başlatın.'
        } else {
            Invoke-TairaUninstall $canonical
            Write-Host 'TairaDPI hizmeti kaldırıldı. Paylaşılan WinDivert sürücü hizmetine dokunulmadı.'
        }
        return 0
    } catch {
        Write-Host "HATA: $($_.Exception.Message)"
        return 1
    }
}

if ($Action) { exit (Invoke-TairaSetup -Action $Action -InstallDir $InstallDir) }
