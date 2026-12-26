$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $repo 'vendor'
$archive = Join-Path $vendor 'WinDivert-2.2.2-A.zip'
$destination = Join-Path $vendor 'windivert'
$expectedArchive = '63CB41763BB4B20F600B6DE04E991A9C2BE73279E317D4D82F237B150C5F3F15'
$hashes = @{
    'WinDivert.dll' = 'C1E060EE19444A259B2162F8AF0F3FE8C4428A1C6F694DCE20DE194AC8D7D9A2'
    'WinDivert64.sys' = '8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2'
}
New-Item -ItemType Directory -Path $destination -Force | Out-Null
# Antivirus engines may quarantine the release archive (it bundles sample tools), so
# reuse the vendored binaries when they still match the pinned hashes and signature.
$verified = $true
foreach ($name in $hashes.Keys) {
    $path = Join-Path $destination $name
    if (-not (Test-Path -LiteralPath $path) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hashes[$name]) { $verified = $false }
}
if ($verified -and (Get-AuthenticodeSignature -LiteralPath (Join-Path $destination 'WinDivert64.sys')).Status -eq 'Valid') {
    Write-Host 'WinDivert 2.2.2-A x64 is already verified; the archive was not downloaded. The driver was not loaded.'
    return
}
if (-not (Test-Path -LiteralPath $archive)) {
    Invoke-WebRequest -Uri 'https://github.com/basil00/WinDivert/releases/download/v2.2.2/WinDivert-2.2.2-A.zip' -OutFile $archive
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expectedArchive) { throw 'The WinDivert archive failed SHA-256 verification.' }
$extract = Join-Path $repo '.artifacts\windivert'
Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force
foreach ($name in $hashes.Keys) {
    $source = Join-Path $extract "WinDivert-2.2.2-A\x64\$name"
    if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $hashes[$name]) { throw "$name failed the integrity check." }
    if ($name -eq 'WinDivert64.sys' -and (Get-AuthenticodeSignature -LiteralPath $source).Status -ne 'Valid') { throw 'Could not verify the Windows signature of the WinDivert driver.' }
    Copy-Item -LiteralPath $source -Destination (Join-Path $destination $name) -Force
}
foreach ($license in @('LICENSE', 'WINDIVERT-LICENSE')) {
    $source = Join-Path $extract "WinDivert-2.2.2-A\$license"
    if (Test-Path -LiteralPath $source) { Copy-Item -LiteralPath $source -Destination (Join-Path $destination $license) -Force }
}
Write-Host 'WinDivert 2.2.2-A x64 was downloaded and verified. The driver was not loaded.'
