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
    cargo test --locked -p taira-engine -p taira-dns -- --ignored
    if ($LASTEXITCODE) { throw 'WinDivert kullanıcı alanı testi başarısız.' }
    npm run test:frontend
    if ($LASTEXITCODE) { throw 'Arayüz durum/hareket testleri başarısız.' }
    npm run build
    if ($LASTEXITCODE) { throw 'Arayüz derlemesi başarısız.' }
} finally { Pop-Location }
