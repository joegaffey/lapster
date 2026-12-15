# 0031. Multiplayer races: ready vote, lifecycle, and client-ranked standings

- Status: accepted
- Date: 2026-12-05
- Deciders: architect, @joegaffey
- Related: ADR-0013, ADR-0015, ADR-0019, ADR-0030, `docs/multiplayer.md`,
  `docs/features/race-manager.md`, `docs/features/ai-race.md`

## Context

Multiplayer is free driving: clients keep local physics and exchange 30 Hz
snapshots; the relay is non-authoritative. AI races start with a local 5 s
countdown from the web layer. There is no room race start, ready state, or
shared standings.

The product wants multiplayer races, a ready vote that starts a countdown when
all players are ready, the same manual start gate for single-player AI races, and
shared standings/results. The trigger is Enter, an on-screen control, or a
WebHID wheel button; gamepad support is deferred.

The relay is a message hub, not a physics authority. Shared standings must not
require the relay to simulate cars or load track assets.

## Decision

1. **Relay coordinates the race lifecycle; clients rank.** The relay owns the
   room's laps, ready flags, start signal, progress relay, quit votes, finish,
   and reset. It relays each client's reported progress verbatim and does not
   compute positions. All clients rank the same relayed progress with the same
   rules as the AI race director, so every client sees the same order.
2. **Ready unanimity.** A race starts when at least two racing players are in the
   room and every racing player is ready. The relay broadcasts one
   `race_start { race_id, laps, countdown_ms: 5000 }`; clients run the existing
   5 s countdown and then start the worker race. The start is locked; readiness
   cannot cancel it. After `race_finished`, all players are unready and must
   ready again for the next race.
3. **Room laps.** The room creator sets laps at room creation (default 5, range
   1-10). The room fixes laps like car and track; `Welcome` and `race_start`
   carry them. Single-player keeps its existing laps setting.
4. **Spectators.** A player who joins during countdown or running is a spectator
   for that race: no grid slot, no input, no progress report, no contact proxy,
   and AI-style spectator cameras. A spectator may ready only after the race
   finishes.
5. **Race end.** A race ends when every racing player has reported finished, or
   when a strict majority of racing players vote to quit. The relay broadcasts
   `race_finished { race_id, reason, progress }` with the final progress table;
   clients rank it and show AI-style results. Departed players are DNF.
6. **Progress is client-reported.** Each racing client reports its local
   `RaceState` progress (lap, sector, progress, distance, started, finished,
   finish time, best lap) at a low rate. This is not cheat-resistant and is
   accepted for the prototype; the relay validates shape, finiteness, race id,
   and rate only.
7. **Manual start for AI races.** Single-player AI races no longer start
   automatically. The same pre-race ready/start gate and 5 s countdown are shown;
   the AI cars wait on the grid in the worker's `Held` phase.
8. **Inputs.** Ready/start is bound to Enter, an on-screen button, and a
   configurable WebHID wheel button in the existing panel. Standard gamepad
   driving and gamepad ready are deferred.
9. **Contracts.** Additive net-protocol messages (`ready`, `race_start`,
   `race_progress`, `race_quit_vote`, `race_finished`), ready/spectating on
   `PlayerInfo`, `mode` on `Join`, and `mode`/`laps`/`race` on `Welcome`.
   Canonical `crates/relay-server/src/protocol.rs`, mirror
   `web/src/net/protocol.ts`. Relay and client deploy together. No `sim-types`,
   SAB, or asset-schema change.
10. **Room mode.** A room is created as `free` (default) or `race`. Free drive
    keeps the prior multiplayer behavior: garage-bay spawns, no ready,
    countdown, or standings, with contact still active; late joiners simply
    drive. Race uses the ready/lifecycle/standings flow. The creator sets the
    mode at creation and it is fixed like car/track/laps; the relay ignores
    ready/race messages in free rooms. Laps are only used in race mode.

## Consequences

### Positive

- Players get a real synchronized start from one ready signal.
- Shared standings are consistent across clients without server ranking or
  track assets on the relay.
- Single-player and multiplayer share the ready/start UX and countdown.
- Free-drive multiplayer is preserved as a separate room mode.
- The relay stays non-authoritative for physics.

### Negative / risks

- The relay now owns race lifecycle state; it is a coordinator, not just a hub.
- Client-reported progress can be spoofed; results are not competitive.
- A 5 s countdown triggered on receipt has small per-client start offsets.
- A stuck player can block the finish until a majority quits; there is no
  per-player timeout.
- Spectators and late joiners add roster/state cases to test.
- The room mode is fixed at creation; switching requires a new room.
- No gamepad support yet.

## Alternatives considered

- **Relay ranks standings.** Rejected: needs track assets and becomes a race
  authority.
- **Clients rank purely from snapshots.** Rejected: lap/sector state is not in
  the 64-float snapshot and clients would disagree.
- **Local-only standings.** Rejected by the product; players want shared results.
- **Server-authoritative physics/race.** Rejected: conflicts with the
  zero-backend and non-authoritative relay goals.
- **Auto-start.** Rejected; both SP and MP need an explicit ready gate.

## Follow-up

- Implement the relay lifecycle, web pre-race/spectator/standings/results/quit
  vote, and the single-player gate.
- Validate with two clients on the dev preview.
- Consider a per-player finish timeout and gamepad support later.
