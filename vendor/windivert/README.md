# WinDivert 2.2.2-A / x64

`scripts/fetch-driver.ps1` downloads the official, version-pinned release and verifies the archive and individual binary SHA-256 values. The driver has an Authenticode signature; the upstream DLL is not signed and is verified by its pinned hash. Binaries are intentionally ignored by Git.

Source and corresponding source release: https://github.com/basil00/WinDivert/tree/v2.2.2

Runtime loading is dynamic. Keep LICENSE and WINDIVERT-LICENSE alongside redistributed binaries. Review the upstream LGPL-3.0 terms before distributing a release, including source availability and replacement/relinking requirements; a developer can rebuild TairaDPI with an updated pin for a modified compatible library. Do not represent these third-party binaries as original TairaDPI code.
