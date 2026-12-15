# 0032. Unified track start grid and drift race data

- Status: accepted
- Date: 2026-12-06
- Deciders: architect, @joegaffey
- Related: ADR-0011, ADR-0015, ADR-0021, ADR-0031, `docs/features/track-race-mvp.md`,
  `docs/multiplayer.md`

## Context

Race grids live inside `RaceData` (`crates/sim-types/src/race.rs`) only on
race-ready tracks (Loop Spline, the test-only Race Loop). Free-drive multiplayer
spawns from the generic garage-bay formula (`Vehicle::place_on_grid`), not from
the track. The Skidpad and Drift tracks have no grid and are not race-ready; the
Drift course is a closed circuit with a painted start grid but no `RaceData`.

The product wants free-drive multiplayer cars to start on the track using the
same positions as a race, with one start-grid metadata across all tracks:
Skidpad keeps its current bay positions, Loop Spline uses its AI grid, and Drift
gets a grid on its visible markers plus authored race data so it becomes
raceable.

## Decision

1. **One start grid on the track asset.** Add `TrackMetadata.start_grid:
   Vec<SpawnPoint>`. `RaceData` keeps the layout, start/finish, and sectors only;
   its grid is removed. Bump the asset `SCHEMA_VERSION` to 4 and
   `RACE_DATA_VERSION` to 2. Packs must be re-baked; old race chunks are rejected.
2. **Runtime uses the unified grid.** `place_on_start_grid(slot)` uses the first
   N slots. Free-drive multiplayer and race mode both call it; AI race starts use
   the same grid. When a track has no start grid, fall back to its single spawn
   and then the garage-bay layout.
3. **Track data:**
   - **Skidpad:** bake a start grid from the existing garage-bay formula
     (`BAY_SPACING 8`, 5 per row) anchored at its spawn, so today's positions are
     unchanged. It remains free-drive-only (no race layout).
   - **Loop Spline:** move its existing 10-slot AI grid into `start_grid`.
   - **Drift:** add a start grid from the visible painted markers (6 slots,
     pole-first) and author `RaceData` from the road-mesh centerline (closed,
     start/finish at the painted line, four equal sectors). The track becomes
     race-ready for AI and multiplayer.
4. **Source format.** The track `.json` carries a top-level `start_grid`; the
   `race` block no longer has a grid. The track-ed exporter and the track-pack /
   asset-compiler readers/writers follow the new shape.
5. **No net-protocol or SAB change.** The grid is local asset data; the relay and
   rubber snapshot are unchanged.

## Consequences

### Positive

- Free-drive multiplayer starts on the track, with the same positions as a race.
- One source of truth for the start grid; no per-mode duplication.
- The Drift course becomes raceable on its visible grid.
- Skidpad keeps its current positions.

### Negative / risks

- Breaking asset-schema change; every pack must be re-baked and old packs are
  rejected.
- Track-ed, the asset compiler, track-pack, the worker, the renderer, and the web
  all change together.
- The Drift RaceData is derived from mesh geometry; the centerline needs a sanity
  check and its half-width is a median estimate.

## Alternatives considered

- **Keep `RaceData.grid` and add `TrackMetadata.start_grid`.** Rejected: two
  sources of truth.
- **Per-track hard-coded spawns in the web.** Rejected: not unified and not
  reusable by the worker/AI.
- **Author the Drift layout in track-ed instead of deriving it.** Deferred: the
  product chose mesh derivation for this batch.
- **Make the Skidpad raceable.** Not requested; it has no closed race layout.

## Follow-up

- Update the compiler, track-pack, track-ed exporter, worker, renderer, and web.
- Re-bake Skidpad, Loop Spline, Race Loop (test-only), and Drift.
- Update docs and the launcher race-ready list; full gate and preview.
