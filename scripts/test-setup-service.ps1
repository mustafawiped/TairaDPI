# Tests for src-tauri/windows/setup-service.ps1 (the installer's service steps).
# Runs as a normal user under Windows PowerShell 5.1 and PowerShell 7. It never
# touches services, HKLM or Program Files; it creates and deletes one throwaway
# HKCU key. Keep this file ASCII-only.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $repo 'src-tauri\windows\setup-service.ps1')
$testRoot = Join-Path $repo ('.artifacts\setup-tests\' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
$target = Join-Path $testRoot 'A'
$link = Join-Path $testRoot 'J'
$scratch = 'Software\TairaDPI-test-' + [Guid]::NewGuid().ToString('N')
$mappedImages = New-Object 'System.Collections.Generic.List[IntPtr]'
function Assert-True([bool]$Value, [string]$Reason) { if (-not $Value) { throw $Reason } }
function Assert-Rejected([scriptblock]$Action) {
    $rejected = $false
    # A missing command is a broken test, not a rejection.
    try { & $Action | Out-Null } catch [System.Management.Automation.CommandNotFoundException] { throw } catch { $rejected = $true }
    Assert-True $rejected 'Expected rejection did not happen.'
}
$sid = 'S-1-5-21-111-222-333-1001'
$other = 'S-1-5-21-9-9-9-1001'
$dir = 'C:\Program Files\TairaDPI'
$sidType = [System.Security.Principal.SecurityIdentifier]
try {
    # SID rule: same samples as crates/service/src/service.rs.
    Assert-True (Test-TairaOwnerSid $sid) 'valid SID accepted'
    foreach ($bad in @('S-1-5-21-1)(A;;GA;;;WD)', 'S-1-5-21-01-2-3-1001', 'S-1-5-21-1-2-3-4294967296',
                       'S-1-5-21-1-2-3-4-5', 'S-1-5-18', 'S-1-12-1-1-2-3-4', '')) {
        Assert-True (-not (Test-TairaOwnerSid $bad)) "SID rejected: $bad"
    }
    Write-Host 'PASS: owner SID rule'

    $command = Get-TairaServiceCommand $dir $sid
    Assert-True ($command -ceq '"C:\Program Files\TairaDPI\taira-service.exe" --owner-sid=S-1-5-21-111-222-333-1001') 'exact command line'
    Assert-True ((Get-TairaServiceOwnerSid $command $dir) -ceq $sid) 'own command line parsed'
    Assert-Rejected { Get-TairaServiceOwnerSid ($command + ' --debug') $dir }
    Assert-Rejected { Get-TairaServiceOwnerSid (Get-TairaServiceCommand 'C:\Other' $sid) $dir }
    Assert-Rejected { Get-TairaServiceOwnerSid ('C:\Program Files\TairaDPI\taira-service.exe --owner-sid=' + $sid) $dir }
    Assert-Rejected { Get-TairaServiceOwnerSid (Get-TairaServiceCommand $dir 'S-1-5-18') $dir }
    Write-Host 'PASS: service command line'

    $installDir = Get-TairaInstallDir
    Assert-True ($installDir -eq (Join-Path $env:ProgramFiles 'TairaDPI')) 'install dir under Program Files'
    Assert-TairaInstallDir $installDir
    Assert-TairaInstallDir $installDir.ToUpperInvariant()
    Assert-TairaInstallDir ($installDir + '\')
    foreach ($bad in @('C:\TairaDPI', ($installDir + '\sub'), ($installDir + '2'),
                       (Join-Path ${env:ProgramFiles(x86)} 'TairaDPI'), '')) {
        Assert-Rejected { Assert-TairaInstallDir $bad }
    }
    Write-Host 'PASS: fixed install folder'

    $acl = New-TairaDirectoryAcl
    Assert-True $acl.AreAccessRulesProtected 'folder ACL protected'
    Assert-True ($acl.GetOwner($sidType).Value -eq 'S-1-5-32-544') 'folder owner is Administrators'
    $rules = @($acl.GetAccessRules($true, $false, $sidType))
    $expected = @{
        'S-1-5-18' = [System.Security.AccessControl.FileSystemRights]::FullControl
        'S-1-5-32-544' = [System.Security.AccessControl.FileSystemRights]::FullControl
        'S-1-5-32-545' = [System.Security.AccessControl.FileSystemRights]'ReadAndExecute, Synchronize'
    }
    Assert-True ($rules.Count -eq 3) 'folder ACL has three rules'
    Assert-True (@($rules | ForEach-Object { $_.IdentityReference.Value } | Sort-Object -Unique).Count -eq 3) 'folder rules have distinct SIDs'
    foreach ($rule in $rules) {
        $id = $rule.IdentityReference.Value
        Assert-True $expected.ContainsKey($id) "unexpected folder rule: $id"
        Assert-True ($rule.FileSystemRights -eq $expected[$id]) "folder rights: $id"
        Assert-True ($rule.InheritanceFlags -eq [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit') "folder inheritance: $id"
        Assert-True ($rule.PropagationFlags -eq [System.Security.AccessControl.PropagationFlags]::None) "folder propagation: $id"
        Assert-True ($rule.AccessControlType -eq [System.Security.AccessControl.AccessControlType]::Allow) "folder allow: $id"
    }
    $registryAcl = New-TairaRegistryAcl
    Assert-True $registryAcl.AreAccessRulesProtected 'registry ACL protected'
    Assert-True ($registryAcl.GetOwner($sidType).Value -eq 'S-1-5-32-544') 'registry owner is Administrators'
    $registryRules = @($registryAcl.GetAccessRules($true, $false, $sidType))
    Assert-True ($registryRules.Count -eq 2) 'registry ACL has two rules'
    Assert-True ((@($registryRules | ForEach-Object { $_.IdentityReference.Value } | Sort-Object) -join ',') -eq 'S-1-5-18,S-1-5-32-544') 'registry rule SIDs'
    foreach ($rule in $registryRules) {
        Assert-True ($rule.RegistryRights -eq [System.Security.AccessControl.RegistryRights]::FullControl) 'registry rights'
        Assert-True ($rule.InheritanceFlags -eq [System.Security.AccessControl.InheritanceFlags]::ContainerInherit) 'registry inheritance'
        Assert-True ($rule.AccessControlType -eq [System.Security.AccessControl.AccessControlType]::Allow) 'registry allow'
    }
    Write-Host 'PASS: folder and registry ACLs'

    $installScript = [IO.File]::ReadAllText((Join-Path $repo 'scripts\install-service.ps1'))
    $found = @{}
    foreach ($match in [regex]::Matches($installScript, "'(WinDivert(?:64)?\.(?:dll|sys))' = '([0-9A-F]{64})'")) {
        $found[$match.Groups[1].Value] = $match.Groups[2].Value
    }
    Assert-True ($found.Count -eq 2 -and @($TairaDriverHashes.Keys).Count -eq 2) 'two driver hashes'
    foreach ($name in $found.Keys) { Assert-True ($TairaDriverHashes[$name] -ceq $found[$name]) "hash matches install-service.ps1: $name" }
    $settings = [regex]::Match($installScript, "SetValue\('Settings', '([^']+)'")
    Assert-True ($settings.Success -and $TairaDefaultSettings -ceq $settings.Groups[1].Value) 'default settings match install-service.ps1'
    Write-Host 'PASS: values match install-service.ps1'

    $fakeDrivers = Join-Path $testRoot 'drivers'
    New-Item -ItemType Directory -Path $fakeDrivers | Out-Null
    foreach ($name in @('WinDivert.dll', 'WinDivert64.sys')) { Set-Content -LiteralPath (Join-Path $fakeDrivers $name) -Value 'x' -Encoding ascii }
    Assert-Rejected { Assert-TairaDriverFiles $fakeDrivers }
    Assert-TairaDriverFiles (Join-Path $repo 'vendor\windivert')
    Write-Host 'PASS: driver hash and signature check'

    # Setup started from a PowerShell 7 prompt: cmd.exe and setup.exe hand the
    # PowerShell 7 module path to Windows PowerShell unchanged.
    if ($PSVersionTable.PSVersion.Major -ge 6) {
        $probe = Join-Path $testRoot 'module-path-probe.ps1'
        Set-Content -LiteralPath $probe -Encoding ascii -Value @(
            '$ErrorActionPreference = ''Stop'''
            (". '{0}'" -f ((Join-Path $repo 'src-tauri\windows\setup-service.ps1') -replace "'", "''"))
            ("Assert-TairaDriverFiles '{0}'" -f ((Join-Path $repo 'vendor\windivert') -replace "'", "''"))
            '$null = Get-TairaServiceInfo'
            'Write-Output probe-ok'
        )
        $probeOutput = @(& cmd.exe /d /c powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $probe)
        Assert-True ($LASTEXITCODE -eq 0 -and $probeOutput -contains 'probe-ok') 'Windows PowerShell loads its cmdlets under a PowerShell 7 module path'
        Write-Host 'PASS: module path from a PowerShell 7 prompt'
    } else { Write-Host 'SKIP: module path probe runs in the PowerShell 7 pass' }

    New-Item -ItemType Directory -Path $target | Out-Null
    Set-Content -LiteralPath (Join-Path $target 'f') -Value 'x' -Encoding ascii
    New-Item -ItemType Junction -Path $link -Target $target | Out-Null
    Assert-Rejected { Assert-TairaRegularPath (Join-Path $link 'f') }
    Assert-TairaRegularPath (Join-Path $target 'f')
    [IO.Directory]::Delete($link, $false)
    Write-Host 'PASS: reparse points rejected'

    $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $session = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
    if (@(Get-Process -Name explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $session }).Count -gt 0) {
        Assert-True ((Get-TairaSessionShellOwnerSid) -eq $me) 'session shell owner is the current user'
        Write-Host 'PASS: session shell owner'
    } else { Write-Host 'SKIP: no explorer.exe in this session' }

    $setupBytes = [IO.File]::ReadAllBytes((Join-Path $repo 'src-tauri\windows\setup-service.ps1'))
    Assert-True ($setupBytes.Length -gt 3 -and $setupBytes[0] -eq 0xEF -and $setupBytes[1] -eq 0xBB -and $setupBytes[2] -eq 0xBF) 'setup-service.ps1 has a UTF-8 BOM'
    Assert-True (@([IO.File]::ReadAllBytes($PSCommandPath) | Where-Object { $_ -ge 0x80 }).Count -eq 0) 'test file is ASCII-only'
    # The scripts are English-only; ASCII also survives every console code page.
    $setupText = [Text.Encoding]::ASCII.GetString($setupBytes, 3, $setupBytes.Length - 3)
    Assert-True (@($setupBytes[3..($setupBytes.Length - 1)] | Where-Object { $_ -ge 0x80 }).Count -eq 0) 'setup-service.ps1 is ASCII-only after its BOM'
    Assert-True ($setupText.Contains('ERROR: Administrator rights are required.')) 'setup-service.ps1 messages are English'
    foreach ($script in @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.ps1' -File)) {
        Assert-True (@([IO.File]::ReadAllBytes($script.FullName) | Where-Object { $_ -ge 0x80 }).Count -eq 0) "script is ASCII-only: $($script.Name)"
    }
    Write-Host 'PASS: file encodings'

    # A loaded driver keeps WinDivert64.sys mapped as an image: Windows refuses
    # to overwrite or delete the file but allows a rename. LoadLibraryEx with
    # LOAD_LIBRARY_AS_IMAGE_RESOURCE maps a copy the same way, without admin.
    if (-not ('TairaTest.ImageMap' -as [type])) {
        Add-Type -Namespace TairaTest -Name ImageMap -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern IntPtr LoadLibraryExW(string fileName, IntPtr reserved, uint flags);
[DllImport("kernel32.dll", SetLastError = true)]
public static extern bool FreeLibrary(IntPtr module);
'@
    }
    $driverSource = Join-Path $repo 'vendor\windivert\WinDivert64.sys'
    $asideDir = Join-Path $testRoot 'aside'
    New-Item -ItemType Directory -Path $asideDir | Out-Null
    $driverPath = Join-Path $asideDir 'WinDivert64.sys'
    Move-TairaDriverFileAside $asideDir
    Copy-Item -LiteralPath $driverSource -Destination $driverPath
    Move-TairaDriverFileAside $asideDir
    Assert-True (@(Get-ChildItem -LiteralPath $asideDir -Force).Count -eq 0) 'driver file not in use is deleted, nothing set aside'
    foreach ($round in 1..2) {
        Copy-Item -LiteralPath $driverSource -Destination $driverPath
        $image = [TairaTest.ImageMap]::LoadLibraryExW($driverPath, [IntPtr]::Zero, 0x20)
        Assert-True ($image -ne [IntPtr]::Zero) 'driver copy mapped as an image'
        $mappedImages.Add($image)
        $deleted = $true
        try { [IO.File]::Delete($driverPath) } catch { $deleted = $false }
        Assert-True (-not $deleted) 'a mapped driver file cannot be deleted (test precondition)'
        Move-TairaDriverFileAside $asideDir
        Assert-True (-not (Test-Path -LiteralPath $driverPath)) "mapped driver file moved away, round $round"
        Assert-True (Test-Path -LiteralPath (Join-Path $asideDir "WinDivert64.sys.$round.old") -PathType Leaf) "side copy WinDivert64.sys.$round.old"
    }
    Write-Host 'PASS: driver file in use is set aside'

    # Settings guard on a real key: a throwaway HKCU key stands in for the
    # service's HKLM Parameters key; its ACL keeps this user's own access.
    Assert-True ((Get-Command Initialize-TairaSettings).Parameters.ContainsKey('Hive')) 'Initialize-TairaSettings accepts a stand-in key'
    $scratchAcl = New-Object System.Security.AccessControl.RegistrySecurity
    $scratchAcl.SetAccessRuleProtection($true, $false)
    $scratchAcl.AddAccessRule((New-Object System.Security.AccessControl.RegistryAccessRule ([System.Security.Principal.SecurityIdentifier]::new($me)), 'FullControl', 'ContainerInherit', 'None', 'Allow'))
    Initialize-TairaSettings -Hive CurrentUser -Path "$scratch\Parameters" -Security $scratchAcl
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$scratch\Parameters", $true)
    try {
        Assert-True ($key.GetValue('Settings') -ceq $TairaDefaultSettings) 'missing Settings gets the default'
        $keyAcl = if ($PSVersionTable.PSVersion.Major -ge 6) { [Microsoft.Win32.RegistryAclExtensions]::GetAccessControl($key) } else { $key.GetAccessControl() }
        Assert-True $keyAcl.AreAccessRulesProtected 'settings key ACL protected'
        $key.SetValue('Settings', '{"dns":"quad9"}', [Microsoft.Win32.RegistryValueKind]::String)
    } finally { $key.Dispose() }
    Initialize-TairaSettings -Hive CurrentUser -Path "$scratch\Parameters" -Security $scratchAcl
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("$scratch\Parameters")
    try { Assert-True ($key.GetValue('Settings') -ceq '{"dns":"quad9"}') 'existing Settings kept' } finally { $key.Dispose() }
    Write-Host 'PASS: settings key keeps saved settings'

    $code = @(Invoke-TairaSetup -Action 'Bogus' -InstallDir $installDir 6>$null)
    Assert-True ($code.Count -eq 1 -and $code[0] -eq 1) 'unknown action returns 1'
    $principal = New-Object System.Security.Principal.WindowsPrincipal([System.Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $code = @(Invoke-TairaSetup -Action 'Install' -InstallDir $installDir 6>$null)
        Assert-True ($code.Count -eq 1 -and $code[0] -eq 1) 'install without admin returns 1'
        Write-Host 'PASS: entry point refuses unknown actions and normal users'
    } else { Write-Host 'SKIP: elevated session; admin refusal not tested' }

    # From here on the service, registry and ACL primitives are fakes that
    # record calls; the action logic above them is the real code.
    function Use-TairaFakes($Service = $null, $ShellSid = $null, [switch]$FailStart, [switch]$FailAside) {
        $script:calls = New-Object 'System.Collections.Generic.List[string]'
        $script:fakeService = $Service
        $script:fakeShellSid = $ShellSid
        $script:failStart = [bool]$FailStart
        $script:failAside = [bool]$FailAside
        $script:newCommand = $null
    }
    function Get-CallCount([string]$Name) { return @($script:calls | Where-Object { $_ -eq $Name }).Count }
    function New-FakeInstallDir([string]$Marker) {
        $path = Join-Path $testRoot ('install-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $path | Out-Null
        New-Item -ItemType File -Path (Join-Path $path 'taira-service.exe') | Out-Null
        if ($Marker) { Set-Content -LiteralPath (Join-Path $path 'install-owner.sid') -Value $Marker -NoNewline -Encoding ascii }
        return $path
    }
    function New-FakeService([string]$InstallDir, [string]$Sid, [string]$StartName = 'LocalSystem') {
        return [pscustomobject]@{ PathName = (Get-TairaServiceCommand $InstallDir $Sid); StartName = $StartName; State = 'Running'; ProcessId = 0 }
    }
    function Assert-TairaDriverFiles([string]$Directory) { }
    function Set-TairaDirectoryAcl([string]$InstallDir) { }
    function Assert-TairaAccountExists([string]$Sid) { }
    function Get-TairaSessionShellOwnerSid { return $script:fakeShellSid }
    function Get-TairaServiceInfo { return $script:fakeService }
    function New-TairaServiceEntry([string]$Command) { $script:calls.Add('New'); $script:newCommand = $Command }
    function Set-TairaServiceSecurity([string]$Sid) { $script:calls.Add('Security') }
    function Initialize-TairaSettings { $script:calls.Add('Settings') }
    function Start-TairaServiceEntry { $script:calls.Add('Start'); if ($script:failStart) { throw 'fake start failure' } }
    function Stop-TairaServiceEntry { $script:calls.Add('Stop') }
    function Remove-TairaServiceEntry { $script:calls.Add('Remove') }
    function Move-TairaDriverFileAside([string]$InstallDir) { $script:calls.Add('Aside'); if ($script:failAside) { throw 'fake aside failure' } }

    Use-TairaFakes -ShellSid $sid
    Assert-True ((Resolve-TairaOwnerSid (New-FakeInstallDir $other)) -ceq $other) 'marker wins over session owner'
    Assert-True ((Resolve-TairaOwnerSid (New-FakeInstallDir '')) -ceq $sid) 'session owner used without marker'
    Use-TairaFakes
    if (Test-TairaOwnerSid $me) { Assert-True ((Resolve-TairaOwnerSid (New-FakeInstallDir '')) -ceq $me) 'current user used last' }
    Assert-Rejected { Resolve-TairaOwnerSid (New-FakeInstallDir 'S-1-5-18') }
    Write-Host 'PASS: owner resolution order'

    $path = New-FakeInstallDir $sid
    Use-TairaFakes -FailStart
    Assert-Rejected { Invoke-TairaInstall $path }
    Assert-True ((Get-CallCount 'New') -eq 1 -and (Get-CallCount 'Remove') -eq 1) 'service created in this run is removed after a failure'
    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService $path $sid) -FailStart
    Assert-Rejected { Invoke-TairaInstall $path }
    Assert-True ((Get-CallCount 'New') -eq 0 -and (Get-CallCount 'Remove') -eq 0) 'existing service is never removed'
    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService $path $other)
    Assert-Rejected { Invoke-TairaInstall $path }
    Assert-True ($script:calls.Count -eq 0) 'existing service with another owner rejected before changes'
    $path = New-FakeInstallDir ''
    Use-TairaFakes -ShellSid $sid
    Invoke-TairaInstall $path
    $marker = Join-Path $path 'install-owner.sid'
    Assert-True ((Get-Content -LiteralPath $marker -Raw) -ceq $sid -and (Get-Item -LiteralPath $marker).Length -eq $sid.Length) 'marker written without newline'
    Assert-True ($script:newCommand -ceq (Get-TairaServiceCommand $path $sid)) 'service created with the exact command line'
    Assert-True ((Get-CallCount 'Start') -eq 1 -and (Get-CallCount 'Remove') -eq 0) 'new service started and kept'
    Write-Host 'PASS: install creates, verifies and rolls back'

    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService $path $sid)
    Invoke-TairaUninstall $path
    Assert-True (($script:calls -join ',') -ceq 'Stop,Remove,Aside') 'own service stopped and removed, then the driver file set aside'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $path 'install-owner.sid'))) 'marker removed on uninstall'
    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService $path $sid) -FailAside
    Invoke-TairaUninstall $path 6>$null
    Assert-True (($script:calls -join ',') -ceq 'Stop,Remove,Aside') 'a driver file that stays does not fail the uninstall'
    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService 'C:\Other' $sid)
    Assert-Rejected { Invoke-TairaUninstall $path }
    Assert-True ($script:calls.Count -eq 0 -and (Test-Path -LiteralPath (Join-Path $path 'install-owner.sid'))) 'service in another folder kept'
    $path = New-FakeInstallDir $sid
    Use-TairaFakes
    Invoke-TairaUninstall $path
    Assert-True (($script:calls -join ',') -ceq 'Aside' -and -not (Test-Path -LiteralPath (Join-Path $path 'install-owner.sid'))) 'marker removed and driver file set aside without a service'
    Write-Host 'PASS: uninstall'

    $path = New-FakeInstallDir $sid
    Use-TairaFakes -Service (New-FakeService 'C:\Other' $sid)
    Assert-Rejected { Invoke-TairaStop $path }
    Assert-True ($script:calls.Count -eq 0) 'service in another folder not stopped'
    Use-TairaFakes -Service (New-FakeService $path $sid 'NT AUTHORITY\LocalService')
    Assert-Rejected { Invoke-TairaStop $path }
    Assert-True ($script:calls.Count -eq 0) 'service under another account not stopped'
    Use-TairaFakes -Service (New-FakeService $path $sid)
    Invoke-TairaStop $path
    Assert-True (($script:calls -join ',') -ceq 'Stop,Aside') 'own service stopped, then the driver file set aside'
    Use-TairaFakes
    Invoke-TairaStop $path
    Assert-True (($script:calls -join ',') -ceq 'Aside') 'without a service only the driver file is set aside'
    Use-TairaFakes -FailAside
    Assert-Rejected { Invoke-TairaStop $path }
    Write-Host 'PASS: stop'

    # Entry point success path: the three actions are fakes; the folder check,
    # the dispatch and the exit code are the real code.
    function Test-TairaAdministrator { return $true }
    function Invoke-TairaStop([string]$InstallDir) { $script:calls.Add("Stop:$InstallDir") }
    function Invoke-TairaInstall([string]$InstallDir) { $script:calls.Add("Install:$InstallDir"); if ($script:failStart) { throw 'fake install failure' } }
    function Invoke-TairaUninstall([string]$InstallDir) { $script:calls.Add("Uninstall:$InstallDir") }
    foreach ($action in @('Stop', 'Install', 'Uninstall')) {
        Use-TairaFakes
        $code = @(Invoke-TairaSetup -Action $action -InstallDir ($installDir + '\') 6>$null)
        Assert-True ($code.Count -eq 1 -and $code[0] -eq 0) "$action returns exactly 0"
        Assert-True (($script:calls -join '|') -ceq ($action + ':' + $installDir)) "$action runs once on the fixed folder"
    }
    Use-TairaFakes -FailStart
    $code = @(Invoke-TairaSetup -Action 'Install' -InstallDir $installDir 6>$null)
    Assert-True ($code.Count -eq 1 -and $code[0] -eq 1) 'failed action returns exactly 1'
    Use-TairaFakes
    $code = @(Invoke-TairaSetup -Action 'Stop' -InstallDir 'C:\TairaDPI' 6>$null)
    Assert-True ($code.Count -eq 1 -and $code[0] -eq 1 -and $script:calls.Count -eq 0) 'other folder returns exactly 1 and runs nothing'
    Write-Host 'PASS: entry point success path'

    # Packaging: one version everywhere; installer-only settings stay in the
    # overlay so cargo clippy/test never need the bundled resources.
    $package = Get-Content -LiteralPath (Join-Path $repo 'package.json') -Raw | ConvertFrom-Json
    $tauri = Get-Content -LiteralPath (Join-Path $repo 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
    $cargoVersion = [regex]::Match([IO.File]::ReadAllText((Join-Path $repo 'Cargo.toml')), '(?m)^\[workspace\.package\]\s*$[^\[]*?^version\s*=\s*"([^"]*)"')
    Assert-True ($package.version -ceq '0.5.0') "package.json version is 0.5.0, found $($package.version)"
    Assert-True ($tauri.version -ceq '0.5.0') "tauri.conf.json version is 0.5.0, found $($tauri.version)"
    Assert-True ($cargoVersion.Success -and $cargoVersion.Groups[1].Value -ceq '0.5.0') 'Cargo workspace version is 0.5.0'
    Write-Host 'PASS: version 0.5.0'

    Assert-True ($null -eq $tauri.bundle.PSObject.Properties['resources']) 'main Tauri config has no bundle resources'
    $installer = Get-Content -LiteralPath (Join-Path $repo 'src-tauri\tauri.installer.conf.json') -Raw | ConvertFrom-Json
    Assert-True ($installer.bundle.active -eq $true) 'installer overlay turns bundling on'
    $resources = @($installer.bundle.resources.PSObject.Properties | ForEach-Object { $_.Name + ' => ' + $_.Value })
    $expectedResources = @(
        '../target/release/taira-service.exe => taira-service.exe',
        '../vendor/windivert/WinDivert.dll => WinDivert.dll',
        '../vendor/windivert/WinDivert64.sys => WinDivert64.sys',
        '../vendor/windivert/LICENSE => LICENSE',
        '../LICENSE => TAIRADPI-LICENSE',
        '../THIRD_PARTY_NOTICES.md => THIRD_PARTY_NOTICES.md',
        '../public/fonts/Inter-LICENSE.txt => INTER-LICENSE.txt'
    )
    Assert-True (($resources -join '|') -ceq ($expectedResources -join '|')) 'installer resources are the seven expected pairs'
    $nsis = $installer.bundle.windows.nsis
    Assert-True ($nsis.installMode -ceq 'perMachine') 'per-machine install'
    Assert-True ((@($nsis.languages) -join ',') -ceq 'English,Turkish') 'installer languages are English (the fallback), then Turkish'
    Assert-True ($nsis.displayLanguageSelector -eq $false) 'the Windows UI language picks the installer language'
    Assert-True ($nsis.installerHooks -ceq 'windows/installer-hooks.nsh') 'installer hooks path'
    $npmScript = $package.scripts.PSObject.Properties['desktop:installer']
    Assert-True ($null -ne $npmScript -and $npmScript.Value -ceq 'tauri build --bundles nsis --config src-tauri/tauri.installer.conf.json') 'npm desktop:installer script'
    $hooksBytes = [IO.File]::ReadAllBytes((Join-Path $repo 'src-tauri\windows\installer-hooks.nsh'))
    Assert-True ($hooksBytes.Length -gt 3 -and $hooksBytes[0] -eq 0xEF -and $hooksBytes[1] -eq 0xBB -and $hooksBytes[2] -eq 0xBF) 'installer-hooks.nsh has a UTF-8 BOM'
    $hooks = [Text.Encoding]::UTF8.GetString($hooksBytes)
    foreach ($macro in @('NSIS_HOOK_PREINSTALL', 'NSIS_HOOK_POSTINSTALL', 'NSIS_HOOK_PREUNINSTALL', 'NSIS_HOOK_POSTUNINSTALL')) {
        Assert-True ($hooks -cmatch "(?m)^!macro $macro\s*$") "hooks define $macro"
    }
    # The Stop/Uninstall actions set a driver file in use aside; only those side
    # copies may wait for a restart, never the live WinDivert64.sys path.
    Assert-True ($hooks.Contains('Delete /REBOOTOK "$INSTDIR\WinDivert64.sys.*.old"')) 'side copies are deleted, at restart if in use'
    Assert-True (-not $hooks.Contains('Delete /REBOOTOK "$INSTDIR\WinDivert64.sys"')) 'the live driver path is never left to a restart'
    Assert-True ($hooks -cmatch '(?m)^\s*SetRebootFlag false\s*$') 'no restart prompt for side copies'
    Assert-True ($hooks -cmatch '(?m)^!define MUI_CUSTOMFUNCTION_GUIINIT TairaKeepSettings\s*$') 'an update selects keeping the settings'
    $textNames = foreach ($language in 'English', 'Turkish') {
        Assert-True ($nsis.customLanguageFiles.$language -ceq "windows/$language.nsh") "$language installer texts path"
        $textBytes = [IO.File]::ReadAllBytes((Join-Path $repo "src-tauri\windows\$language.nsh"))
        Assert-True ($textBytes[0] -ne 0xEF) "$language.nsh has no BOM: Tauri adds one, and makensis rejects two"
        $texts = [Text.Encoding]::UTF8.GetString($textBytes)
        if ($language -ceq 'English') { Assert-True ($texts -cmatch '(?m)^Function TairaKeepSettings\s*$') 'English.nsh defines TairaKeepSettings' }
        ([regex]::Matches($texts, '(?m)^LangString (\w+) ') | ForEach-Object { $_.Groups[1].Value }) -join ','
    }
    Assert-True ($textNames[0].Length -gt 0 -and $textNames[0] -ceq $textNames[1]) 'both installer languages have the same texts'
    Write-Host 'PASS: installer configuration'

    # Every installer text goes through the two message macros with a Turkish and
    # an English version; Turkish shows only when the installer runs in Turkish.
    foreach ($show in @(@('TAIRA_STOP_MESSAGE', 'MessageBox MB_ICONSTOP\|MB_OK', ' /SD IDOK'), @('TAIRA_DETAIL', 'DetailPrint', ''))) {
        $body = '(?m)^!macro ' + $show[0] + ' TURKISH ENGLISH\r?\n  \$\{If\} \$LANGUAGE == 1055\r?\n    ' + $show[1] + ' "\$\{TURKISH\}"' + $show[2] +
            '\r?\n  \$\{Else\}\r?\n    ' + $show[1] + ' "\$\{ENGLISH\}"' + $show[2] + '\r?\n  \$\{EndIf\}\r?\n!macroend\r?$'
        Assert-True ($hooks -cmatch $body) "$($show[0]) picks the text by installer language"
    }
    Assert-True ([regex]::Matches($hooks, '(?m)^\s*(?:MessageBox|DetailPrint)\b').Count -eq 4) 'no hook text bypasses the message macros'
    $messages = [regex]::Matches($hooks, '(?m)^\s*!insertmacro (?:TAIRA_STOP_MESSAGE|TAIRA_DETAIL) \\\r?\n\s*"([^"\r\n]+)" \\\r?\n\s*"([^"\r\n]+)"\r?$')
    Assert-True ($messages.Count -eq 5 -and [regex]::Matches($hooks, '!insertmacro (?:TAIRA_STOP_MESSAGE|TAIRA_DETAIL)\b').Count -eq 5) 'five hook messages, each with two texts'
    foreach ($message in $messages) {
        Assert-True ($message.Groups[1].Value -cmatch '[^\x00-\x7F]') "Turkish text comes first: $($message.Groups[2].Value)"
        Assert-True ($message.Groups[2].Value -cnotmatch '[^\x00-\x7F]') "English text comes second: $($message.Groups[2].Value)"
    }
    Write-Host 'PASS: installer messages in English and Turkish'

    # Read as text only: the build script itself never runs here.
    $buildScript = [IO.File]::ReadAllText((Join-Path $repo 'scripts\build.ps1'))
    Assert-True ($buildScript.Contains("Copy-Item -LiteralPath 'README.md','README.tr.md','THIRD_PARTY_NOTICES.md'")) 'both README files are copied'
    $packageFiles = [regex]::Match($buildScript, '(?m)^\s*\$files = @\(([^)]*)\)').Groups[1].Value
    foreach ($name in @('README.md', 'README.tr.md', 'GETTING-STARTED.txt')) { Assert-True ($packageFiles.Contains("'$name'")) "package lists, hashes and archives $name" }
    Assert-True ($buildScript.Contains("(Join-Path `$out 'GETTING-STARTED.txt') -Value `$instructions")) 'the guide is written as GETTING-STARTED.txt'
    Write-Host 'PASS: package file list'

    Write-Host ('Setup script tests passed (PowerShell {0}).' -f $PSVersionTable.PSVersion)
} finally {
    foreach ($image in $mappedImages) { $null = [TairaTest.ImageMap]::FreeLibrary($image) }
    if (Test-Path -LiteralPath $link) { [IO.Directory]::Delete($link, $false) }
    Remove-Item -LiteralPath $testRoot -Recurse -Force -ErrorAction SilentlyContinue
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($scratch, $false)
}
