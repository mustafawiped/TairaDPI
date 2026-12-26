# Validation and next stage

## Repeatable checks

In a normal user PowerShell, at the project root:

```powershell
. .\scripts\toolchain.ps1
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
pwsh -File .\scripts\fetch-driver.ps1
cargo test --locked -p taira-engine -- --ignored
npm run test:frontend
npm run build
```

Local validation of 17 September 2026: 48 default Rust tests, plus 2 official DLL tests and 16 interface tests passed. Rustfmt, workspace Clippy (`-D warnings`) and the TypeScript/Vite production build passed. `npm audit --omit=dev` reported no known vulnerabilities for the production JavaScript dependencies; this result is not a Rust/driver audit or an independent security review.

Packet tests: IPv4/IPv6 reassembly, TCP sequence wraparound, FIN/PSH/CWR, IP/TCP checksum, all truncation points, IP fragments and unsuitable TCP flags, random byte strings, malformed ClientHello lengths, repeated SNI and zero heap allocation. IPC tests: oversized/truncated frames, unknown commands/fields. Service tests: rejection of SID/SDDL injection, minimum pipe rights, 32 consecutive real local clients, timeout while the engine is blocked, a bounded queue and shutdown priority. Official DLL tests: filter compilation, independent checksum comparison and the file replacement lock; they do not capture packets.

Interface tests: old status responses being unable to change a new Start/Stop result, disconnection, retry after a failed command, stopping queries when the window is hidden, preventing overlapping queries, state mapping, notice order, page focus and Escape, locks, double-click and key repeat. The Tauri tests verify that navigation is allowed only for the exact local origin/start path.

The interface renewed on 26 December 2026 was checked with a simulated service, and the production build was also checked with the application's CSP header; details are in [INTERFACE-DESIGN.md](INTERFACE-DESIGN.md). It has not been tried in a native WebView2 window yet.

Previous look: on 5 December 2026 the interface was inspected visually in a Chromium browser pane against the Vite development server, at 360 × 600 and 288 × 480 (the equivalent of 125% text size in Windows). At 360 × 600 every main screen state fitted without scrolling and without horizontal overflow; at 288 × 480 no horizontal overflow was seen on the main screen or in Settings with two sections open, and vertical scrolling reached the notice. Settings, Setup opening on top of Settings and the return of focus with Escape were checked. No errors or warnings were seen in the console. This check does not replace native WebView2 pixel validation or a measurement of all operating system network behaviour.

CPU micro-benchmark and its limits: [ENGINE-PERFORMANCE.md](ENGINE-PERFORMANCE.md). It does not replace a live acceptance test of the driver/service.

The release EXE was opened as a normal user. In the Windows accessibility tree, the InPrivate WebView, "Service not connected", disabled engine start and an available interface startup preference were verified. This shows that the Tauri local resources and the command bridge work inside the package. The native screen capture tool gave a `SetIsBorderRequired / E_NOINTERFACE` error on this Windows version; native pixel/interaction automation was therefore not completed. Visual and 3D interaction checks were done in the local development view of the same interface.

Additional 0.2 tests: all TCP segment boundaries, out-of-order and overlapping segments, reaching the real 2 MiB total buffer limit, flow/packet limits, 120 ms expiry without new traffic, retransmits that do not extend the time, draining on a send error, independent fake TLS content, TTL/sequence number, repeat suppression, the send budget and migration of the old settings JSON. In the interface, the locking of the advanced controls, their preserving other preferences and the 1–32 TTL range are verified. The official DLL also verifies the two filters and the fake packet checksums. Details and the current CPU micro-benchmark: [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md).

The previous native EXE check belongs to version 0.1. The 0.2 advanced settings screen was checked in the local browser preview; this is not live validation of the new driver I/O path.

## Automatic tuning

Tests with a simulated network: candidate order, choosing the first one that works, two ClientHello sizes, the control site not being broken, elimination of a method that breaks sites on a network without blocking too, dropping an unreachable target, the latency limit and the 30-second limit. Tests with a simulated engine: first start, cancellation, a save error, an engine error and the previous profile being kept after a failed measurement. The engine tests verify that a rule is applied only to its own port.

The test that tries the fixed sites on the real network is run separately; it does not use the service or the driver:

```powershell
cargo test --locked -p taira-service -- --ignored --nocapture live_sites
```

On 26 December 2026 all six sites responded to both ClientHello sizes with a verified certificate. The installed 0.4.0 service was running on this computer at the time; the result does not show that there is no blocking on this network.

On the same day the new service was installed and made its first live measurement with the driver. The result was "no blocking seen", and the engine continued with the default method (TLS header · 2 bytes). That method caused the connection to be reset on all eight sites tried on that network. On manually split connections that the engine did not capture (Cloudflare and Discord), splitting at byte 2 was reset and splitting at byte 1 opened; on port 8443, which the engine does not watch, all of them opened. The reason: on a network without blocking, the method was chosen without being tried. It is now tried there too. The fixed service measured the same network again, eliminated candidate 1 and chose the TLS header · 1 byte method. After that, all 60 HTTPS requests on ten sites and all 40 single-segment and two-segment handshakes on four sites completed; the engine counted no errors.

Not tried yet: on a network with blocking, the first start, the chosen method, reconfiguring and connections that are open during the measurement.

## Installer (0.4.0)

`scripts/test-setup-service.ps1` is part of the `scripts/test.ps1` gate and runs under both Windows PowerShell 5.1 and PowerShell 7. It runs as a normal user and without a network; it does not touch the service, HKLM or the Program Files folder. Under HKCU it uses only a temporary key that it creates and deletes itself. Checks:

- The SID rule (the same examples as the `crates/service` tests) and the exact form of the service command line. An extra argument, another folder, an unquoted path and a system account SID are rejected.
- The fixed installation folder. Upper-case spelling and a trailing `\` are accepted; another folder, a subfolder, a similar name, x86 Program Files and an empty value are rejected.
- In-memory folder and registry ACLs: protected, owned by Administrators, only the expected rules.
- The driver digests and the default settings JSON are the same as in `install-service.ps1`. Fake driver files are rejected, real files are accepted.
- Starting from a PowerShell 7 window (only in the PowerShell 7 pass): Windows PowerShell opened through `cmd.exe` runs the driver verification and the service query even though it inherits the PowerShell 7 module path.
- A path containing a junction is rejected. The owner of `explorer.exe` in the session is found as the current user.
- A driver file in use: a copy mapped as an image with `LoadLibraryEx` cannot be deleted; the step moves it aside as `WinDivert64.sys.1.old`, and the second time as `WinDivert64.sys.2.old`. A file not in use is deleted directly.
- The settings key: in a temporary HKCU key, a missing `Settings` is written with the default, an existing value does not change, the ACL is protected. The 5.1 pass runs the Windows PowerShell branch.
- The order for the authorised user: marker, session owner, current account. An invalid marker is rejected.
- The installation, rollback, uninstall and stop logic with fake service operations. Only a service created in this run is deleted again; a service in another folder or under another account is not touched. Stopping and uninstalling move the driver file aside after the service; when uninstalling, an error in this step does not stop the uninstall.
- Entry point: an unknown action, a non-administrator user, another folder and a failed action return exactly 1. A successful Stop, Install and Uninstall return exactly 0 and run once with the fixed folder.
- Packaging: the version is 0.5.0 everywhere; no resources in the main Tauri configuration; seven resources, English and Turkish, and a per-machine installation in the additional configuration; a BOM and four hooks in the hook file. At restart only the `WinDivert64.sys.*.old` copies that were moved aside are deleted; the real driver path is never marked.

### Live trial

Done on 6 December 2026, with the user's approval, on a Windows 11 Pro x64 (10.0.26300) computer with the installer from the release (SHA-256 `5f83e6c3…`); all five steps went as expected. The user gave the UAC approvals; the checks were done with read commands that do not need administrator rights. Steps:

1. The installation folder is changed: the installation stops with a warning, the folder is not created, the running service is not affected.
2. Over a service installed with the script, while the interface, the engine and Discord are open, an installation started from File Explorer: the interface is closed, no `WinDivert64.sys` write error appears, the details list is readable, no restart is asked for at the end and the application opens. The Start menu shortcut, the service connection, Discord, the DNS provider choice, the owner marker and the main EXE permissions are checked.
3. Uninstalling from Settings > Apps while the interface and the engine are open: the service, the shortcut and the interface startup value go away; the internet works normally. Because the driver is in use, only `WinDivert64.sys.N.old` copies remain in the folder; these and the folder are deleted at restart.
4. A clean installation started from a PowerShell 7 window (without restarting): the application opens, the engine and Discord work; the DNS provider is the default, the owner marker is the user's SID.
5. Restart: the `.old` copies are deleted; the folder and the installation from step 4 stay in place, the service runs, the engine starts.

Results:

1. The warning appeared and the installation stopped; `C:\TairaDPI-deneme` was not created. The service's process ID, the interface and the installed files did not change; the setup script never ran.
2. The setup script finished the `Stop` and `Install` actions in 2 seconds. The driver loaded by the engine was moved aside as `WinDivert64.sys.1.old`. Only this copy was written to the list of files to delete at restart; the real driver path was not. No error window or restart question appeared. The Quad9 choice, the owner marker and Discord were preserved. The main EXE has only inherited `SYSTEM` and `Administrators` (F) and `Users` (RX) rules. The readability of the details list was not separately noted in this trial.
3. The service, the service key, the uninstall record and the Start shortcut were deleted. Only `WinDivert64.sys.1.old` remained in the folder; this copy and the folder were written to the deletion list. The interface startup value did not exist before the trial either. No error window or restart question appeared, and the internet worked normally.
4. The installation was started from a PowerShell 7 environment with `pwsh -NoProfile -Command`; the script finished both actions without errors. The application opened, the engine and Discord worked, and the DNS provider returned to Cloudflare. The owner marker was the user's SID.
5. `.1.old` was deleted and the deletion list became empty. The folder stayed in place because it was not empty. The service ran; the engine loaded the driver from the path `C:\Program Files\TairaDPI\WinDivert64.sys`.

In addition, after the restart the same version was installed again with the "Add/Reinstall components" option. This time the driver was using the `WinDivert64.sys` file directly. The installer moved it aside as `.1.old`, wrote the new one and restarted the service; no error appeared.

### Accepted limits

- If "Uninstall first" is chosen when updating, the old uninstaller deletes the service and the settings; the new version is installed with default settings. Since 0.5.0 the installer selects and recommends "Install over it and keep the settings" instead.
- Microsoft Entra ID (work/school) sessions are not supported; the service accepts only SIDs of the form `S-1-5-21-…`.
- Lines in the installation details list are passed through the system's OEM code page; letters that page lacks may appear as `?`. Error windows are not affected.
- Because the installer contains the WinDivert driver, Defender may warn. Defender settings are not touched.
- If the engine has run since the last boot, the `WinDivert64.sys.N.old` copy that was moved aside, and when uninstalling also the folder, remains until a restart.

## Real Windows acceptance test — partly done

On 17 September 2026, service installation, driver start, five profiles and off/on HTTPS checks were done on this computer. The 0.2 engine ran, but Discord/Roblox access was not achieved. In version 0.3, both sites and two API targets opened with reverse order and a wrong checksum; the off/on GET experiment was verified in two rounds. [0.3 result](LIVE-TEST-0.3.md). The registry ACL path error in the installation was fixed and verified with a real installation. Details and scope limits: [live test report](LIVE-TEST-2026-09-17.md). The broad acceptance plan below has not been completed in full.

On isolated Windows 10 and Windows 11 x64 machines:

1. After installation, check the Program Files and HKLM ACLs. A standard user must not be able to change the files/settings directly; only typed IPC commands must work.
2. Open the interface with the installation owner account. The engine must appear off. Opening the same pipe from a different standard user must be denied.
3. Create a test server that uses the same pipe name while the service is not running. The interface must reject this server at SCM PID matching; the user token must not be usable for impersonation.
4. Compare the TLS connection with the engine off/on. IPv4 and IPv6 HTTPS streams must deliver the same application data to the server. Packet recording must be used only with synthetic traffic and explicitly permitted targets; real browsing content must not be included in the test report.
5. Synthetic TLS starts in two segments and reordered; idle timeout, SYN/RST/FIN, the 64-flow/2 MiB limit and real stream equality at the server. With TTL 1 and high values, preservation of the real TTL, the fake data not being accepted into the TCP stream, and connection compatibility. Checks for hangs/handle growth during repeated start/stop, heavy connection opening, sleep/wake and network adapter changes.
6. Correct error display and engine shutdown with a wrong DLL/SYS, a blocked driver, a send/recv error, malformed IPC and a client that stops halfway.
7. Turn on automatic engine start, restart Windows, verify the service state before anyone signs in. Turn the preference off and verify again.
8. Verify the interface's autostart/tray/single-instance behaviour and normal user rights. Verify the OwnerSid target when installing with another administrator account.
9. After removal, check the TairaDPI SCM record, files and autostart preferences. Verify that it does not break another application that uses WinDivert.

## Performance comparison

There is no result against a reference application yet. With the same machine/network/workload, the engine off, TairaDPI and a reference application with a recorded version must be compared. The initial warm-up must be kept separate; at least 5 repetitions must be reported.

| Measurement | Value to report |
| --- | --- |
| Idle resources | CPU %, private bytes, working set, separately for the service and the interface |
| Connection setup | TLS p50/p95/p99, number of failed connections and retransmissions |
| Speed | HTTPS download/upload throughput, same target and content |
| Load | ClientHellos per second, queue drops, maximum memory |
| Life cycle | Engine start/stop time, handle/thread count after 100 cycles |
| Bypass | Success rate of access to permitted targets, by ISP and DPI method |

Before measuring, the statements "faster", "works on every ISP" or "zero slowdown" must not be used.

## Priority follow-up work

1. Windows service and real network acceptance tests; improving the profiles according to the errors.
2. Packet loss, compatibility and latency tests on an isolated network for the added first-record reassembly and fake packet/TTL modes.
3. Designing DNS resolution around the user's choice; defining provider privacy and bootstrap limits.
4. A separate approach for QUIC/HTTP3; silently blocking UDP must not be the default.
5. A signed installation package, signed version updates, an SBOM and an independent security assessment.


0.3 update robustness and acceptance tests of malformed requests on the real IPC: [current security results](SERVICE-SECURITY.md). These checks do not replace an independent security audit.
