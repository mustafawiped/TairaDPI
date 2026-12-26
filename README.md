# TairaDPI

**English** · [Türkçe](README.tr.md)

A local DPI bypass tool for Windows 10/11 x64. Some internet providers block sites with deep packet inspection (DPI). TairaDPI splits the first packet of a TLS connection so that such filters do not recognize it, and resolves DNS queries over encrypted DoH. Version: **0.5.0 alpha**.

<p align="center">
  <a href="docs/media/demo.mp4"><img src="docs/media/demo.webp" width="840" alt="A short demo of TairaDPI: one click, the network being measured, the bypass turned on, and the language switch"></a>
</p>
<p align="center"><sub>The real interface, recorded with a simulated service. <a href="docs/media/demo.mp4">Open as MP4</a>.</sub></p>

**This is not a VPN.** It does not hide your IP address or tunnel your traffic. The result depends on your internet provider and network path; no site is guaranteed to open.

Written from scratch with [GoodbyeDPI-Turkey](https://github.com/cagritaskn/GoodbyeDPI-Turkey) as a reference; none of its code or executables is used ([research note](docs/GOODBYEDPI-RESEARCH.md)). Packets are captured with the official [WinDivert 2.2.2](https://reqrypt.org/windivert-doc.html) driver.

## Install

1. Download `TairaDPI_0.5.0_x64-setup.exe` from [Releases](../../releases/latest).
2. The file is not code signed. If SmartScreen warns you, choose **More info**, then **Run anyway**.
3. Approve the administrator prompt. The folder is always `C:\Program Files\TairaDPI`.
4. TairaDPI opens when the installer finishes. Click the logo to turn it on.

Microsoft Defender may warn about the WinDivert driver; whether to allow it is your decision. Do not turn off antivirus or driver signature protection. If WebView2 Runtime is missing, the installer downloads it from Microsoft. You can install over an older version that was set up with the script; settings are kept. Windows sessions signed in with Microsoft Entra ID (work or school accounts) are not supported. You can compare your download with `SHA256SUMS.txt` on the release page.

## Features

- **Automatic method:** on the first click TairaDPI tunes itself to your computer and network. It tries seven methods from the lightest to the heaviest, saves the first one that works and uses it from then on. This takes 30 seconds at most. If the bypass stops working on another network, **Reconfigure** in Settings measures again. You can also choose **Manual** and set the split position (TLS header 1 byte, TLS header 2 bytes, SNI) and the order (normal, reverse). Advanced options (TCP reassembly, fake packets, TTL) are off by default.
- **DNS protection:** your system DNS setting does not change; outgoing UDP/53 queries are resolved over DoH. Cloudflare is the default, Quad9 and Google are available. Local names and VPN interfaces are left alone.
- **Simple interface:** a 360 × 600 window with one power button. A light prism shows the connection live; without a graphics card you get a plain logo. Closing the window sends it to the tray, and quitting from the tray does not stop the engine.
- **Two languages:** the interface opens in Turkish on a Turkish Windows and in English on any other; switch in Settings > **Language**.
- **Separate startup settings:** the engine can start with Windows, the interface at sign-in.
- **Privacy:** no traffic log, telemetry, account or ads. Packets are processed in memory only. Tuning opens short TLS connections only to fixed sites (`www.cloudflare.com`, `discord.com`, `gateway.discord.gg`, `updates.discord.com`, `cdn.discordapp.com`, `www.roblox.com`); their addresses are looked up over DoH, and no request or personal data is sent to them. The system's DNS, proxy, firewall and certificate settings are not touched.

## Known limits

- The automatic method measures with Discord and Roblox. Where other sites are blocked but these are not, it may find nothing to fix; try the **Manual** method there.
- QUIC/HTTP3 and plain HTTP/80 traffic is not processed.
- DNS protection does not cover TCP/53 queries. While it is on, filtering resolvers such as Pi-hole or NextDNS are bypassed; turn it off to use them.
- You cannot choose domains or apps; every eligible outgoing TCP/443 connection is processed.
- There is no code signature, SBOM or independent security review yet.
- "Running" describes only the engine; it does not confirm that a site opens.
- Tuning does not notice a network change by itself, and it measures TLS connections over IPv4 only. An engine that starts with Windows does not measure; if it has not been tuned yet, the main screen offers **Tune**.

## Uninstall

**Settings > Apps > Installed apps > TairaDPI > Uninstall**. The uninstaller removes the service, its settings and the application files. It leaves the WinDivert driver service, which other applications may use. If the engine ran since the last restart, the set-aside copy of the driver file and the folder are deleted at the next restart.

## Build from source

You need Windows 10/11 x64, WebView2 Runtime, Node.js 22.12+, Rust MSVC stable, Visual Studio C++ Build Tools with the Windows SDK, and PowerShell 7.2+. In the project folder, in a standard user's PowerShell:

```powershell
npm ci
pwsh -File .\scripts\build.ps1
```

The output goes to `.artifacts/`: the installer, a ZIP for manual installation and `SHA256SUMS.txt`. `GETTING-STARTED.txt` in the ZIP explains installing with the script (`scripts/install-service.ps1`), updating an older version and uninstalling. For development, `npm run dev` opens only a browser preview; `pwsh -File .\scripts\dev.ps1` opens the Tauri interface and needs an installed service. `npm run build` and then `node scripts/record-demo.mjs` records the demo above again. Test commands: [docs/VALIDATION.md](docs/VALIDATION.md).

## Documentation

- [Architecture](docs/ARCHITECTURE.md) and [service security](docs/SERVICE-SECURITY.md)
- [Advanced engine](docs/ADVANCED-ENGINE.md) and [engine measurements](docs/ENGINE-PERFORMANCE.md)
- [Validation](docs/VALIDATION.md) and the [0.4 live test report](docs/LIVE-TEST-0.4.md)
- [Interface design](docs/INTERFACE-DESIGN.md)

## License

TairaDPI is MIT licensed. WinDivert and the other dependencies have their own licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
