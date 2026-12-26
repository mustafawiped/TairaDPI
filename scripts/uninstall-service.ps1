#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not [Environment]::Is64BitProcess) { throw '64-bit PowerShell is required.' }
$programFiles = [Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)
$destination = [IO.Path]::GetFullPath((Join-Path $programFiles 'TairaDPI'))
$checked = Get-Item -LiteralPath $programFiles -Force
while ($null -ne $checked) {
    if ($checked.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'The install path contains a reparse point; uninstall stopped.' }
    $checked = $checked.Parent
}
if ((Test-Path -LiteralPath $destination) -and ((Get-Item -LiteralPath $destination).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The destination is a link/reparse point; operation stopped.' }
if ((Test-Path -LiteralPath $destination) -and -not (Test-Path -LiteralPath (Join-Path $destination 'install-owner.sid'))) { throw 'The TairaDPI install marker was not found; no files were deleted.' }
$ownerSid = $null
if (Test-Path -LiteralPath $destination) {
    $marker = Join-Path $destination 'install-owner.sid'
    $markerInfo = Get-Item -LiteralPath $marker -Force
    if (($markerInfo.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $markerInfo.Length -gt 68) { throw 'Invalid install marker; uninstall stopped.' }
    $ownerSid = Get-Content -LiteralPath $marker -Raw
    if ($ownerSid -cnotmatch '^S-1-5-21-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)-(0|[1-9][0-9]*)$') { throw 'Could not verify the install owner.' }
    $null = [System.Security.Principal.SecurityIdentifier]::new($ownerSid)
}
$service = Get-CimInstance -ClassName Win32_Service -Filter "Name='TairaDPI'"
if ($service) {
    if (-not $ownerSid) { throw 'The service exists but the install marker does not; uninstall stopped.' }
    $expected = '"' + (Join-Path $destination 'taira-service.exe') + '" --owner-sid=' + $ownerSid
    if (-not [string]::Equals($service.PathName, $expected, [StringComparison]::OrdinalIgnoreCase) -or $service.StartName -ne 'LocalSystem') { throw 'Unexpected service path/owner; uninstall stopped.' }
    Stop-Service -Name TairaDPI
    $installedService = Get-Service -Name TairaDPI
    try { $installedService.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15)) } finally { $installedService.Dispose() }
    & "$env:SystemRoot\System32\sc.exe" delete TairaDPI
    if ($LASTEXITCODE) { throw 'Could not remove the service entry.' }
}
foreach ($name in @('taira-service.exe','WinDivert.dll','WinDivert64.sys','LICENSE','WINDIVERT-LICENSE','install-owner.sid')) {
    $target = Join-Path $destination $name
    if (Test-Path -LiteralPath $target -PathType Leaf) {
        if ((Get-Item -LiteralPath $target -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected file link; uninstall stopped.' }
        Remove-Item -LiteralPath $target -Force
    }
}
if ((Test-Path -LiteralPath $destination) -and -not (Get-ChildItem -LiteralPath $destination -Force)) { Remove-Item -LiteralPath $destination }
Write-Host 'The TairaDPI service was removed. DNS/proxy/firewall settings were not changed.'
Write-Host 'The shared WinDivert driver service, which other apps may use, was not touched.'
Write-Host 'You can turn off automatic start of the interface separately in TairaDPI Settings.'
