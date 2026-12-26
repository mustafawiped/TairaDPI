param([switch]$SkipTests)
. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try {
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Building requires Windows x64.' }
    $toolchainInfo = rustc -vV
    if ($LASTEXITCODE -or $toolchainInfo -notcontains 'host: x86_64-pc-windows-msvc') { throw 'The x86_64-pc-windows-msvc Rust toolchain is required.' }
    if (-not (Test-Path -LiteralPath 'node_modules')) { npm ci; if ($LASTEXITCODE) { throw 'npm ci failed.' } }
    & "$PSScriptRoot\fetch-driver.ps1"
    if (-not $SkipTests) { & "$PSScriptRoot\test.ps1" }
    $version = (Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json).version
    cargo build --locked --release -p taira-service
    if ($LASTEXITCODE) { throw 'Could not build the Windows service.' }
    npm run desktop:installer
    if ($LASTEXITCODE) { throw 'Could not build the desktop app and the installer.' }
    $out = Join-Path $repo '.artifacts\release'
    if ((Test-Path -LiteralPath $out) -and ((Get-Item -LiteralPath $out).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The release folder is a link; packaging stopped.' }
    New-Item -ItemType Directory -Path $out -Force | Out-Null
    foreach ($name in @('taira-service.exe', 'tairadpi.exe')) { Copy-Item -LiteralPath (Join-Path $repo "target\release\$name") -Destination $out -Force }
    foreach ($name in @('WinDivert.dll', 'WinDivert64.sys', 'LICENSE')) { Copy-Item -LiteralPath (Join-Path $repo "vendor\windivert\$name") -Destination $out -Force }
    Copy-Item -LiteralPath 'README.md','README.tr.md','THIRD_PARTY_NOTICES.md' -Destination $out -Force
    Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $out 'TAIRADPI-LICENSE') -Force
    Copy-Item -LiteralPath "$PSScriptRoot\install-service.ps1","$PSScriptRoot\uninstall-service.ps1","$PSScriptRoot\update-service.ps1","$PSScriptRoot\service-update-files.ps1" -Destination $out -Force
    Copy-Item -LiteralPath 'public/fonts/Inter-LICENSE.txt' -Destination (Join-Path $out 'INTER-LICENSE.txt') -Force
    $docsOut = Join-Path $out 'docs'
    if ((Test-Path -LiteralPath $docsOut) -and ((Get-Item -LiteralPath $docsOut).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The release docs folder is a link; packaging stopped.' }
    New-Item -ItemType Directory -Path $docsOut -Force | Out-Null
    $docs = @('ARCHITECTURE.md','VALIDATION.md','ENGINE-PERFORMANCE.md','SERVICE-SECURITY.md','ADVANCED-ENGINE.md','LIVE-TEST-2026-09-17.md','GOODBYEDPI-RESEARCH.md','LIVE-TEST-0.3.md','LIVE-TEST-0.4.md','INTERFACE-DESIGN.md')
    foreach ($name in $docs) { Copy-Item -LiteralPath (Join-Path $repo "docs\$name") -Destination $docsOut -Force }
    $instructions = @"
TairaDPI $version - Windows 10/11 x64 desktop preview
Recommended setup: run TairaDPI_${version}_x64-setup.exe.
This folder is for manual setup.

1. Extract the package to a permanent folder. WebView2 Runtime is required.
2. Open an administrator PowerShell in this folder and run .\install-service.ps1.
   If you install from a different administrator account, pass the SID of your own
   normal user with -OwnerSid. To find the SID, run in a normal terminal: whoami /user
3. Open tairadpi.exe as a NORMAL user and press the power button. The first press
   measures the network and picks a method by itself (Automatic); this takes up to
   30 seconds. If it stops working on another network, "Reconfigure" in Settings
   repeats the measurement.
4. Optional: set start at sign-in and engine start separately in the interface.
5. TCP reassembly, fake packets and TTL are in the advanced settings and need the
   Manual method. They are off by default. Details: docs/ADVANCED-ENGINE.md

The interface is available in English and Turkish.

Updating from 0.2: exit the interface, run .\update-service.ps1 from an administrator
PowerShell and open the new interface. Settings are kept.

The 0.1 service does not work with the new interface. Stop the old engine,
exit the interface, remove the old service and install from the new package. A clean
install resets the settings.

Uninstall: turn off start at sign-in in the interface, exit the interface and run
.\uninstall-service.ps1 from an administrator PowerShell. Then you can delete this folder.

This package does not install anything by itself. The interface cannot connect until the
service is installed. The build script does not load the driver or the service and does
not change your network settings.
A running engine does not mean that DPI blocking is bypassed on every internet provider.
TairaDPI is not a VPN and does not make you anonymous; it does not hide your IP address.
DNS protection encrypts only outgoing UDP port 53 queries (DNS over HTTPS).
A performance advantage over GoodbyeDPI has not been measured or proven yet.

SHA256SUMS.txt contains the SHA-256 checksums of the files in this package.
The list does not replace a publisher identity or a code signature.
"@
    Set-Content -LiteralPath (Join-Path $out 'GETTING-STARTED.txt') -Value $instructions -Encoding utf8
    $files = @('taira-service.exe','tairadpi.exe','WinDivert.dll','WinDivert64.sys','LICENSE','TAIRADPI-LICENSE','INTER-LICENSE.txt','README.md','README.tr.md','THIRD_PARTY_NOTICES.md','install-service.ps1','uninstall-service.ps1','update-service.ps1','service-update-files.ps1','GETTING-STARTED.txt')
    $hashedFiles = $files + @($docs | ForEach-Object { "docs/$_" })
    $checksums = foreach ($name in $hashedFiles) { '{0}  {1}' -f (Get-FileHash -LiteralPath (Join-Path $out $name) -Algorithm SHA256).Hash.ToLowerInvariant(), $name }
    Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Value $checksums -Encoding ascii
    $archive = Join-Path $repo ".artifacts\TairaDPI-$version-windows-x64.zip"
    $archiveFiles = @($files | ForEach-Object { Join-Path $out $_ }) + (Join-Path $out 'SHA256SUMS.txt') + $docsOut
    Compress-Archive -LiteralPath $archiveFiles -DestinationPath $archive -Force
    $setupName = "TairaDPI_${version}_x64-setup.exe"
    $setup = Join-Path $repo ".artifacts\$setupName"
    Copy-Item -LiteralPath (Join-Path $repo "target\release\bundle\nsis\$setupName") -Destination $setup -Force
    $releaseSums = foreach ($path in @($setup, $archive)) { '{0}  {1}' -f (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant(), (Split-Path -Leaf $path) }
    $releaseSumsPath = Join-Path $repo '.artifacts\SHA256SUMS.txt'
    # LF line ends: sha256sum -c (Linux, Git Bash) reads a CR as part of the file name.
    [IO.File]::WriteAllText($releaseSumsPath, (($releaseSums -join "`n") + "`n"), [Text.Encoding]::ASCII)
    Write-Host "Installer: $setup"
    Write-Host "Release checksums: $releaseSumsPath"
    Write-Host "Build ready: $out"
    Write-Host "Manual setup package: $archive"
    Write-Host 'Service setup: run from an administrator PowerShell: .artifacts\release\install-service.ps1'
    Write-Host 'Interface: .artifacts\release\tairadpi.exe (run as a normal user)'
} finally { Pop-Location }
