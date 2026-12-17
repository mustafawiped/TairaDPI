# Third-party notices

TairaDPI's own source is MIT-licensed. GoodbyeDPI source was studied to understand reverse fragmentation and fake-packet strategies; its code and static packet templates are not incorporated into TairaDPI's implementation or release. The Rust implementation and synthetic ClientHello were written independently. Research copies under the ignored local `.artifacts/reference/` directory retain their upstream Apache-2.0 license and are not packaged. See `docs/GOODBYEDPI-RESEARCH.md` for pinned references and differences.

## WinDivert

WinDivert 2.2.2-A x64 by basil00 is a separate, dynamically loaded third-party dependency. It is distributed under its upstream license (LGPL version 3, with the alternatives/exceptions described by upstream). Preserve `vendor/windivert/LICENSE` when redistributing its binaries.

- Project: https://github.com/basil00/WinDivert
- Corresponding source: https://github.com/basil00/WinDivert/tree/v2.2.2
- Binary release: https://github.com/basil00/WinDivert/releases/tag/v2.2.2
- Documentation and license: https://reqrypt.org/windivert-doc.html

Archive SHA-256: `63cb41763bb4b20f600b6de04e991a9c2be73279e317d4d82f237b150c5f3f15`

WinDivert.dll SHA-256: `c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2`

WinDivert64.sys SHA-256: `8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2`

Hashes identify the upstream artifact retrieved over GitHub HTTPS; they are integrity pins, not an independent upstream authenticity attestation. The SYS Authenticode signature is checked during setup. The DLL is not Authenticode-signed. Updating these pins requires an intentional source change and rebuild; keep applicable library replacement/relinking and source-availability obligations in mind before public distribution.

## Other dependencies

The desktop interface embeds the unmodified Inter variable font by Rasmus Andersson / The Inter Project Authors under SIL Open Font License 1.1. It is loaded locally, with no font CDN requests. The upstream commit is recorded in `public/fonts/SOURCE.txt`; the complete license is in `public/fonts/Inter-LICENSE.txt` and `INTER-LICENSE.txt` in the desktop ZIP. Upstream: https://github.com/rsms/inter.

The exact JavaScript dependency tree is recorded in `package-lock.json`; Rust dependencies are recorded in `Cargo.lock`. Tauri, React, Vite, Tokio, windows-service, windows-sys, serde, libloading and other dependencies retain their own licenses. Produce a complete license inventory/SBOM before distributing a public installer. The current output is a local development alpha.

The DNS guard (`crates/dns`) links these Rust crates, each pinned in `Cargo.lock` and licensed as declared in its own `Cargo.toml`: h2 0.4.21 (MIT), ring 0.17.14 (Apache-2.0 AND ISC), rustls 0.23.48 (Apache-2.0 OR ISC OR MIT), rustls-pki-types 1.16.0 (MIT OR Apache-2.0), rustls-webpki 0.103.17 (ISC), subtle 2.6.1 (BSD-3-Clause), tokio-rustls 0.26.6 (MIT OR Apache-2.0), untrusted 0.9.0 (ISC) and webpki-roots 1.0.12 (CDLA-Permissive-2.0). rustls is built with the ring provider only; aws-lc-rs is not compiled.

## Linux build

The Linux build does not use WinDivert. It talks to the kernel's NFQUEUE and raw sockets directly and links the libc crate 0.2 (MIT OR Apache-2.0). At run time it calls the system's own `nft` or `iptables`/`ip6tables` tools as separate processes; they are not shipped. The desktop interface links the system's WebKitGTK, GTK and related libraries (LGPL and other licenses of the distribution) dynamically; they are not bundled in the Linux archive.

## Windows installer

`TairaDPI_<version>_x64-setup.exe` is built by the Tauri bundler with NSIS. The installer stub and its plug-ins are part of that file:

- NSIS (Nullsoft Scriptable Install System): Copyright (C) 1999-2025 Contributors. Licensed under the zlib/libpng license; the LZMA compression module is licensed under the Common Public License version 1.0. https://nsis.sourceforge.io
- nsis_tauri_utils plug-in: MIT or Apache-2.0. https://github.com/tauri-apps/nsis-tauri-utils
- Tauri NSIS installer template: MIT or Apache-2.0, as part of the Tauri bundler. https://github.com/tauri-apps/tauri
