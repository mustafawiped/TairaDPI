. "$PSScriptRoot\toolchain.ps1"
Push-Location $repo
try { npm run desktop; if ($LASTEXITCODE) { throw 'The Tauri development session ended.' } }
finally { Pop-Location }
