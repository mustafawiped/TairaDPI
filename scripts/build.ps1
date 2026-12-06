param([switch]$SkipTests)
. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try {
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Derleme için Windows x64 ortamı gerekir.' }
    $toolchainInfo = rustc -vV
    if ($LASTEXITCODE -or $toolchainInfo -notcontains 'host: x86_64-pc-windows-msvc') { throw 'x86_64-pc-windows-msvc Rust araç zinciri gerekir.' }
    if (-not (Test-Path -LiteralPath 'node_modules')) { npm ci; if ($LASTEXITCODE) { throw 'npm ci başarısız.' } }
    & "$PSScriptRoot\fetch-driver.ps1"
    if (-not $SkipTests) { & "$PSScriptRoot\test.ps1" }
    $version = (Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json).version
    cargo build --locked --release -p taira-service
    if ($LASTEXITCODE) { throw 'Windows hizmeti derlenemedi.' }
    npm run desktop:installer
    if ($LASTEXITCODE) { throw 'Masaüstü uygulaması ve kurulum dosyası derlenemedi.' }
    $out = Join-Path $repo '.artifacts\release'
    if ((Test-Path -LiteralPath $out) -and ((Get-Item -LiteralPath $out).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Release klasörü bir bağlantı; paketleme durduruldu.' }
    New-Item -ItemType Directory -Path $out -Force | Out-Null
    foreach ($name in @('taira-service.exe', 'tairadpi.exe')) { Copy-Item -LiteralPath (Join-Path $repo "target\release\$name") -Destination $out -Force }
    foreach ($name in @('WinDivert.dll', 'WinDivert64.sys', 'LICENSE')) { Copy-Item -LiteralPath (Join-Path $repo "vendor\windivert\$name") -Destination $out -Force }
    Copy-Item -LiteralPath 'README.md','THIRD_PARTY_NOTICES.md' -Destination $out -Force
    Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $out 'TAIRADPI-LICENSE') -Force
    Copy-Item -LiteralPath "$PSScriptRoot\install-service.ps1","$PSScriptRoot\uninstall-service.ps1","$PSScriptRoot\update-service.ps1","$PSScriptRoot\service-update-files.ps1" -Destination $out -Force
    Copy-Item -LiteralPath 'public/fonts/Inter-LICENSE.txt' -Destination (Join-Path $out 'INTER-LICENSE.txt') -Force
    $docsOut = Join-Path $out 'docs'
    if ((Test-Path -LiteralPath $docsOut) -and ((Get-Item -LiteralPath $docsOut).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Release docs klasörü bir bağlantı; paketleme durduruldu.' }
    New-Item -ItemType Directory -Path $docsOut -Force | Out-Null
    $docs = @('ARCHITECTURE.md','VALIDATION.md','ENGINE-PERFORMANCE.md','SERVICE-SECURITY.md','ADVANCED-ENGINE.md','LIVE-TEST-2026-09-17.md','GOODBYEDPI-RESEARCH.md','LIVE-TEST-0.3.md','LIVE-TEST-0.4.md','INTERFACE-DESIGN.md')
    foreach ($name in $docs) { Copy-Item -LiteralPath (Join-Path $repo "docs\$name") -Destination $docsOut -Force }
    $instructions = @"
TairaDPI $version — Windows 10/11 x64 masaüstü önizlemesi
Önerilen kurulum: TairaDPI_${version}_x64-setup.exe dosyasını çalıştırın.
Bu klasör elle kurulum içindir.

1. Paketi kalıcı bir klasöre çıkartın. WebView2 Runtime gereklidir.
2. Bu klasörde yönetici PowerShell açıp .\install-service.ps1 çalıştırın.
   Farklı bir yönetici hesabıyla kuruyorsanız, kendi normal kullanıcı SID'nizi
   -OwnerSid parametresiyle belirtin. SID için normal terminalde: whoami /user
3. tairadpi.exe dosyasını NORMAL kullanıcı olarak açın ve motoru başlatın.
4. İsteğe bağlı: arayüzden oturum başlangıcını ve motor başlangıcını ayrı ayarlayın.
5. Motor dururken Gelişmiş motor bölümünden TCP yeniden birleştirme, sahte paket
   ve TTL seçilebilir. Varsayılan kapalıdır. Ayrıntı: docs/ADVANCED-ENGINE.md

0.2 kurulumundan güncelleme: arayüzden çıkın, yönetici PowerShell ile
.\update-service.ps1 çalıştırın ve yeni arayüzü açın. Ayarlar korunur.

0.1 hizmeti yeni arayüzle çalışmaz (IPC v2). Eski motoru durdurun, arayüzden
çıkın, eski hizmeti kaldırıp yeni paketten kurun. Temiz kurulum ayarları sıfırlar.

Kaldırma: arayüzde oturum başlangıcını kapatın, arayüzden çıkın ve yönetici
PowerShell ile .\uninstall-service.ps1 çalıştırın. Sonra bu klasörü silebilirsiniz.

Bu paket otomatik kurulum yapmaz. Hizmet kurulmadan arayüz bağlantı kuramaz.
Derleme betiği sürücüyü/hizmeti yüklemez ve ağ ayarlarınızı değiştirmez.
Motorun çalışması, her internet sağlayıcısında DPI engelinin aşıldığı anlamına gelmez.
DPI aşma, VPN veya anonimlik sağlamaz; IP adresinizi gizlemez ve DNS'i şifrelemez.
GoodbyeDPI'ye karşı performans üstünlüğü henüz ölçülüp kanıtlanmadı.

SHA256SUMS.txt, bu paketin dosyalarının SHA-256 özetlerini içerir.
Bu liste yayıncı kimliği veya kod imzası yerine geçmez.
"@
    Set-Content -LiteralPath (Join-Path $out 'BASLANGIC.txt') -Value $instructions -Encoding utf8
    $files = @('taira-service.exe','tairadpi.exe','WinDivert.dll','WinDivert64.sys','LICENSE','TAIRADPI-LICENSE','INTER-LICENSE.txt','README.md','THIRD_PARTY_NOTICES.md','install-service.ps1','uninstall-service.ps1','update-service.ps1','service-update-files.ps1','BASLANGIC.txt')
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
    Write-Host "Kurulum dosyası: $setup"
    Write-Host "Yayın özetleri: $releaseSumsPath"
    Write-Host "Derleme hazır: $out"
    Write-Host "Taşınabilir paket: $archive"
    Write-Host 'Hizmet kurulumu: yönetici PowerShell ile .artifacts\release\install-service.ps1'
    Write-Host 'Arayüz: .artifacts\release\tairadpi.exe (normal kullanıcı olarak)'
} finally { Pop-Location }
