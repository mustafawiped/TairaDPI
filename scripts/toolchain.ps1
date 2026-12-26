$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$portable = Join-Path (Split-Path -Parent $repo) '.tools'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $localCargo = Join-Path $portable 'cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $localCargo)) { throw 'The Rust MSVC toolchain was not found. Install it from https://rustup.rs.' }
    $env:CARGO_HOME = Join-Path $portable 'cargo'
    $env:RUSTUP_HOME = Join-Path $portable 'rustup'
    $env:PATH = "$(Join-Path $env:CARGO_HOME 'bin');$env:PATH"
}
