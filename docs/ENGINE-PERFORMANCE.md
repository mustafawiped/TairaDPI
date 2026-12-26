# TairaDPI engine measurement and its limits

This document describes the repeatable micro-benchmark of the packet parsing and splitting engine. The results **are not internet speed, real WinDivert capacity, a DPI bypass success rate or a GoodbyeDPI comparison**. No test comparing the two products on the same network has been done yet.

The 0.2 stream processor and its new micro-benchmark: [ADVANCED-ENGINE.md](ADVANCED-ENGINE.md). The table below is the historical measurement of the 0.1 packet splitting routine; it must not be used as the performance of the current full processor.

## Design

- The default WinDivert filter brings to user space only outgoing TCP/443 packets that look like the start of a TLS ClientHello. Normal TLS application data stays outside the filter; unrelated data that carries the same byte pattern may be captured as a candidate.
- One receive buffer and two output buffers are allocated up front: at most 65,575 bytes each, about 192 KiB of packet storage in total. 0.2 also uses a reassembly workspace of about 16 KiB, a fake packet buffer, metadata and, while the mode is on, at most 2 MiB of stored packet bytes. The worker uses a single thread. These values do not cover the memory of the whole process.
- The SNI is not converted to text; the parser only produces a split offset. Domain names, IP addresses and packet content are not kept as a log or history. Raw packet bytes are held temporarily in reused buffers.
- When output capacities are allocated in advance, the split path has no additional heap allocation. When the worker ends, `zeroize` clears the full capacity of the buffers. No complete memory privacy guarantee is given for operating system paging, forced process termination or a system crash.
- The TCP sequence number, FIN/PSH/CWR flags, IPv4 length/identification and IPv4/TCP checksums are recalculated. The checksum loop works on full 16-bit pairs; a single remaining byte is handled separately. The same checksum is not calculated a second time in the WinDivert send.
- The kernel queue is limited to 2,048 packets, 4 MiB and 512 ms. On stop, new capture is closed and pending packets are returned unchanged. On a processing error, capture is closed; there is no guarantee that connections continue without errors. Failed driver I/O hanging at kernel level has not been tried in the field yet.
- While visible, the interface asks for the status every 2.5 seconds. Queries do not overlap; no queries are made while the window is hidden.
- The SHA-256 values of the DLL and the driver are verified. The verified files are kept open for the lifetime of the DLL in a sharing mode that denies writing/deleting/renaming; a reparse point in the last file component is rejected. The security of the parent directory relies on the Windows ACL protection of the installation.

The TLS upper limit and ClientHello structure were checked against [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446.html#section-5.1), and the receive/send and queue behaviour against the [WinDivert 2.2 documentation](https://reqrypt.org/windivert-doc.html).

## Repeating it

In PowerShell at the repository root:

```powershell
. ./scripts/toolchain.ps1
cargo test -p taira-engine
cargo test -p taira-engine -- --ignored
cargo bench -p taira-engine --bench packet
```

The second group of commands requires the verified `vendor/windivert` files. It calls the DLL's filter compilation and checksum helpers and tests the file locks; **it does not call `WinDivertOpen`, install the driver or capture live packets**. The micro-benchmark does not load the driver either.

`tests/support/mod.rs` creates a synthetic ClientHello: it has GREASE, SNI, supported groups, signature algorithms, ALPN, supported versions, X25519 key share and padding extensions. `benchmark.example.org` and IP addresses reserved for documentation are used. It contains no real traffic recording. The checksums of the source packet are deliberately left empty; this measurement includes calculating the output checksum, not validating the input.

Each case runs a 100 ms warm-up, then 31 timed batches. The batch size is determined during warm-up; `black_box` prevents inputs and outputs from being discarded. P50/P95 are percentiles of **batch averages**; they are not percentiles of single-packet latency. The two output copies, parsing and checksum calculations are included in the measurement. Counters, the driver, system calls, the network card and the desktop interface are not included.

## Local result — 17 September 2026

AMD Ryzen 5 7500F, Windows 10 build 19045, Rust 1.98.1, x86_64 MSVC, Cargo bench optimised build, thin LTO and a single codegen unit. CPU affinity and power mode were not pinned; single run on a shared development machine. There is no confidence interval and no generalisation to other hardware.

| Packet | TLS payload | Strategy | Input bytes | P50 ns/packet | P95 ns/packet | Million packets/s in CPU |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| IPv4 | 512 | SNI | 552 | 89.7 | 100.7 | 11.15 |
| IPv4 | 512 | Record start | 552 | 87.3 | 100.6 | 11.45 |
| IPv4 | 1,400 | SNI | 1,440 | 150.6 | 176.4 | 6.64 |
| IPv4 | 1,400 | Record start | 1,440 | 164.3 | 259.1 | 6.08 |
| IPv6 | 512 | SNI | 572 | 80.2 | 105.7 | 12.46 |
| IPv6 | 512 | Record start | 572 | 89.2 | 97.4 | 11.21 |
| IPv6 | 1,400 | SNI | 1,460 | 133.2 | 157.5 | 7.51 |
| IPv6 | 1,400 | Record start | 1,460 | 148.5 | 165.7 | 6.73 |

The rejected application data and incomplete IP packet cases gave P50 batch averages of 4.8 and 3.8 ns respectively; because these cases do not read all the bytes, no bandwidth conclusion can be drawn from them. `input_MiB_per_second` in the benchmark output is only the arithmetic ratio of the processed input length, not network bandwidth.

## Validation

- IPv4/IPv6, two strategies, equality of the reassembly with the original data, sequence number wraparound, TCP flags and checksums.
- All truncation points, malformed inner lengths, the 16 KiB TLS plaintext limit, empty/repeated SNI and unsupported TCP options.
- Property tests for no panics on random 0–70,000-byte inputs and for limits being preserved on modified ClientHello inputs.
- Agreement of the vectorisable checksum loop with an independent scalar sum at the maximum packet length and at odd/even tail lengths.
- A thread-local allocator counter covering 8,000 valid/invalid parse calls: **0 heap allocations**.
- The real, hash-pinned WinDivert DLL accepting the filter and agreeing with the generated IPv4/IPv6 checksums.
- Rejection of a modified DLL; the DLL/driver locks preventing writing and deletion while loaded, and being released after unload.

## Out of scope

0.2 performs optional bounded TCP reassembly for the first TLS record. A ClientHello that spans multiple TLS records/is very large, IPv4 options, IPv6 extensions and packets carrying TCP-AO/MD5 pass through unchanged. The new mode also captures TCP/443 data packets, which adds driver cost; the old CPU table here does not measure it. QUIC/UDP, DNS blocking, IP-based blocking and processing of the real domain name inside ECH are not supported. The name `TlsRecordSplit` refers to splitting into TCP segments from the start of the TLS record; TLS record bytes are not rewritten.

The next performance decision should be made with WinDivert receive/send latency, connection success rate, CPU/memory use, packet loss during stop and a GoodbyeDPI measurement under the same conditions, all on a controlled test network. Without this data, a claim of "many times faster" or "bypasses every block" would not be correct.
