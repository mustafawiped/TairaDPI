#Requires -Version 7.2
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot\service-update-files.ps1"
$testRoot = Join-Path (Split-Path -Parent $PSScriptRoot) ('.artifacts\update-tests\' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
function Assert-True([bool]$Value, [string]$Reason) { if (-not $Value) { throw $Reason } }
function Assert-Rejected([scriptblock]$Action) {
    $rejected = $false
    try { & $Action | Out-Null } catch { $rejected = $true }
    Assert-True $rejected 'Expected rejection did not happen.'
}
$source = Join-Path $testRoot 'new.bin'
$binary = Join-Path $testRoot 'current.bin'
$stage = Join-Path $testRoot 'stage.bin'
$backup = Join-Path $testRoot 'backup.bin'
[IO.File]::WriteAllBytes($source, [byte[]](1,2,3,4,5))
[IO.File]::WriteAllBytes($binary, [byte[]](7,8,9))
$oldHash = (Get-FileHash $binary).Hash
$newHash = New-TairaUpdateStage $source $stage
Assert-True ((Get-FileHash $stage).Hash -eq $newHash) 'Stage differs.'
Assert-Rejected { New-TairaUpdateStage $source $stage }
Assert-True ((Get-FileHash $stage).Hash -eq $newHash) 'Existing stage was overwritten.'
Switch-TairaServiceBinary $stage $binary $backup $newHash
Assert-True ((Get-FileHash $binary).Hash -eq $newHash) 'Promotion failed.'
Assert-True ((Get-FileHash $backup).Hash -eq $oldHash) 'Backup differs.'
Assert-Rejected { Restore-TairaServiceBinary $binary $backup ('0' * 64) }
Assert-True ((Get-FileHash $binary).Hash -eq $newHash) 'Rejected recovery modified destination.'
Restore-TairaServiceBinary $binary $backup $oldHash
Assert-True ((Get-FileHash $binary).Hash -eq $oldHash) 'Rollback failed.'
[IO.File]::Copy($binary, $backup)
$missing = Join-Path $testRoot 'missing-current.bin'
Restore-TairaServiceBinary $missing $backup $oldHash
Assert-True ((Get-FileHash $missing).Hash -eq $oldHash) 'Missing-destination rollback failed.'
Write-Host 'PASS: stage, collision rejection, promotion, corrupt-backup rejection, rollback'

$null = New-TairaUpdateStage $source $stage
[IO.File]::WriteAllBytes($stage, [byte[]](0,0,0))
Assert-Rejected { Switch-TairaServiceBinary $stage $binary $backup $newHash }
Assert-True ((Get-FileHash $binary).Hash -eq $oldHash) 'Tampered stage modified original.'
$lockedStage = Join-Path $testRoot 'locked-stage.bin'
$writer = [IO.File]::Open($source, 'Open', 'ReadWrite', 'Read')
try { Assert-Rejected { New-TairaUpdateStage $source $lockedStage } } finally { $writer.Dispose() }
Assert-True (-not (Test-Path $lockedStage)) 'Write-locked source created stage.'
$empty = Join-Path $testRoot 'empty.bin'
[IO.File]::WriteAllBytes($empty, [byte[]]@())
Assert-Rejected { New-TairaUpdateStage $empty $lockedStage }
Write-Host 'PASS: tampered stage, concurrent writer, empty input rejected'

# Pure ACL objects: do not alter permissions on the machine.
$acl = [Security.AccessControl.DirectorySecurity]::new()
$acl.SetOwner([Security.Principal.SecurityIdentifier]::new('S-1-5-32-544'))
foreach ($sid in @('S-1-5-18','S-1-5-32-544','S-1-5-32-545')) {
    $rights = if ($sid -eq 'S-1-5-32-545') { 'ReadAndExecute' } else { 'FullControl' }
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.SecurityIdentifier]::new($sid), $rights, 'Allow'))
}
Assert-TairaProtectedAcl $acl
$nullDacl = [Security.AccessControl.DirectorySecurity]::new()
$nullDacl.SetSecurityDescriptorSddlForm('O:BAG:BA')
Assert-Rejected { Assert-TairaProtectedAcl $nullDacl }
foreach ($right in @('WriteData','AppendData','DeleteSubdirectoriesAndFiles','Delete','ChangePermissions','TakeOwnership','WriteAttributes','WriteExtendedAttributes')) {
    $bad = [Security.AccessControl.DirectorySecurity]::new()
    $bad.SetSecurityDescriptorSddlForm($acl.GetSecurityDescriptorSddlForm('All'))
    $bad.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.SecurityIdentifier]::new('S-1-1-0'), $right, 'Allow'))
    Assert-Rejected { Assert-TairaProtectedAcl $bad }
}
$acl.SetOwner([Security.Principal.SecurityIdentifier]::new('S-1-5-21-1-2-3-1001'))
Assert-Rejected { Assert-TairaProtectedAcl $acl }
Write-Host 'PASS: trusted ACL accepted; all mutating rights and untrusted owner rejected'
# Tiny fixtures remain in this uniquely named workspace directory for diagnosis.
Write-Host "Update file tests passed: $testRoot"
