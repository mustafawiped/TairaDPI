# GoodbyeDPI review and TairaDPI 0.3

17 September 2026. The sources reviewed are pinned to fixed commits:

- [ValdikSS/GoodbyeDPI — f593a276](https://github.com/ValdikSS/GoodbyeDPI/tree/f593a276f9ec753889f80208c6a7c5cf455df94a)
- [cagritaskn/GoodbyeDPI-Turkey — 8500f689](https://github.com/cagritaskn/GoodbyeDPI-Turkey/tree/8500f689bf45777b1529b50d76f04665ddd1ffac)
- Turkey distribution scripts: [release-0.2.3rc3-turkey](https://github.com/cagritaskn/GoodbyeDPI-Turkey/releases/tag/release-0.2.3rc3-turkey). The scripts in the ZIP were read; the GoodbyeDPI EXE was not run. It was not assumed that the current master sources and this old distribution are identical.

## Differences found in the source

`send_native_fragment` in [`goodbyedpi.c`](https://github.com/ValdikSS/GoodbyeDPI/blob/f593a276f9ec753889f80208c6a7c5cf455df94a/src/goodbyedpi.c) splits the TCP data and advances the sequence number of the second part. `--reverse-frag` sends the continuation part first. In the master reviewed, the `-7` profile uses splitting at two bytes, reverse order and a wrong checksum; `-8` additionally uses a separate fake packet with a wrong sequence number; `-9` additionally uses QUIC blocking. These are not IP fragmentation.

[`fakepackets.c`](https://github.com/ValdikSS/GoodbyeDPI/blob/f593a276f9ec753889f80208c6a7c5cf455df94a/src/fakepackets.c) sends the fake TLS content before the real start. The wrong checksum is made by changing the correctly calculated value. TTL/checksum/sequence methods selected together send separate fake packets. In the wrong sequence method, SEQ is reduced by 10000 and ACK by 66000. The source contains large fixed and dynamic TLS templates.

The main script with DNS redirection in the Turkey distribution uses `-5 --set-ttl 5` and Yandex DNS addresses/port 1253. The alternative scripts contain `-5`, TTL 3 and `-9`. So adding TTL alone does not mean applying all the profiles. DNS redirection, passive RST suppression and the QUIC behaviours are mechanisms separate from TCP splitting.

## Behaviour adopted in the Rust implementation

| Feature | TairaDPI 0.3 behaviour |
| --- | --- |
| Reverse split | Splits the first TLS record at 2 bytes or inside the SNI; the part carrying the higher SEQ is sent first. |
| Reassembly + reverse order | When the bounded first record is complete, the original segments are sent in reverse order by offset; no large combined IP packet is produced. |
| Checksum fake packet | The real SEQ/ACK is kept; it carries an independent 76-byte sample ClientHello; one bit of the correct checksum is changed. The send path does not correct it again. |
| Combined option | The checksum and wrong sequence number are sent as two separate fake packets; both count against the budget of 32 packets/second. |
| Sequence and TTL | The earlier `2^30` SEQ shift is kept; the ACK is not changed. TTL mode has the additional sequence safeguard. It is not the same as GoodbyeDPI. |
| Memory/performance | On the complete ClientHello path there is no additional heap allocation per packet, including the new modes; buffers are reused. The narrow filter is kept while reassembly is off. |
| Privacy | The real SNI, TLS random/session ID/key share are not copied into the fake content. Traffic content is not written to disk. |

The new methods were written as independent Rust code; no C sources or upstream fake TLS templates were copied into the product. TairaDPI is not equivalent to all GoodbyeDPI options. DNS/proxy changes, UDP/QUIC blocking, automatic TTL and passive RST suppression were not added in this work.

The checksum-only option is off by default. It relies on the end system rejecting the wrong TCP checksum; if a middlebox repairs the checksum, the connection may break. Validation on this device is not a guarantee for other networks.

## Measured result

On this computer, reverse order + checksum and reverse order + two separate fake packets provided Discord/Roblox HTTPS access. The reverse order, sequence number and TTL profiles were not sufficient on their own. The checksum profile, which produces a single extra packet, was left active. Details: [0.3 live report](LIVE-TEST-0.3.md).

No speed/CPU test was done against GoodbyeDPI under equal conditions. No claim is made of higher throughput, stronger bypassing in general or success on all ISPs.
