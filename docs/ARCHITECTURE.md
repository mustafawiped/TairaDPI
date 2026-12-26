# TairaDPI architecture

```mermaid
flowchart LR
    UI[React / standard user] -->|fixed Tauri commands| Desktop[Tauri Rust shell]
    Desktop -->|local named pipe / user DACL / SCM PID check| Service[Windows service / LocalSystem]
    Service --> Engine[Rust packet engine]
    Engine -->|SHA-256 verification / restricted DLL search| Driver[WinDivert 2.2.2]
    Driver -->|narrow filter or TCP 443 continuations| Stream[Bounded first-record reassembly]
    Stream --> Parser[Length-checked parsing]
    Parser -->|original segments or split segments| Driver
    Parser -->|optional fixed fake ClientHello| Driver
```

## Privilege boundary

The WebView refuses to open with elevated administrator rights. There are no shell, general file read/write or remote HTTP plugins. The renderer calls the status, start, stop, tune, typed settings, interface autostart and interface language commands. Nine custom commands are defined in the Tauri permission list; the window name and the exact local origin are checked on every call. The Tauri production CSP blocks remote script/font/iframe sources. Navigation is limited to the local entry page; new windows and downloads are refused. A temporary WebView profile is used.

Packet capture is in a separate service, which needs administrator/SYSTEM rights because WinDivert requires them. The service's EXE/DLL/SYS files are installed under Program Files with an ACL that only Administrators and SYSTEM can write to. A standard user cannot write the registry settings directly. No path, DLL name, program argument, filter or shell command sent by the user is accepted.

The pipe `\\.\pipe\TairaDPI.v4` is open only to SYSTEM and the installation owner. Remote clients are rejected. The first open requires FIRST_PIPE_INSTANCE; after each operation the new instance is created before the old one is closed, so the name stays owned for the lifetime of the service. The client matches the PID of the other side with the PID of the TairaDPI service that SCM reports as Running. The client uses SECURITY_IDENTIFICATION, which gives a fake pipe server no right to impersonate the user. Instead of generic-write, the owner is given only read/write data, read attributes and synchronize rights.

Protocol: little-endian u32 length + at most 4096 bytes of JSON. Version field, closed command enum, rejection of unknown fields, a timeout of 3 seconds on the server/5 seconds on the client. After the response is received, a single ACK byte, then the old pipe handle is closed. Service, protocol and engine messages are written in English in the source, and the interface translates them to Turkish (`src/messages.ts`). If the same user is malicious, they can stop their own engine or keep IPC busy; that user already has control. No protection against a local administrator is claimed.

## Packet correctness

The pure Rust parser validates lengths and uses the SNI field only as a range. Splitting does not change payload bytes. The second TCP sequence number is advanced with wrapping arithmetic; FIN/PSH belong to the last segment, CWR to the first. The IPv4 ID and IP lengths are adjusted. IPv4 and TCP pseudo-header checksums are recalculated. IPv4 options, IP fragments, IPv6 extension headers and jumbograms, TCP MD5/AO options, packets with SYN/RST/URG flags and unrecognised starts are forwarded without being split or changed.

The Windows ABI code is confined to `windivert.rs`. In overlapped receive, the buffers and the OVERLAPPED structure live at a fixed address until the operation completes; on cancellation, completion is awaited after CancelIoEx. The Address structure is 80 bytes with 8-byte alignment. Shutdown and close are serialised with a mutex. The controller only performs the receive shutdown; the packet thread does the close. When a panic is caught, the handle is closed. Control commands are ordered through a single pipe operation.

## Tuning the Automatic method

The Automatic method measures the network on the first Start command or with the Tune command (`crates/service/src/tuner.rs`). The measurement runs on a separate thread; only the control thread manages the engine, and it reads the events every 100 ms. There is no such polling while idle.

1. The IPv4 addresses of six fixed sites are found with DoH. The system resolver is not used.
2. The sites are measured without SNI. If the control site (Cloudflare) does not respond, no conclusion is drawn; targets that do not respond are dropped.
3. The remaining targets are tried with SNI, without splitting. If there is no blocking, all targets go into step 4 and the method chosen in the previous measurement is tried first: some networks reset even unblocked sites at a particular split, so an untried method is not used.
4. Seven candidates are tried from lightest to heaviest. A candidate must open all blocked targets and the control site twice each with a single-segment and a two-segment ClientHello, with a verified certificate. The first candidate whose median exceeds the site's fastest response by at most 150 ms is chosen. If all are slower, the fastest is chosen.

Candidates are applied only to test connections: each test socket writes a rule for its local port before connecting (`crates/engine/src/probe.rs`), and the rule is deleted when the socket closes. Other connections continue with the active profile; the engine does not touch the DoH connections of the address lookup either. If the active profile uses reassembly, that feature is off for a few seconds while the first three candidates are tried; only new connections opened during that time are affected. Before the candidates that need reassembly, the engine restarts with the wide filter; if the previous method needed it and was eliminated, the engine returns to the narrow filter. The measurement is limited to 30 seconds. Stop or the Manual method cancels the measurement. A failed measurement does not change the previous profile.

## Privacy boundary

TairaDPI does not carry traffic to a remote server, does not terminate TLS and does not add a CA certificate. SNI and packet bytes are held temporarily in processing buffers. They are not written to a disk log; process memory/the pagefile/crash dumps are not protected against an administrator. The log list consists only of fixed status messages and numbers; the interface keeps the last 50 events in memory only. The persistent engine settings (`Settings`) and the profile chosen by the measurement (`Tuning`) are in the protected HKLM service key; no network name or address is stored. The interface language is one word (`en` or `tr`) in the file `%APPDATA%\app.tairadpi.desktop\language`; it is written only when the user picks a language.

## Why are these not in the first version?

Developing a custom kernel driver requires the WDK, driver signing, kernel fuzzing and broad Windows version testing. At this stage the narrow and documented WinDivert boundary was preferred. QUIC is out of scope. 0.2 added bounded first-record TCP reassembly and optional fake packets/TTL; [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md) describes the supported subset and the resource budgets. The next stage is measurement and compatibility on a real network.
