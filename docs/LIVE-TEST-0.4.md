# TairaDPI 0.4 (Plan 1: bypass core) — real Windows test

## Environment

- **Date and computer:** 5 December 2026, Windows 11 Pro x64 (build 26300) development computer.
- **Connection:** Wired Ethernet, IPv4 and IPv6, behind a home router.
- **ISP:** Poisons DNS responses. For example, it returns `195.175.254.2` and `2a01:358:4014:a00::3` for `discord.com`. It also applies DPI based on the TLS SNI.
- **Service and driver:** The tests were done through the LocalSystem service, updated with the user's approval, and the real WinDivert driver.
- **Settings:** The system DNS and proxy settings were not changed.

## Installation and settings migration

### Tests

`scripts/test.ps1` passed cleanly:

| Part | Result |
| --- | --- |
| DNS | 66 tests, 1 ignored |
| Engine | 45 tests, 4 ignored |
| Memory allocation | 3 tests |
| Protocol | 8 tests |
| Service | 21 tests |
| Update script | Passed |
| Interface | 19 tests and the build passed |

### Update

- The build was made with `scripts/build.ps1 -SkipTests`.
- The user ran `scripts/update-service.ps1` in an administrator PowerShell 7. On the first attempt, without administrator rights, the script asked for administrator rights and stopped without changing anything.
- The SHA-256 value of the installed service EXE matched the built EXE.

### Settings migration

The v2 settings of 0.3 were migrated to v3:

`{"autoConnect":true,"method":"auto","manual":{"splitAt":"record2","order":"reverse","fakeMode":"ttl","fakeTtl":32,"tcpReassembly":true},"dns":"cloudflare"}`

- The old profile was kept as the "Manual" profile.
- The engine ran with the default profile of the Automatic method: TLS header · 2 bytes, normal order, no fake packet, reassembly off.
- DNS protection was on and had answered 162 queries.
- The value written back to the registry was not read; the key requires administrator rights.

## First-segment acceptance gate

### Synthetic ClientHello measurement

A synthetic ClientHello was sent to fixed IPs. Two attempts were made for each target and each size. `OK` means a ServerHello arrived. The baseline is a ClientHello sent to the same IP without SNI. 104.18.48.115 returns a TLS alert to a request without SNI; that is also a valid round-trip time.

| Target | 517 B | 1850 B |
| --- | --- | --- |
| www.cloudflare.com (control) | OK 114–118 ms | OK 113–115 ms |
| discord.com | OK 106–111 ms | OK 108–110 ms |
| updates.discord.com | OK 110–114 ms | OK 111 ms |
| gateway.discord.gg | OK 113–114 ms | OK 114–115 ms |
| cdn.discordapp.com | OK 105–110 ms | OK 107–119 ms |
| media.discordapp.net | OK 106–113 ms | OK 106–115 ms |
| dl.discordapp.net | OK 120–129 ms | OK 110–133 ms |
| www.roblox.com | OK 117–122 ms | OK 122–123 ms |
| apis.roblox.com | OK 123 ms | OK 119–123 ms |

- Baselines without SNI are between 106 and 127 ms.
- The median exceeds the baseline by at most +12.5 ms; the limit is 150 ms.
- **Result:** Passed.

### Real clients

Two real clients were used:
- **curl:** Schannel, fixed IP with `--resolve`.
- **Headless Edge:** Sends a large, post-quantum ClientHello. It was run with `--host-resolver-rules` and `--disable-quic`.

A `404` response is the expected response of the root address; TLS and HTTP completed. `x35` means the TLS connection was cut.

| Target | Engine off | Automatic | Manual: 2 bytes, normal order |
| --- | --- | --- | --- |
| curl www.cloudflare.com | 200 | 200 | 200 |
| curl discord.com | x35 | 200 | 200 |
| curl updates.discord.com | x35 | 404 | 404 |
| curl gateway.discord.gg | x35 | 404 | 404 |
| curl www.roblox.com | x35 | 200 | 200 |
| Edge discord.com | blank page | opened, 3.2 s | opened, 2.4 s |
| Edge www.roblox.com | blank page | opened, 3.3 s | opened, 3.1 s |

While the engine was on:
- 0 errors, 0 fake packets.
- The number of flows split in the first segment was 117 and 102.
- DNS protection answered 182 and 165 queries; no queries were passed through.

**Comparison with 0.3:** In 0.3, split profiles without a fake packet had failed on this network. Only profiles containing a fake packet with a wrong checksum had passed. The first-segment path of 0.4 passed without a fake packet.

## DNS

Queries were made with the system DNS:
- The IPv4 servers are 1.1.1.1 and 1.0.0.1. Plain UDP queries to these servers are poisoned by the ISP.
- The IPv6 server is the router.

| Query | Response | Time |
| --- | --- | --- |
| discord.com A | 162.159.x (5 addresses) | 72 ms |
| discord.com AAAA | none (correct) | 56 ms |
| www.roblox.com A | 128.116.31.3 | 56 ms |
| clientsettings.roblox.com A | 128.116.31.3 | 54 ms |
| gateway.discord.gg A | 162.159.x (5 addresses) | 53 ms |
| updates.discord.com A | 162.159.x (5 addresses) | 56 ms |
| dl.discordapp.net A | 104.18.x (2 addresses) | 54 ms |

- `195.175.254.2` and `2a01:358:4014:a00::3` were never seen.
- The times fit a single DoH round trip. No 1–2 second retries were seen; Windows accepts the injected responses.
- HTTPS responses: `https://discord.com/api/v9/gateway` 200, `https://www.roblox.com/` 200, `https://clientsettings.roblox.com/v2/client-version/WindowsPlayer` 200.
- Counters: 20 answers, 0 fallbacks, 0 queries passed through.

## Discord

### Updater

The Discord updater had previously tried to move from x86 to x64 three times and failed; the log said "Prior transition failed state: true, count: 3". This was the cause of the "Update failed" screen the user saw.

About 40 seconds after the service was updated:
- The updater received the manifest from `updates.discord.com`.
- It downloaded and installed the new desktop version.
- It wrote "Update to latest complete" in 9 seconds.
- Discord reopened by itself with the new version.

There is no `CERT_E_` or `WSAETIMEDOUT` line in the updater log.

### User confirmation

The user confirmed the following:
- Sign-in works.
- The server list loads.
- A voice channel connects.

## Roblox

- The Roblox client is not installed on this computer. The `clientsettings.roblox.com` address, from which the launcher gets its version information, returned 200.
- `www.roblox.com` opened with curl and Edge.
- Games and joining a game were not tested; out of scope.

## Sites that are not blocked

Headless Edge was run with the system DNS and without pinning addresses:

| Site | Time |
| --- | --- |
| www.wikipedia.org | 1.3 s |
| www.cloudflare.com | 1.9 s |
| discord.com | 2.8 s |
| www.roblox.com | 2.9 s |

## Reverting

| State | discord.com A | discord.com AAAA |
| --- | --- | --- |
| After the engine is stopped | `195.175.254.2`, TTL 414 s | `2a01:358:4014:a00::3`, TTL 453 s |
| After the engine is restarted | 162.159.x, immediately | — |

- On stop, the cache was flushed and the system returned to its old, poisoned behaviour.
- On start, protection flushed the cache; correct responses came immediately.
- The settings and running state were preserved.

The poisoned response's lifetime of over 7 minutes shows why the cache must be flushed after a period without protection. The service now does this itself:
- It flushes the cache when the first provider response arrives, at least 2 seconds after the last query that went unprotected.
- This flush is done at most once every 30 seconds.

This behaviour was verified with unit tests. A live WAN outage was not tried.

## Known limits

- **TCP/53:** Not handled. Queries that switch to TCP after a TC=1 response are not protected.
- **Local DNS setups:** While DNS protection is on, local DNS setups such as Pi-hole or NextDNS are bypassed.
- **QUIC (UDP/443):** Will be handled in Plan 2.
- **PPPoE:** A PPPoE connection dialled by the computer itself counts as a tunnel. DNS is not protected on this connection, but the interface shows protection as on. This computer was not affected because it is behind a router.
- **VPN detection:** Looks at the interface type and the adapter description. On a VPN adapter that is not in the list, queries go to the selected provider.
- **Initial state:** DNS protection appears "on" even before the first response arrives. In this test, the increase of the answer counter was used as evidence.
- **DoH key exchange:** The classical method is used (rustls, ring provider). There is no post-quantum key exchange.
- **Scope:** The test was done only on this ISP and on this computer.

## Repeating

At the project root, while the engine is running:

```powershell
Resolve-DnsName discord.com -Type A -DnsOnly
Resolve-DnsName www.roblox.com -Type A -DnsOnly
curl.exe -s -o NUL -w "%{http_code}" https://discord.com/api/v9/gateway
curl.exe -s -o NUL -w "%{http_code}" https://clientsettings.roblox.com/v2/client-version/WindowsPlayer
```

The ClientHello measurement tool and the real client script are session-specific test tools; they are not in the repository. This document does not contain the computer's IP or MAC addresses, account names or user paths.
