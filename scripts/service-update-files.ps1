# File-only update primitives. No service, registry, network, or elevation side effects.
Set-StrictMode -Version Latest
function Assert-TairaRegularPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    while ($null -ne $item) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse point rejected: $Path" }
        $item = if ($item -is [IO.DirectoryInfo]) { $item.Parent } else { $item.Directory }
    }
}
function Assert-TairaProtectedAcl([System.Security.AccessControl.FileSystemSecurity]$Acl) {
    $trusted = @('S-1-5-18','S-1-5-32-544')
    $descriptor = [Security.AccessControl.RawSecurityDescriptor]::new($Acl.GetSecurityDescriptorBinaryForm(), 0)
    if ($null -eq $descriptor.DiscretionaryAcl) { throw 'Null DACL rejected.' }
    if ($Acl.GetOwner([System.Security.Principal.SecurityIdentifier]).Value -notin $trusted) {
        throw 'The owner of an installed object must be SYSTEM or Administrators.'
    }
    # Create/write/append/delete-child/delete/change-permissions/take-ownership.
    $mutating = 0x000D0156
    foreach ($rule in $Acl.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -eq 'Allow' -and
            $rule.IdentityReference.Value -notin $trusted -and
            ([int]$rule.FileSystemRights -band $mutating)) {
            throw 'An installed object grants write access to an untrusted account; update stopped.'
        }
    }
}
function New-TairaUpdateStage([string]$Source, [string]$Stage) {
    Assert-TairaRegularPath $Source
    Assert-TairaRegularPath (Split-Path -Parent $Stage)
    if (Test-Path -LiteralPath $Stage) { throw 'The staging file already exists; it was not overwritten.' }
    $inputFile = $null
    $outputFile = $null
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        # SAME handle for hash/copy; deny writes and deletion throughout.
        $inputFile = [IO.File]::Open($Source, 'Open', 'Read', 'Read')
        if ($inputFile.Length -eq 0 -or $inputFile.Length -gt 64MB) { throw 'The service EXE size is invalid.' }
        $hash = [Convert]::ToHexString($sha.ComputeHash($inputFile))
        $inputFile.Position = 0
        $outputFile = [IO.File]::Open($Stage, 'CreateNew', 'ReadWrite', 'None')
        $inputFile.CopyTo($outputFile)
        $outputFile.Flush($true)
        $outputFile.Position = 0
        if ([Convert]::ToHexString($sha.ComputeHash($outputFile)) -cne $hash) { throw 'Could not verify the staged EXE.' }
        return $hash
    } finally {
        if ($outputFile) { $outputFile.Dispose() }
        if ($inputFile) { $inputFile.Dispose() }
        $sha.Dispose()
    }
}
function Switch-TairaServiceBinary([string]$Stage, [string]$Binary, [string]$Backup, [string]$ExpectedHash) {
    foreach ($path in @($Stage,$Binary)) { Assert-TairaRegularPath $path }
    if (Test-Path -LiteralPath $Backup) { throw 'The update backup already exists; it was not overwritten.' }
    if ((Get-FileHash -LiteralPath $Stage -Algorithm SHA256).Hash -cne $ExpectedHash) {
        throw 'The staging file changed; the service EXE was not touched.'
    }
    # Same protected directory/volume; preserve ACLs, fail on metadata errors.
    [IO.File]::Replace($Stage, $Binary, $Backup, $false)
    if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -cne $ExpectedHash) { throw 'Could not verify the replaced EXE.' }
}
function Restore-TairaServiceBinary([string]$Binary, [string]$Backup, [string]$ExpectedHash) {
    Assert-TairaRegularPath $Backup
    if ((Get-FileHash -LiteralPath $Backup -Algorithm SHA256).Hash -cne $ExpectedHash) { throw 'Could not verify the integrity of the old EXE backup.' }
    if (Test-Path -LiteralPath $Binary) {
        Assert-TairaRegularPath $Binary
        [IO.File]::Replace($Backup, $Binary, [System.Management.Automation.Language.NullString]::Value, $false)
    } else {
        # ReplaceFile can fail after renaming the old destination.
        [IO.File]::Move($Backup, $Binary)
    }
    if ((Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash -cne $ExpectedHash) { throw 'Could not verify the restored EXE.' }
}
