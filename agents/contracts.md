# Contract registry

Contracts are shared interfaces. The architect owns canonical sources and
their mirrors. Workers read contracts and never edit them.

| Contract | Canonical | Mirror | Consumers | Owner |
|---|---|---|---|---|
| SAB ABI v2 | `crates/sim-types/src/abi.rs` | `web/src/types/asset-layout.ts` | `sim-worker`, `web/src/sim/sab.ts`, `web/src/input` | architect |
| Asset schema v3 / pack format (optional Race chunk) | `crates/sim-types/src/asset.rs`, `crates/sim-types/src/race.rs` | `web/src/assets/types.ts`, `web/src/contracts/**` | `sim-asset`, `asset-compiler`, `track-pack`, `track-pack-wasm`, `sim-render`, `web/src/assets` | architect |
| Race state view | `crates/sim-types/src/race.rs` (`RaceState`) | `web/src/contracts/race-state.ts` | `sim-core`, `sim-render`, `web/src/ui` | architect |
| Car tuning | `crates/sim-types/src/setup.rs` | `lapster/setup@1` schema tag in `web/src/ui/car-setup.ts` | `asset-compiler`, `sim-worker`, `sim-render`, `web/src/ui` | architect |
| Net protocol | `crates/relay-server/src/protocol.rs` | `web/src/net/protocol.ts` | `relay-server`, `web/src/net` | architect |
| Core public API | `crates/sim-core/src/lib.rs` re-exports | — | `sim-worker`, `asset-compiler` tests | physics |

The optional Race chunk carries `RaceData` with its own `version` (now 2; the
grid moved out). `TrackMetadata.start_grid` is the single pole-first start grid
used by free drive and race. `SCHEMA_VERSION` is 4; packs from the previous
schema must be re-baked. See ADR-0011 and ADR-0032.

`AssetManifest.category` is an additive optional JSON field carrying
`CarCategory` (`road` | `gp67` | `drift`). It is set on car assets and omitted
on tracks and legacy car packs. Because the manifest is JSON and the field is
optional, `SCHEMA_VERSION` remains 3 and old packs stay readable. See ADR-0022
and ADR-0028.

`AssetManifest.differential` is an additive optional JSON field carrying a
generic differential lock (`0.0` open, intermediate LSD, `1.0` welded). It is
set on car packs baked with a setup and omitted otherwise; old packs default to
open. `CarTuning.drivetrain.differential` carries the same value in the setup
JSON (`lapster/setup@1`, additive optional field with `serde(default)`). This is
a generic car setup, not drift-specific physics. See ADR-0029.

`CarTuning.chassis.mass` is an additive optional field in the setup JSON
(`lapster/setup@1`, `serde(default)`). When present it sets the vehicle mass in
kilograms during a setup apply; legacy setups omit it and keep the pack's
physics mass. The canonical source is `crates/sim-types/src/setup.rs`; the
setup dialog mirror is `web/src/ui/car-setup.ts`.

`AssetManifest.calibration` is an additive optional JSON field carrying per-car
visual overrides (`CarCalibration`: optional `cockpit_camera`,
`bonnet_camera`, `dash`, `collision_box`, and `steering_wheel` values). It is
omitted when absent, so legacy packs keep existing heuristic defaults and
`SCHEMA_VERSION` does not change. Explicit calibration wins over cockpit/bonnet
shot, dial, collision-box, and steering-wheel fallbacks; a calibrated collision
box is the effective box with no extra skin. `steering_wheel` carries car-local
`position`, `rotation_deg` (XYZ euler degrees, Rz*Ry*Rx), and uniform `scale`
(default 1.0) for the shared wheel mesh embedded in every car pack; its plane
is local XY, facing +Z, and steering spins about model-local Z. The canonical
source is `crates/sim-types/src/asset.rs`; the mirror is
`web/src/assets/types.ts`. The dev-only Car Calibration tool exports the same
JSON and `bake-glb --calibration <file>` folds it into the pack and
`source_hash`. See ADR-0033 and ADR-0034.

Authored tree placements (ADR-0035) are an internal track-ed/track-pack/sim-render
convention encoded in the existing `TrackVisual` buffers: `track.json` may carry
an optional `trees` array, and `track-pack` appends a synthetic
`tree_placements` mesh (3 duplicate vertices per tree: position = base,
normal = `[width_m, height_m, variant]`, uv = `[yaw_rad, 0]`, degenerate
indices). Packs without it are unchanged; `SCHEMA_VERSION` stays 4.

## Rules

1. Only the architect edits canonical contracts and mirrors.
2. Exception: the isolated spike agent may edit contracts and mirrors in a
   `spike/<name>` worktree to test feasibility. Those edits are never pushed
   or merged; promotion goes through the strict workflow.
3. A worker that needs a contract change returns `BLOCKED` with
   `contract_change`.
4. Update the canonical source first, then every mirror, in the same change.
5. Bump the relevant version when the ABI or schema changes:
   - `SAB_LAYOUT_VERSION` in `crates/sim-types/src/abi.rs` and
     `web/src/types/asset-layout.ts`.
   - `SCHEMA_VERSION` in `crates/sim-types/src/asset.rs`.
   - `SETUP_SCHEMA` in `web/src/ui/car-setup.ts` when the setup JSON shape
     changes.
   Exception: an additive, optional chunk with its own internal version may
   keep `SCHEMA_VERSION` when all existing packs remain valid. Record the
   exception and compatibility impact in an ADR.
6. Run the workspace gate after a contract change.
7. A breaking contract change requires an ADR in `docs/adr/`. Reference it in
   the contract registry or PR.

## Mirror sync

The following pairs must stay identical in structure and field offsets:

- `crates/sim-types/src/abi.rs` ↔ `web/src/types/asset-layout.ts`
- `crates/relay-server/src/protocol.rs` ↔ `web/src/net/protocol.ts`
- `crates/sim-types/src/asset.rs` ↔ `web/src/assets/types.ts`

The following pair must stay identical in field names and structure:

- `crates/sim-types/src/race.rs` ↔ `web/src/contracts/race.ts`
- `crates/sim-types/src/race.rs` (`RaceState`) ↔
  `web/src/contracts/race-state.ts`

If a mirror drifts, stop and fix it before delegating.

## Contract roots and mirrors

Contract ownership is directory-based, not file-by-file:

- Rust canonical contracts live under `crates/sim-types/**`. Protocol modules
  use `crates/relay-server/src/protocol*`.
- New TypeScript contract mirrors live under `web/src/contracts/**`.
- Grandfathered mirrors remain at `web/src/assets/types.ts`,
  `web/src/types/asset-layout*`, and `web/src/net/protocol*`.
- The architect adapter allows these roots by pattern. Adding a contract file
  under an existing root does not require an agent-config change or a server
  restart.
- Worker adapters deny the TS contract roots, and workers still never edit
  canonical contracts or mirrors.

See ADR-0012.
