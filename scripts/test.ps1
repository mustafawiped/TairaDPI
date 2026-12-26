. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try {
    & "$PSScriptRoot\test-service-update.ps1"
    cargo fmt --all -- --check
    if ($LASTEXITCODE) { throw 'The Rust format check failed.' }
    cargo clippy --locked --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'The Clippy check failed.' }
    cargo test --locked --workspace
    if ($LASTEXITCODE) { throw 'The Rust tests failed.' }
    & "$PSScriptRoot\fetch-driver.ps1"
    & "$PSScriptRoot\test-setup-service.ps1"
    powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\test-setup-service.ps1"
    if ($LASTEXITCODE) { throw 'The setup script tests failed under Windows PowerShell 5.1.' }
    cargo test --locked -p taira-engine -p taira-dns -- --ignored
    if ($LASTEXITCODE) { throw 'The WinDivert user-mode test failed.' }
    npm run test:frontend
    if ($LASTEXITCODE) { throw 'The interface tests failed.' }
    npm run build
    if ($LASTEXITCODE) { throw 'The interface build failed.' }
} finally { Pop-Location }
