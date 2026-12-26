# TairaDPI 0.3 — reverse order, TCP reassembly and fake packets

> Written for 0.3. Since 0.4 the default split is after byte 2 of the TLS header, settings apply while the engine runs, the fake packet budget is 1024 packets per second, and the pipe protocol is v4 ([architecture](ARCHITECTURE.md)). The numbers below are the 0.3 ones unless they say otherwise.

The engine offers options for TCP split order, reassembly and fake packets. The default profile is SNI splitting; reassembly and fake packets are **off**. Settings can only be changed while the engine is stopped. A running engine or rising counters are not evidence that DPI blocking has been bypassed.

## Scope of TCP reassembly

This is not a general-purpose TCP stack. On an outgoing TCP/443 connection, the **first TLS record** is reassembled from the recognised TLS start onwards. The first observed data must carry the start of a TLS record; segments that arrive before the start are not collected retroactively. The TLS header may be split down to a one-byte first segment. After the start, out-of-order segments, overlaps with identical content and 32-bit TCP sequence number wraparound are supported. For conflicting overlaps, the engine does not guess which byte the end system will choose; the original packets are forwarded.

| Resource | Limit |
| --- | ---: |
| Starts pending at the same time | 64 |
| Original packets per flow | 32 |
| Stored packet bytes per flow | 64 KiB |
| Total stored packet bytes | 2 MiB |
| Reassembled first TLS record | 16 KiB + 5-byte header |
| Target wait from the first segment | 120 ms |

120 ms is the packet worker's expiry target; because of the Windows timer and driver I/O latency it is not a hard upper bound on the actual delivery time. Retransmissions do not extend the time. Starts that are incomplete, over the limit, malformed or conflicting are forwarded with their original packets. On stop, pending flows are drained; even if a send fails, sending the remaining packets is still attempted and the error is reported. There is no guarantee against loss on operating system/driver errors.

The completed record is used only to find the split position. No large combined IP packet is produced: the headers, sequence numbers and interface information of the original segments are preserved; normal profiles use arrival order, reverse profiles use descending flow offset order; if the split point falls inside a segment, only that segment is split in two. TCP payload bytes do not change. The reassembly workspace is zeroed after every inspection; `zeroize` is applied when stored packets are released.

Because continuation packets carry no TLS marker, outgoing TCP/443 data packets and SYN/FIN/RST are also captured while this option is on. This adds user/kernel transition cost. When it is off, the narrow ClientHello candidate filter is used. The worker does no timed polling while there is no pending flow; it waits on the overlapped receive event. While there are flows, it waits until the nearest deadline. The buffer and event handle are not released until a cancelled I/O has completed. API contract: [WinDivert receive](https://reqrypt.org/windivert-doc.html#divert_recv_ex), [CancelIoEx](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex).

## Split profiles

The SNI and TLS record header profiles send the first part first. **Reverse order / 2 bytes** sends the first two TLS bytes second and the rest first. **Reverse order / SNI** applies the same ordering while splitting inside the SNI. TCP sequence numbers and the real application bytes are preserved. If a send partially fails, retransmission of the original packet is attempted. If reassembly is on, the original segments are also sent in reverse by offset.

## Fake packets and TTL

- **Off:** no extra packet is created.
- **Sequence number:** a fixed sample ClientHello is sent before the validated real ClientHello. Its sequence number is moved `2^30` back from the real start using wrapping arithmetic.
- **Wrong checksum:** an independent sample ClientHello is sent with the real SEQ/ACK; one bit of the correct TCP checksum value is changed. It relies on the end system rejecting it. If a middlebox corrects the checksum, the connection may break; it is optional.
- **Checksum + sequence:** sends the checksum-only and sequence number fake packets separately. It does not combine the two methods in one packet. Both count against the rate budget.
- **TTL fooling:** in addition to the same sequence number safeguard, only the fake packet's IPv4 TTL or IPv6 Hop Limit value is changed. The value is 1–32; the initial value is 3. There is no automatic hop estimation or scanning.

The fake TLS content is built independently: `www.example.com`, a fixed sample random, an empty session ID. The real SNI, TLS random, session ID and key share are not copied. The IP/TCP header carries the addresses, ports and supported TCP options of the real destination connection. The fake packet is therefore not anonymous. The TTL of real packets does not change. IP/TCP checksums are recalculated; the TCP checksum of the checksum-only fake packet is then deliberately corrupted, and the send path does not correct that value; SYN/FIN/RST/URG and ECN flags are not carried over to the fake packet.

The `2^30` shift is larger than the maximum scaled receive window of standard TCP; this choice is intended to keep a normal end system from adding the fake data to the real stream. Field testing is needed for end system and middlebox compatibility; this arithmetic does not guarantee how a DPI device will behave or that the connection will be unaffected. References: [TCP sequence space and acceptance rules, RFC 9293](https://www.rfc-editor.org/rfc/rfc9293.html), [window scaling, RFC 7323](https://www.rfc-editor.org/rfc/rfc7323.html).

Repeats are suppressed for 5 seconds for the same connection key + initial sequence number. The cache of at most 256 entries holds only address/port, interface, sequence number and deadline; it holds no packet content. Expired entries are removed at the next fake packet candidate; no claim is made that memory is erased while idle. At most 32 fake packets are sent in each 1-second counter window. Two groups may arrive close together for a short time at a window boundary. Buffers and flow keys are not written to disk/telemetry; there is no privacy guarantee against process dumps/the pagefile or a local administrator.

## Use and upgrading

Stop the engine. Turn on the options you need under **Settings → Advanced engine** and start it again. TTL depends on the network path; if the value is too low, the fake packet may not reach the DPI; if it is too high, it may reach the server. The additional sequence number safeguard is used only in the sequence and TTL fake packets. The checksum-only packet keeps the real SEQ/ACK values. If you have problems, turn the fake packet off and try the default profile.

The **Activity** screen shows the number of fake packets sent, starts reassembled, starts/candidates forwarded without reassembly, pending flows and buffered bytes. The counters contain no domain names or browsing history; separate atomic counters may reflect different moments for a very short time. They are reset when the engine is started again.

IPC v2 is used; the old v1 service and the new interface do not work together. If you have 0.1 installed, first stop the engine, exit the interface and remove the old service with an administrator PowerShell; then install the service from the current package and open the new interface. The scripts do not silently install over the same service. A clean installation resets the settings. At protocol level, the old settings JSON can be read with the new fields off and TTL 3.

A ClientHello split across multiple TLS records, IP fragments, IPv4 options, IPv6 extensions, TCP-AO/MD5, DNS/QUIC/HTTP3 and suppression of passive DPI RSTs are out of scope. This version is a desktop alpha development package. The Discord/Roblox HTTPS success of the 0.3 reverse order/checksum profile was measured on this computer; it is not a guarantee for other networks or for all applications. [Live results](LIVE-TEST-0.3.md). For a 0.2 update, the new package's `update-service.ps1` script keeps the settings; the interface and the service must be updated together.

## Validation and CPU micro-benchmark

Synthetic tests cover all two-part boundaries, IPv4/IPv6, sequence wraparound, out-of-order segments, consistent/conflicting overlaps, timeout, FIN/RST/SYN, packet/flow/byte limits, send errors, settings migration and separation of the fake content. Random segment offset/content tests check for panics and memory limits. The official WinDivert DLL helpers compile both filters and compare the checksums of split and fake packets with an independent calculation; the driver is not opened.

`cargo bench --locked -p taira-engine --bench stream`: one warm-up + 31 batches, 20,000 synthetic starts per batch; the driver, network, system calls and the 120 ms wait are not included. The 0.2 measurements below are not measurements of the new reverse/checksum profiles; they are percentiles of batch averages, not the latency of a single connection. Single run on the same local Windows 10 / Ryzen 5 7500F / Rust 1.98.1 development machine; CPU affinity was not pinned.

| Workload | Input packets | P50 ns/start | P95 ns/start |
| --- | ---: | ---: | ---: |
| IPv4 / 512 TLS bytes / default | 1 | 114.5 | 137.2 |
| IPv6 / 1400 TLS bytes / default | 1 | 150.9 | 179.3 |
| IPv4 / 512 / TTL | 1 | 147.8 | 197.2 |
| IPv4 / 512 / reassembly | 2 | 567.7 | 595.7 |
| IPv6 / 1400 / reassembly + TTL | 2 | 1032.5 | 1054.5 |

For a complete record, additional heap allocation per packet was tested as **0** in all fake modes; initial setup allocations are not included. Storing and zeroing segmented records adds allocation/CPU cost. These measurements do not show internet speed, WinDivert capacity or superiority over GoodbyeDPI.
