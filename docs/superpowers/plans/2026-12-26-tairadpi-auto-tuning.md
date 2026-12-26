# TairaDPI automatic tuning — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Choose the Automatic method by measuring the network on first use, and measure again on request.

**Architecture:** The engine reads a temporary rule table per local port (`ProbeRules`). The `Tuner` thread in the service probes fixed targets; only the control thread manages the engine. The interface reads the state from the snapshot.

**Tech Stack:** Rust (tokio, rustls, WinDivert), React, Tauri 2.

**Spec:** [2026-12-26-tairadpi-auto-tuning-design.md](../specs/2026-12-26-tairadpi-auto-tuning-design.md)

## Global Constraints

- No new third-party packages; rustls 0.23.48, tokio-rustls 0.26.6 and webpki-roots 1.0.12 stay pinned.
- Time limits: 30 s in total, 2 s for connecting, 2 s for the handshake, +150 ms latency allowance.
- The `Settings` JSON and the installation scripts do not change.
- All steps in `scripts/test.ps1` pass.

## Review Focus

- Turning off during a measurement: the engine stops, the measurement is cancelled, the result is not saved.
- Reconfiguring without internet: the saved profile is kept.
- The window being closed during a measurement: the result is still applied.
- The DNS provider changing during a measurement: the candidate profile is not disturbed.
- A corrupt `Tuning` record: the service starts and it counts as not measured.

### Task 1: Engine rule table

**Files:** Create `crates/engine/src/probe.rs`; Modify `lib.rs`, `stream.rs`, `windivert.rs`; Test `stream_tests.rs`

**Produces:** `enum Rule { Untouched, Use(Profile) }`, `ProbeRules::hold(self: &Arc<Self>, port: u16, rule: Rule) -> RuleHold`, `Processor::with_probes(self, Arc<ProbeRules>) -> Self`, `Engine::probes(&self) -> Arc<ProbeRules>`

- [ ] Tests: an `Untouched` flow passes as it is; `Use` is applied only to its own port; when the rule is removed the flow returns to the base profile; a held flow is released with its own profile.

### Task 2: Finding addresses with DoH

**Files:** Create `crates/dns/src/lookup.rs`; Modify `lib.rs`, `message.rs`

**Produces:** `Lookup::new(DnsProvider) -> Lookup`, `async fn ipv4(&self, name: &str) -> Option<Ipv4Addr>`, `message::first_a(&[u8]) -> Option<Ipv4Addr>`

- [ ] Tests: the A record behind a CNAME is found; a truncated message does not panic; Cloudflare comes first for `Off`.

### Task 3: Protocol v4

**Files:** Modify `crates/protocol/src/lib.rs`, `examples/control.rs`

**Produces:** `Command::Tune`; `Tuning { state: TuningState, step: u8, steps: u8, result: Option<TuningResult> }`; `TuningState { Needed, Running, Ready }`; `TuningResult { Selected, Slow, NotBlocked, NotFound, Unreachable, Failed }`; `Snapshot.tuning`

### Task 4: Selection logic and probes

**Files:** Create `crates/service/src/tuner.rs`, `crates/service/src/probe.rs`

**Produces:** `trait Lab`, `async fn select<L: Lab>(Arc<L>) -> Outcome`, `Tuner::spawn(...)`, `Tuner::next(&self) -> Option<Event>`

- [ ] With a fake `Lab`: the first one to pass is chosen; without blocking, the first candidate that breaks no site; without the control, `Unreachable`; if none passes, `NotFound`; if only late candidates exist, the fastest as `Slow`; reassembly is requested once and before candidate 4; a candidate that breaks the control is eliminated.

### Task 5: Controller

**Files:** Modify `crates/service/src/controller.rs`, `service.rs`

- [ ] With `FakePlatform`: the first start measures, the second does not; `autoConnect` does not measure; the Review Focus items; a result that cannot be saved is not applied.

### Task 6: Interface

**Files:** Create `src/TuningNotice.tsx`; Modify `bridge.ts`, `useEngine.ts`, `view.ts`, `App.tsx`, `ConnectionSettings.tsx`, `SettingsSheet.tsx`, `style.css`, `src-tauri/src/lib.rs`, `src-tauri/build.rs`, `src-tauri/capabilities/main.json`

- [ ] Tests: the measurement is visible on the main screen; a finished measurement opens the box once; the button is visible only with Automatic; the "Tune" hint.

### Task 7: Documentation and validation

- [ ] README, ARCHITECTURE, SERVICE-SECURITY, VALIDATION and INTERFACE-DESIGN are updated; `scripts/test.ps1` passes cleanly.
