#!/usr/bin/env bash
# Linux checks: formatting, lints, Rust and interface tests, the interface build.
# As root it also runs the end-to-end test in private network namespaces.
set -euo pipefail
cd "$(dirname "$0")/../.."

[[ -d node_modules ]] || npm ci
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
npm run test:frontend
TAURI_ENV_PLATFORM=linux npm run build
if command -v shellcheck >/dev/null; then
    shellcheck scripts/linux/*.sh
fi
if [[ $EUID -eq 0 ]]; then
    scripts/linux/netns-test.sh
else
    echo "Uçtan uca ağ testi atlandı (root gerekir): sudo scripts/linux/netns-test.sh"
fi
