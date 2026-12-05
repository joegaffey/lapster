# 0030. Multiplayer car contact with local collidable kinematic proxies

- Status: accepted
- Date: 2026-12-05
- Deciders: architect, @joegaffey
- Related: ADR-0013, ADR-0019, ADR-0020, the `contact-authority` spike
  (2026-12-05), `docs/multiplayer.md`, `docs/features/online-contact.md`,
  `GOALS.md`

## Context

The relay is intentionally non-authoritative: each client simulates its own car
and renders remote cars from 30 Hz snapshots. ADR-0020 proposed observation-only
online contact, leaving remote cars as non-colliding ghosts.

The product direction is that both drivers always feel contact at the lowest
possible latency, with the simplest solution, ideally indistinguishable from an
AI race (the ADR-0019 co-simulated contact reference).

The `contact-authority` spike compared observation-only (A), local one-way
kinematic proxies (B1/B2/B2'), and server-arbitrated contact (C) using the real
`sim-core` solver and a simulated network channel. B2 won: it reached 100%
felt-on-both-sides with 0 ms detection latency and the lowest penetration. C
failed (40-60% felt, 21-173 ms measured latency) and is rejected. A two-device
LAN validation of the B2 prototype confirmed mutual shove, working stale-ghost
fallback, and no instability; `contactDelay=30` read right, while 50 ms felt
slightly laggy.

## Decision

1. **Resolve contact locally.** Each client simulates only its own car. Every
   remote car is a collidable kinematic proxy driven by that remote's snapshot
   stream. Each client applies the contact response only to its own car; remote
   cars are never simulated, corrected, or moved by another client.

2. **Collide with what is rendered.** The proxy pose is the same interpolated
   pose the remote rig is drawn at. The web side sends that pose (plus velocity,
   angular velocity, and a `fresh` flag) to the physics worker at 30 Hz; the
   worker extrapolates between updates (bounded to about 100 ms) and resolves at
   the 500 Hz fixed step.

3. **Shared multiplayer timeline.** The multiplayer render and contact timeline
   is 30 ms, separate from AI interpolation (which stays at 32 ms). A hidden
   `contactDelay=30|50|100` debug override remains for tuning. Single-player and
   AI contact are unchanged.

4. **One car per room.** The existing relay rule fixes one car and one track per
   room. The proxy's mass, inertia, and contact box are derived from the shared
   car pack; the 64-float snapshot and the net protocol are unchanged. Mixed-car
   rooms would require roster metadata and a later decision.

5. **Bound the response.** A per-pair impulse cooldown (about 20 ms) and local
   velocity/angular caps (about 20 m/s and 3 rad/s) stop repeated or stale
   over-response. These are feel constants, not a rigid-body model.

6. **Stale streams become ghosts.** If a remote stream is older than 250 ms the
   car stops colliding and is rendered translucent; it recovers after about
   500 ms of fresh data, with hysteresis to avoid flicker.

7. **Proxy is the multiplayer default.** `observe` remains a hidden rollback
   mode (render/audio only, no physical response, no UI). The hidden `contact`
   flag selects it when needed.

8. **No authority.** No server physics, remote correction, anti-cheat, or
   competitive guarantees. Clients may diverge; both still feel their own bump.

9. **No versioned contract change.** The worker control messages are internal to
   the physics worker and web client. `sim-core` gains an additive contact API.

## Consequences

### Positive

- Both drivers feel contact at local, fixed-step latency with no server round
  trip.
- The relay stays non-authoritative and asset-free; no protocol or snapshot
  change is needed.
- `observe` is a one-URL rollback, and single-player/AI behavior is untouched.
- The design reuses the existing solver and the AI-race reference.

### Negative / risks

- Each client resolves independently, so outcomes can diverge and one client
  cannot directly push another car; the other client moves itself and the motion
  propagates over the network.
- The proxy is kinematic; long contact is not energy-conserving and needs the
  impulse caps and cooldown.
- A 30 ms timeline is tight on jittery or lossy links; an adaptive delay may be
  needed later.
- Detection samples discrete poses, so high-speed crossings can still tunnel
  without swept detection.
- Mixed-car rooms are not supported by this decision.

## Alternatives considered

- **Observation-only online contact (ADR-0020).** Rejected by the product: it
  gives no physical feel.
- **Server-authoritative contact (C).** Rejected: a round trip adds 120-300 ms,
  requires the relay to know car geometry and physics, and fails the feel bar.
- **Full two-way local simulation of remote cars.** Rejected: it doubles the
  simulated field and needs remote input exchange and reconciliation.
- **Unbounded extrapolation (B2').** Rejected: it over-shoots and invents
  contacts at race speed.

## Follow-up

- Promote through the strict workflow (physics, web, render), including the full
  workspace and browser gate.
- Tune the impulse cap/cooldown and the 30 ms default across car packs.
- Measure worker cost with the full remote-slot budget.
- Consider swept detection if high-speed tunneling is observed.
- Revisit mixed-car rooms and an adaptive interpolation delay separately.
