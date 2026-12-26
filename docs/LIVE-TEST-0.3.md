# TairaDPI 0.3 — real Windows test

17 September 2026, the existing Windows 10 x64 development computer and the existing network. The tests were done with the user's approval through the installed LocalSystem service and the real WinDivert driver. The service was updated with its settings and owner SID preserved; the SHA-256 value of the installed EXE matched the built EXE.

## Profile comparison

Two independent curl HTTP/1.1 HEAD requests per target, IPv4, normal TLS certificate verification. The control target is Cloudflare. `35 / 0` means a TLS connection error and no HTTP response received; the error received was connection reset.

| Profile | Cloudflare | Discord | Roblox |
| --- | --- | --- | --- |
| Reverse order / 2 bytes | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Reverse order / SNI | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Reverse order + wrong SEQ | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |
| Reverse order + wrong checksum | 200 × 2 | 200 × 2 | 200 × 2 |
| Reverse order + separate checksum and SEQ packets | 200 × 2 | 200 × 2 | 200 × 2 |
| Reverse order + TTL 3 and SEQ safeguard | 200 × 2 | 35 / 0 × 2 | 35 / 0 × 2 |

## Engine off/on verification

Two rounds of an **off → reverse order/checksum on** comparison were done. Each stage used a new curl process, IPv4, HTTP/1.1 GET, `--noproxy '*'`, a 6-second connection limit and a 12-second total limit. Certificate checking was not turned off; bodies/headers/cookies were not stored.

| Target | Off, both rounds | On, both rounds |
| --- | --- | --- |
| https://www.cloudflare.com/ | 200 | 200 |
| https://discord.com/ | TLS reset | 200 |
| https://www.roblox.com/ | TLS reset | 200 |
| https://discord.com/api/v10/gateway | TLS reset | 200 |
| https://users.roblox.com/v1/users/1 | TLS reset | 200 |

Raw local measurements: `.artifacts/live-test/v03/`, GET comparison `get-confirmation.json`. These files contain only fixed public test URLs, errors/codes and durations. No packet capture file or browsing history was produced. In the earlier diagnosis, the system DNS and Cloudflare DoH addresses matched; with a verified IP, requests still failed on the old SNI profile. The system DNS/proxy settings were not changed.

Settings left active: `reverse_tls_split`, `wrong_checksum`, reassembly off, `autoConnect=false`. The combined fake mode also worked, but the additional second packet was not found necessary. The last comparison snapshot had 5 captured/5 split/5 fake packets, 0 engine errors, 0 pending flows and 0 buffered bytes. These are engine counters; the evidence of application success is the HTTPS responses above.

## Scope limits and repeating

Discord sign-in, WebSocket session continuity, voice/video; the Roblox client, downloading/joining a game and UDP game traffic were not tested. No live IPv6 test and no tests on other ISPs were done. Reassembly was off in this successful profile; the field success must not be presented as reassembly success. Because GoodbyeDPI was not run, no comparative performance advantage can be inferred.

The interface and service of the new version must be used together. The profile cannot be changed while the engine is on. To measure again, at the project root:

```powershell
.\scripts\probe-https.ps1 -Label current -IpVersion 4 -Method GET -IncludeApi -Repetitions 2
```

This script tests only fixed public targets; it does not change the engine settings. If a target fails, do not interpret this as a general internet outage or as definite proof of DPI.
