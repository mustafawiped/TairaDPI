# TairaDPI automatic tuning — design

Status: approved by the user in chat (26 December 2026). Short design; it implements section 5.3 of the original 0.4 design and replaces it where stated below.

## Purpose

"Automatic" does not measure anything today; it runs the same fixed profile on every computer and network. That is why on some networks, even on the same computer, it does not bypass the block. On first use, Automatic should measure the network it is on, choose the method that works and then run with it. When users change networks, they should be able to start the measurement again.

## Goals

- On the first press of the power button, if Automatic is selected and there is no saved result: the engine turns on and the measurement starts.
- The result is saved; later starts use the saved method without measuring.
- A **Reconfigure** button in **Settings > Connection** while Automatic is selected.
- An information box when tuning ends: "If you move to another network and the bypass stops working, you can reconfigure it in Settings."
- The measurement takes at most 30 seconds and its progress is visible on the main screen.

## Non-goals

- Measuring by itself when the network changes, storing the network name, periodic measurement.
- QUIC/HTTP3. Measuring on IPv6-only networks (targets are tried over IPv4).
- Measuring on automatic start at Windows startup. If there is no saved result, the default profile runs and the interface shows a hint with a "Tune" action.

## Anti-goals

- Dropping open connections during the measurement.
- Taking a target, address, port or domain name over IPC.
- Deleting the saved method when there is no internet.

## Approaches

1. **Apply the candidates only to test connections (chosen).** The engine accepts a temporary profile for the service's own test ports; user traffic continues with the active profile. Needs a small addition to the engine.
2. **Switch the whole engine to each candidate in turn.** Less code, but during the measurement the user's new connections run into candidates that do not work.
3. **A ready-made list of profiles by network.** No measurement needed, but ISP behaviour changes within months (0.4 design, 2.9).

## Design

- **Targets:** control `www.cloudflare.com`; Discord `discord.com`, `gateway.discord.gg`, `updates.discord.com`, `cdn.discordapp.com`; Roblox `www.roblox.com`. They are built into the code. Addresses are resolved with DoH: first the selected provider (Cloudflare if it is off), then the others if there is no response.
- **Probe:** after the TCP connection, a real TLS handshake whose certificate is verified. A small (single-segment) and a large (~1.8 KB, two-segment) ClientHello. 2 seconds each for connecting and for the handshake.
- **Steps:** (1) A baseline without SNI, not touched by the engine; if the control target does not respond, the result is "unreachable". Other targets that do not respond drop out of the measurement. (2) A blocking check with SNI, not touched by the engine; a target for which not even one attempt passes is blocked. If there is no blocked target, first the existing method and then the candidates are tried on all targets, and the first one that breaks none of them is chosen. (The first design chose the existing method or candidate 1 here without trying it; a real network reset every connection that candidate 1 split.) (3) The candidates in order.
- **Candidates:** the 7 candidates of the 0.4 design, in the same order.
- **Passing condition:** two attempts at each of the two sizes pass for the blocked targets and the control; each target's median exceeds its fastest response in the baseline by at most 150 ms. The first one to pass is chosen.
- **Slow method:** if no candidate meets the time condition, the fastest of the candidates whose attempts all passed is chosen, and the user is told that it may be slow. The 0.4 design provided for this only for candidate 7; it was extended so that a light candidate that works on an unsteady Wi-Fi is not eliminated.
- **Filter:** 1–3 are measured with the narrow filter and 4–7 with the reassembly filter, because the wide filter changes the order of the first segment and its continuation. The engine restarts once at this switch; established connections continue.
- **If none passes, the targets are unreachable or the engine reports an error:** the previous profile and the saved record stay as they are, and the interface states the reason.
- **During the measurement:** Stop and switching to Manual cancel the measurement. Other settings are saved and the measurement continues.
- **Record:** a separate `Tuning` value in the protected service key; only the chosen profile. `Settings` does not change, so the installation scripts do not change either.
- **IPC v4:** a new `Tune` command (no parameters) and `tuning` in the snapshot (state, step, last result).

## Left to the implementer

The module layout, how the large ClientHello is produced, the interface component names.
