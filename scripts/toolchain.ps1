$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$portable = Join-Path (Split-Path -Parent $repo) '.tools'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $localCargo = Join-Path $portable 'cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $localCargo)) { throw 'Rust MSVC toolchain bulunamadı. https://rustup.rs üzerinden kurun.' }
    $env:CARGO_HOME = Join-Path $portable 'cargo'
    $env:RUSTUP_HOME = Join-Path $portable 'rustup'
    $env:PATH = "$(Join-Path $env:CARGO_HOME 'bin');$env:PATH"
}
