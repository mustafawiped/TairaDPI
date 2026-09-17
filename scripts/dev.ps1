. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try { npm run desktop; if ($LASTEXITCODE) { throw 'Tauri geliştirme oturumu sonlandı.' } }
finally { Pop-Location }
