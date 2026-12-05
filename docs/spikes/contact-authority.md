# Spike: contact authority (Phases 1-2)

- **Status:** Phase 1 complete; Phase 2 implemented behind a hidden flag (local only, not pushed)
- **Branch:** `spike/contact-authority` (local only, not pushed)
- **Date:** 2026-12-05
- **Related:** ADR-0013, ADR-0019, ADR-0020,
  `docs/features/online-contact.md`, `docs/multiplayer.md`
- **Harness:** `crates/sim-core/examples/contact_authority.rs`
- **Command:** `cargo run -p sim-core --example contact_authority`

## 1. Objective

Quantitatively compare online car-to-car contact policies against the existing
co-simulated contact reference (ADR-0019) using the real `sim-core` vehicle
model and contact solver, a simulated 30 Hz snapshot stream, and configurable
latency/jitter/loss. The product target is that both drivers always feel
contact at the lowest possible latency, ideally indistinguishable from an AI
race, with a collidable kinematic remote proxy and a ghost fallback only when
the remote stream is stale.

Phase 1 is a harness and report only. It does not implement relay authority,
relay messages, or any web/worker integration.

## 2. Method

### Reference (AI race baseline)

Two real `Vehicle`s are stepped at 500 Hz and pair-resolved every tick with the
existing `resolve_car_contact` (ADR-0019). This is the co-sim truth pair. The
reference includes the existing restitution, friction, angular-scale,
penetration-slop, and correction caps.

### Policies

| Policy | Behaviour |
|---|---|
| A | Observation only: local car never responds physically. |
| B1 | Local response, detector at ~60 Hz (every 8 ticks) against the interpolated remote proxy. |
| B2 | Local response, detector every tick (500 Hz) against the interpolated remote proxy. |
| B2' | B2 plus forward extrapolation of the remote proxy by `latency + 100 ms` before detection. |
| C | Server-arbitrated model: server receives 30 Hz streams, interpolates, detects at ~60 Hz, and broadcasts an impulse after one-way latency; each client applies it to its own car. No relay code. |

Each policy run simulates only the local car. The remote car is a
`KinematicBody` driven by the truth trajectory's snapshot stream. Detection and
response use the same probe/manifold/impulse logic as the co-sim resolver; the
remote body contributes mass and inertia to the impulse denominator but never
moves. This is a "collidable kinematic proxy": remote motion is kinematic,
remote mass still shapes the local response so the feel can match a two-body
race without simulating the remote car.

### Network model

| Parameter | Value |
|---|---|
| Upload rate | 30 Hz |
| Interpolation delay | 100 ms (matches `RemoteStateBuffer` default) |
| History | 24 frames |
| Stale/ghost threshold | 250 ms since newest arrival |
| Profiles | ideal 0 ms; LAN 20±2 ms; broadband 60±10 ms, 1% loss; poor 120±30 ms, 3% loss |

Delivery order and jitter are seeded with a small xorshift RNG. No new
dependencies. The rendered proxy target is `now - latency - interpolation
delay`, matching the buffer's estimated clock offset, so a higher-latency
profile also shows a more stale remote pose.

### Scenarios

Offset head-on, rear-end punt, parallel side-swipe, corner clip, resting
side-by-side, and a high-speed pass-through tunneling probe (160 m/s closing).
1.2 s per scenario. All scenarios produce contact in the co-sim reference.

### Metrics

- **Felt both:** fraction of sides that received any physical response, over
  the five non-tunneling scenarios.
- **Latency:** first response tick minus first tick of rendered-box overlap,
  in ms.
- **Pos/vel error:** final local divergence from the co-sim reference.
- **Residual penetration:** maximum rendered-proxy penetration.
- **Overshoot:** maximum separation beyond the reference separation after truth
  contact.
- **Tunnel misses:** tunneling-probe sides that did not respond, or separated
  more than 1 m beyond the reference.
- **CPU:** wall-clock per detection/resolution call (approximate).
- **Determinism:** two full sweeps with the same seeds produce the same metric
  checksum; wall-clock CPU is excluded.

## 3. Results

Headline columns exclude the high-speed tunneling probe; its misses are the last
column. Values are means over both sides and the five non-tunneling scenarios.

| Policy | Profile | Felt both | Latency ms | Pos err m | Vel err m/s | Residual pen m | Overshoot m | Tunnel misses | CPU µs |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A observation-only | ideal 0ms | 0% | n/a | 8.703 | 8.793 | 0.734 | 0.000 | 2 | n/a |
| A observation-only | LAN 20±2ms | 0% | n/a | 8.703 | 8.793 | 0.735 | 0.000 | 2 | n/a |
| A observation-only | broadband 60±10ms 1% | 0% | n/a | 8.703 | 8.793 | 0.730 | 0.000 | 2 | n/a |
| A observation-only | poor 120±30ms 3% | 0% | n/a | 8.703 | 8.793 | 0.684 | 0.000 | 2 | n/a |
| B1 60Hz kinematic | ideal 0ms | 100% | 7.2 | 4.141 | 3.498 | 0.339 | 3.447 | 2 | 2.450 |
| B1 60Hz kinematic | LAN 20±2ms | 100% | 8.2 | 5.727 | 5.057 | 0.227 | 4.983 | 2 | 1.692 |
| B1 60Hz kinematic | broadband 60±10ms 1% | 100% | 6.8 | 5.844 | 4.951 | 0.272 | 4.996 | 2 | 1.797 |
| B1 60Hz kinematic | poor 120±30ms 3% | 100% | 5.8 | 5.202 | 4.663 | 0.447 | 4.297 | 2 | 2.069 |
| B2 500Hz kinematic | ideal 0ms | 100% | 0.0 | 5.406 | 4.692 | 0.151 | 4.754 | 2 | 1.306 |
| B2 500Hz kinematic | LAN 20±2ms | 100% | 0.0 | 5.436 | 4.803 | 0.149 | 4.779 | 2 | 1.296 |
| B2 500Hz kinematic | broadband 60±10ms 1% | 100% | 0.0 | 5.579 | 4.963 | 0.188 | 4.871 | 2 | 1.243 |
| B2 500Hz kinematic | poor 120±30ms 3% | 100% | 0.0 | 6.617 | 5.808 | 0.355 | 5.339 | 2 | 1.243 |
| B2' 500Hz + extrapolation | ideal 0ms | 100% | 10.2 | 6.526 | 4.771 | 0.211 | 6.195 | 2 | 1.281 |
| B2' 500Hz + extrapolation | LAN 20±2ms | 100% | 12.2 | 6.335 | 5.106 | 0.211 | 5.845 | 2 | 1.350 |
| B2' 500Hz + extrapolation | broadband 60±10ms 1% | 100% | 13.2 | 6.276 | 5.547 | 0.291 | 5.979 | 2 | 1.381 |
| B2' 500Hz + extrapolation | poor 120±30ms 3% | 100% | 13.2 | 5.828 | 4.531 | 0.349 | 5.292 | 2 | 1.350 |
| C server-arbitrated | ideal 0ms | 60% | 20.7 | 8.564 | 8.638 | 0.734 | 2.216 | 2 | 1.481 |
| C server-arbitrated | LAN 20±2ms | 40% | 31.0 | 8.703 | 8.793 | 0.735 | 2.353 | 2 | 1.441 |
| C server-arbitrated | broadband 60±10ms 1% | 60% | 99.3 | 8.584 | 8.639 | 0.731 | 2.235 | 2 | 1.473 |
| C server-arbitrated | poor 120±30ms 3% | 60% | 173.3 | 8.703 | 8.793 | 0.684 | 2.353 | 2 | 1.500 |

C's CPU is the server detector only. B1 and B2 CPU is per detection call; B2
runs ~8.3x more calls per second, so its per-second contact cost is about 0.65
ms/s of simulated time in this harness.

Determinism: **PASS** (identical metric checksums across two seeded sweeps).

## 4. Findings

1. **Local response is viable for feel.** B1 and B2 both hit 100% felt on every
   profile and stay near the reference: roughly 4-7 m final divergence over
   aggressive contact manoeuvres, versus ~8.7 m for pass-through. B2 responds
   in the same frame as the rendered overlap (0.0 ms measured); B1's 60 Hz
   detector adds ~6-8 ms and roughly doubles residual penetration. Detection
   cadence was not the dominant error; remote-pose staleness was.

2. **Network latency did not create detection latency for B.** The detector
   fires as soon as the *rendered* proxy overlaps, so measured latency is flat
   across profiles. The network cost appears instead as a more stale/incorrect
   proxy, which raises divergence and residual penetration (B2 poor: 0.355 m
   vs ideal 0.151 m). A low-latency contact pose separate from the 100 ms render
   interpolation is therefore the main Phase-2 lever.

3. **Legacy 100 ms interpolation is the real enemy.** With a 100 ms-delayed
   proxy at 20-80 m/s, the local car drives into where the remote *was*. B2's
   penetration is lowest of all policies, but it still cannot match the
   reference because the contact geometry is 2-8 m stale. The high-speed probe
   shows this starkly: B1/B2 eventually respond but separate far beyond the
   reference (tunnel misses 2/2).

4. **Naive full extrapolation (B2') is not a win.** Extrapolating by
   `latency + 100 ms` over-shoots at race speeds: divergence and overshoot are
   worse than B2, latency is not lower, and it still misses both high-speed
   sides. A bounded extrapolation (or swept detector) is needed, not unbounded
   constant-velocity projection.

5. **Server arbitration (C) loses as expected.** Felt-on-both is only 40-60%,
   measured latency rises from ~21 ms ideal to ~173 ms poor, and divergence is
   essentially pass-through. Its only apparent advantage is lower overshoot,
   because it responds late and weakly. This confirms C as a falsification arm,
   not a candidate.

6. **Mass-aware kinematic proxies are close, but not free.** Letting the remote
   body's mass/inertia enter the impulse denominator (while keeping its motion
   kinematic) was necessary for B to approach the co-sim reference. That data is
   not in the 64-float snapshot; see assumptions.

## 5. Interfaces and assumptions

### Additive `sim-core` surface (spike only)

`crates/sim-core/src/contact.rs` gained, additively:

- `KinematicBody` (`position`, `rotation`, `velocity`, `angular_velocity`,
  `collision_box`, `tick`, `inverse_mass`, `inverse_inertia`).
- `resolve_kinematic_contact(&mut Vehicle, &KinematicBody) -> Option<CarContact>`.
- `kinematic_penetration(&Vehicle, &KinematicBody) -> f32`.
- Internal refactor: `BodyBox::from_parts`, `detect_boxes`, `planar_axes_from`
  so detection is shared between the vehicle/vehicle and vehicle/kinematic paths.

No `lib.rs`, `Cargo.toml`, `Cargo.lock`, contract, relay, web, or worker file
was changed. The new path is inert unless called; existing co-sim behaviour and
tests are unchanged.

### Assumptions

- **Truth-as-proxy.** The remote proxy is driven by the co-sim truth trajectory,
  not by the remote client's own diverged simulation. This isolates the local
  response; a real deployment would feed the remote's actual snapshot stream.
- **Shared car model.** The harness gives the proxy the same mass, inertia, and
  collision box as the local car. Real clients may face different car packs per
  slot.
- **Snapshot data gap (explicit).** Policy C's server, and any mass-aware local
  proxy, needs mass, inertia, and contact-box data. The 64-float snapshot does
  not carry them. Phase 2 must either add metadata to the roster/snapshot or
  assume the shared car model and derive them from the pack.
- **Server model is generous.** C uses truth contact impulses and the same
  mass model on the server; it is an upper bound on C, not a strawman.
- **No continuous collision detection.** All policies sample discrete poses, so
  the high-speed probe measures tunneling; a real implementation could add
  swept detection.
- Metrics use one seeded traffic pattern per cell. Determinism is verified, but
  sensitivity to seed/jitter phase is not characterized.

## 6. Risks

- A collidable proxy driven by the 100 ms render buffer produces late, large
  impulses and repeated contacts; without an impulse cap or cooldown the local
  car can over-respond (B2 overshoot is comparable to B1 despite lower
  penetration).
- Mass-aware local response is not energy-conserving (the remote never moves)
  and could inject or remove energy over a long contact.
- Divergence from the co-sim reference is large for every non-C policy under
  aggressive manoeuvres, even when "felt" is 100%; feel may be acceptable while
  the trajectory is not reference-identical.
- Naive extrapolation can invent contacts at high speed, which is worse than a
  late real contact.
- The harness compiles as a native example; wasm/worker timing is not measured.

## 7. Recommendation

**test** — build a small real B2 worker slice and validate on the dev preview,
not a promotion. The spike supports the product direction (collidable kinematic
proxy, local physical response) but shows that B2 only works well with two
changes that are not in the current pipeline:

1. a **low-latency contact pose** separate from the 100 ms render interpolation,
   with bounded extrapolation and/or swept detection;
2. a **mass/inertia-aware impulse** with a per-contact impulse cap or cooldown
   to stop repeated over-response against a stale proxy.

If those are not acceptable, B1 is a simpler fallback with slightly more
penetration and 6-8 ms of detector latency. C should be discarded.

## 8. Open questions

- Can the snapshot or roster carry per-car collision extents, mass, and
  inertia, or is a shared car model an acceptable constraint?
- Should contact use the render timeline at all, or a separate, shallower
  contact interpolation delay (for example 20-30 ms)?
- What is the right bounded extrapolation/swept-detection policy at 60-100 m/s?
- Is trajectory divergence from the AI co-sim acceptable if the felt response
  and separation look right?
- Does a per-contact impulse cap hold up over long wheel-to-wheel contact?
- Is server arbitration ever worth revisiting for anti-cheat, or is it out of
  scope permanently?
- How does the field size (up to 9 AI, remote slots) change per-tick cost?

## 9. Phase 2 implementation

The worker/web B2 slice is implemented behind a hidden rollback flag:
`?contact=observe|proxy`, default `observe`. `observe` is the shipping
behaviour: remote cars render and sound, but cannot be felt. `proxy` makes
fresh remote poses collidable in the physics worker. No relay, net-protocol,
snapshot, or contract change was made.

### Pose timeline

- Multiplayer uses one shorter interpolation delay shared by rendering and
  contact: `MULTIPLAYER_INTERPOLATION_MS = 50` in
  `web/src/net/remote-state.ts`. AI stays at 32 ms; single-player is unchanged.
- `?contactDelay=30|50|100` is a hidden test override for the spike. It changes
  the one multiplayer buffer used for both the drawn pose and the proxy feed.
- The main thread feeds the **currently rendered** interpolated pose (position,
  rotation, velocity, angular velocity) to the worker at 30 Hz, batched, not a
  second clock-sync timeline.

### Worker

`crates/sim-worker/src/lib.rs` gained an inert-by-default remote contact state:

- `set_remote_contact_mode("observe" | "proxy")`.
- `update_remote_proxies(json)`: replaces the proxy list from the rendered
  pose feed. Malformed entries are skipped; omitting a slot removes it.
- Per fixed tick, each fresh proxy is projected from its last update with
  constant velocity/angular velocity, bounded to 100 ms.
- The local car is resolved with the existing
  `resolve_kinematic_contact`; the remote pose never moves.
- Mass, inertia, and contact box come from the local car's installed pack
  (one car per room). No snapshot metadata is added.
- Per-pair limits: one impulse per proxy per 20 ms; during that cooldown the
  resolver still separates boxes but its velocity/angular response is dropped.
  A single contact's local velocity change is capped at 20 m/s and angular
  change at 3 rad/s.
- A proxy marked `fresh: false`, or older than 250 ms at the worker, is not
  collidable. The age backstop covers a feed that stops without a final update.
- Events reuse the existing `contacts` path with the local car as slot `0` and
  the proxy as `slot + 1`; render/audio feedback is unchanged.
- `remote_proxy_count()`, `remote_contact_mode()`, and `remote_status()` expose
  small diagnostic status. `remote_status` is not consumed by the renderer yet.

### Web

- `web/src/sim/remote-contact.ts` owns `?contact` / `?contactDelay` parsing,
  the 250 ms stale / 500 ms recovery hysteresis, and conversion of a rendered
  snapshot frame into a proxy update.
- `PhysicsClient` gained `setRemoteContactMode` and `updateRemoteProxies`.
- `web/drive/main.ts` creates multiplayer buffers at the shared 50 ms delay,
  updates freshness from `RemoteStateBuffer.age()`, feeds proxies in `proxy`
  mode, and sends an empty list when the last remote leaves.
- `crates/sim-render` gained `set_remote_ghost(slot, bool)`. A stale remote
  stays at its last rendered pose at 32% alpha (no shadows) instead of
  disappearing; it returns to solid only after 500 ms of fresh data.
- A hidden test hook (`window.__driveContactProxy`) exists only when a
  `?contact` parameter is present, so the browser integration spec can inject
  a proxy without a relay.

### Deliberate non-goals

No relay authority, no anti-cheat, no remote correction, no snapshot/roster
metadata, no UI, no server arbitration.

## 10. Verification

Phase 1:

| Command | Result |
|---|---|
| `cargo run -p sim-core --example contact_authority` | PASS (table + determinism PASS) |
| `cargo test -p sim-core` | PASS (104 passed) |
| `cargo fmt --check` | PASS |
| `cargo clippy -p sim-core --all-targets -- -D warnings` | PASS |

Phase 2:

| Command | Result |
|---|---|
| `cargo test -p sim-core -p sim-worker -p sim-render` | PASS (104 + 89 + 29 passed; 3 ignored measurement tests) |
| `cargo fmt --check` | PASS |
| `cargo clippy -p sim-core -p sim-worker -p sim-render --all-targets -- -D warnings` | PASS |
| `cargo check -p sim-types -p sim-asset -p sim-core -p sim-render -p sim-worker --target wasm32-unknown-unknown` | PASS |
| `npm --prefix web test` | PASS (165 passed) |
| `npm --prefix web run test:viewer -- tests/drive-viewer.spec.ts tests/race-loop.spec.ts tests/ai-audio.spec.ts tests/multiplayer.spec.ts` | PASS (45 passed, including the `contact=proxy` integration test and AI-race regressions) |

The three ignored `sim-worker` tests are the manual measurement runs
(`measure_remote_proxy_contact_cost`, `measure_proxy_contact_latency`,
`measure_proxy_divergence_and_overshoot`). The viewer run includes the new
`contact=proxy applies a fresh remote pose; observe stays inert` spec and the
existing AI field/race specs. `git diff --check`, `git status --short`, and
`git diff --stat` were reviewed; only the intended spike source, test, and doc
paths changed (plus pre-existing untracked `.vite/` and an unrelated wgpu spike
doc). No raw logs, diffs, or file contents are included.

## 11. Phase 1 architect sign-off — 2026-12-05

Reviewed the diff (additive `KinematicBody` + `resolve_kinematic_contact` and a
detector refactor; no contract, Cargo, relay, web, or worker files touched) and
re-ran the scoped verification:

| Command | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo run -p sim-core --example contact_authority` | pass; numbers reproduce and determinism checksum matches |
| `cargo test -p sim-core` | pass (104) |
| `cargo clippy -p sim-core --all-targets -- -D warnings` | pass |

Disposition: **retain for Phase 2; no external share or promotion yet.**

- The collidable kinematic proxy direction is supported; pure server arbitration
  (C) is rejected as a feel path.
- Phase 2 is not implemented and must add the two levers the report identifies
  before any dev-preview feel test: a low-latency contact pose separate from the
  100 ms render interpolation (bounded extrapolation and/or swept detection),
  and a mass/inertia-aware impulse with a per-contact cap or cooldown.
- The snapshot metadata gap (mass/inertia/contact extents) is an architect-level
  contract question for Phase 2.
- No ADR is recorded yet; the comparison conclusion is deferred to the end of
  Phase 2 as agreed with the product owner.

## 12. Phase 2 measurements

Timing is from the implemented worker path, not the Phase 1 harness. Native
numbers are an x86_64 release build of the `sim-worker` unit measurement with a
minimal flat collider, a stationary local car, 1-3 overlapping proxies, 20 000
contact calls and 2 000 full steps. Browser numbers are the real wasm worker
diagnostics on the minimal track/car with a 30 Hz proxy feed.

| Proxies | Contact pass µs (native) | Step P50 ms (native) | Step P99 ms (native) | Steps > 2 ms |
|---:|---:|---:|---:|---:|
| 1 | 0.345 | 0.0008 | 0.0010 | 0/2000 |
| 2 | 0.458 | 0.0008 | 0.0010 | 0/2000 |
| 3 | 0.639 | 0.0008 | 0.0010 | 0/2000 |

| Proxies | Step P50 ms (browser) | Step P99 ms (browser) | Dropped ticks | Physics Hz |
|---:|---:|---:|---:|---:|
| 1 | 0.010 | 0.035 | 0 | 500.0 |
| 2 | 0.010 | 0.030 | 0 | 500.0 |
| 3 | 0.010 | 0.025 | 0 | 500.0 |

The browser run also recorded 16-24 catch-up events over 2.5 s from normal
browser scheduling, not from contact. These scenes are small; they are a
lower bound, not a worst-case scene.

**Detection latency:** 0.0 ms for head-on, side, and rear cases. Per-tick
resolution fires on the same fixed tick as rendered overlap (overlap and first
response tick were identical: 97, 51, and 217 respectively).

**Divergence and overshoot** (truth-as-proxy, aggressive starts, 1.2 s,
50 ms render/contact delay, 30 Hz updates):

| Case | Pos err m | Vel err m/s | Max overshoot m |
|---|---:|---:|---:|
| Head-on | 5.44 | 4.59 | 5.38 |
| Rear-end | 6.50 | 6.99 | 5.19 |
| Side-swipe | 0.03 | 0.00 | 0.03 |

Side-swipe is excellent. Head-on and rear-end still diverge under long,
aggressive contact even with the cap and cooldown; that is consistent with the
Phase 1 finding that stale remote geometry, not detection cadence, is the
dominant error. Real two-client feel and divergence are not measured yet.

## 13. How to test locally with two browsers

1. Build and serve: `npm --prefix web run serve:multiplayer`. It builds the
   viewer if needed, starts the relay, and prints the local URL. No relay or
   protocol change is required.
2. Open the room in two browser windows (normal and private is fine). Keep the
   same track and car in both; the room is one car per track.
3. Drive into each other with the flag on the drive URL:
   `...?mp=1&room=SPIKE1&contact=proxy`. Without `contact` the default is
   `observe`, which must stay inert (no physical push).
4. Compare timelines with `?contactDelay=30`, `50`, and `100` (hidden spike
   override). The default is 50.
5. Stale behaviour: background/close one tab, or throttle its network. After
   250 ms the other client stops colliding and draws the remote as a
   translucent ghost; after 500 ms of fresh data it becomes solid again.
6. Roll back by reloading without `?contact` (or with `?contact=observe`).
7. Automated checks:
   - `npm --prefix web run test:viewer -- tests/drive-viewer.spec.ts --grep "contact=proxy applies"`
   - `npm --prefix web test` (flag parsing, payload building, hysteresis)
   - `cargo test -p sim-worker remote_proxy` and
     `cargo test -p sim-worker proxy_`

## 14. Phase 2 risks and open questions

- Head-on/rear divergence and overshoot remain large in the truth-as-proxy
  measurement. Two-client feel is the next gate.
- The test feeds truth-derived remote poses; a real remote client's own
  diverged stream may reduce or increase apparent penetration.
- Extrapolation is bounded constant velocity, not swept detection. High-speed
  crossings can still tunnel.
- The 20 m/s / 3 rad/s caps and 20 ms impulse cooldown are feel constants and
  need tuning across car packs and the three tested delays.
- The ghost is alpha-only. An outline or desaturation may read better; the
  current 32% alpha is the minimal bounded implementation.
- Proxy mass/inertia/box come from the local car pack under the one-car-per-room
  rule. Mixed-car rooms would need roster metadata.
- The worker age backstop uses the local tick, so a paused worker does not age
  proxies. The web feed normally sends `fresh: false` first.
- `remote_status()` exists but the renderer still derives ghost state from the
  web-side freshness machine.
- No server authority, anti-cheat, or remote correction; divergence is allowed.
- Is 50 ms the right shared delay, or is 30 ms acceptable on typical broadband?
- Should the impulse cap/cooldown be per car class rather than global?

## 15. Phase 2 recommendation

**test / share** — send the signed-off spike branch to the dev preview for a
two-client feel pass; do not promote. The implementation is green, hidden, and
rollback-safe (`observe` default). Before promotion, compare `observe` against
`proxy` at 30/50/100 ms with two real clients, record felt response and
divergence, choose the ghost presentation, and tune the cap/cooldown. If the
two-client result is not clearly better than `observe`, discard the proxy path
and keep the short render timeline independently if it reads better.

## 16. Phase 2 architect sign-off — 2026-12-05

Reviewed the combined diff: additive `sim-core` kinematic helper
(`kinematic_body_from_vehicle`), worker-side remote proxies (bounded
extrapolation, 250 ms stale backstop, 20 ms impulse cooldown, dv/dw caps),
hidden web plumbing (`?contact=observe|proxy`, `?contactDelay=30|50|100`), the
shared 50 ms multiplayer timeline, and a render-side alpha ghost. No contract,
`Cargo.*`, relay-protocol, or `package.json` changes; `observe` is the default
and inert; single-player and AI contact are unchanged.

Re-ran the scoped verification:

| Command | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo test -p sim-core -p sim-worker -p sim-render` | pass |
| `cargo clippy -p sim-core -p sim-worker -p sim-render --all-targets -- -D warnings` | pass |
| wasm check (`sim-types/asset/core/render/worker`) | pass |
| `npm --prefix web test` | 165 pass |
| viewer: drive-viewer, race-loop, ai-audio, multiplayer | 45 pass (6.1 min) |

Disposition: **test**. Authorize a signed-off dev-preview two-browser feel pass
at `?contact=proxy` with `?contactDelay=30|50|100` against `observe`; do not
promote. The full workspace gate is deferred to promotion. Before promotion:
record real two-client feel and divergence, choose the ghost presentation
(alpha-only now), tune the impulse cap/cooldown, and decide whether swept
detection is needed. No ADR yet; the comparison conclusion waits on the
two-client result.

## 17. Real two-device validation — 2026-12-05

Validated the Phase 2 build on two real devices over the LAN (`relay-server` on
port 3000, mobile client through a temporary HTTPS tunnel). The LAN HTTP origin
is not a secure context, so the phone requires HTTPS; the Chromebook worked only
because ChromeOS had `unsafely-treat-insecure-origin-as-secure` set for the
origin. Both clients used `?contact=proxy`.

Results:

- **Mutual:** each client shoves its own car; both directions felt. The remote
  proxy stays kinematic on the other client, as designed.
- **Feel:** `contactDelay=50` was slightly laggy; `contactDelay=30` reads right
  and stayed stable on LAN. Adopt **30 ms** as the multiplayer default.
- **Ghost:** a stale remote (>250 ms) turns translucent and stops colliding; it
  recovers after fresh data.
- **Stability:** no explosions, sticking, or visible post-contact jumps during
  the test.
- **Known papercut:** the lobby/invite rebuild drops `contact`/`contactDelay`,
  so testers must use the direct drive URL until `proxy` is the default.

Disposition: **promote**. The design clears the product bar on real devices.
Promotion goes through the strict workflow (worker re-implementation, full gate,
ADR, PR), never by merging this branch.
