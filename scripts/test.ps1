. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try {
    & "$PSScriptRoot\test-service-update.ps1"
    cargo fmt --all -- --check
    if ($LASTEXITCODE) { throw 'Rust biçim kontrolü başarısız.' }
    cargo clippy --locked --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy kontrolü başarısız.' }
    cargo test --locked --workspace
    if ($LASTEXITCODE) { throw 'Rust testleri başarısız.' }
    & "$PSScriptRoot\fetch-driver.ps1"
    & "$PSScriptRoot\test-setup-service.ps1"
    powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\test-setup-service.ps1"
    if ($LASTEXITCODE) { throw 'Kurulum betiği testleri Windows PowerShell 5.1 altında başarısız.' }
    cargo test --locked -p taira-engine -p taira-dns -- --ignored
    if ($LASTEXITCODE) { throw 'WinDivert kullanıcı alanı testi başarısız.' }
    npm run test:frontend
    if ($LASTEXITCODE) { throw 'Arayüz testleri başarısız.' }
    npm run build
    if ($LASTEXITCODE) { throw 'Arayüz derlemesi başarısız.' }
} finally { Pop-Location }
