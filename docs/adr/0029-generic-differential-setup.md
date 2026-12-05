# 0029. Generic differential setup, no drift-specific physics

- Status: accepted
- Date: 2026-12-04
- Deciders: architect, @joegaffey
- Related: ADR-0022, ADR-0028, `agents/contracts.md`

## Context

The drift car handling was initially helped by physics changes: a lower global
steering speed falloff and a fixed-ratio steering mode. The product owner has
clarified that the Drift car must not have special physics. Drift behaviour
should come from the **car setup** (chassis, suspension, engine, gearing,
steering, differential) and **tyre compounds** (Pacejka coefficients), not from
car/category-specific code.

A differential is a legitimate car setup. A welded/spool differential is fully
locked; an LSD allows some wheel-speed difference and is tunable. For this
simulation both can use one effective lock value: `0.0` open, intermediate =
LSD, `1.0` welded. A separate "type" enum is not required for the physics and
can be added later if the setup UI needs stricter semantics.

## Decision

1. **Add a generic differential lock to car tuning.**
   - `CarTuning.drivetrain.differential: f32`, clamped `0.0..=1.0`, serde
     default `0.0` (open).
   - Mirror it in the `lapster/setup@1` car setup fields. The field is additive
     and optional, so the schema tag stays `@1`; old setups decode as open.
   - The garage/drive setup dialog exposes a "Differential lock" slider
     (0 open, 1 welded); intermediate values are LSD behaviour.

2. **Carry the base differential in the pack manifest.**
   - `AssetManifest.differential: Option<f32>` is additive optional JSON
     metadata. It is omitted when absent, so old packs default to open and
     `SCHEMA_VERSION` stays 3. The GLB car bake writes it from the supplied
     `CarTuning`.
   - It is a pack hint for the initial vehicle setup; runtime setup changes win.

3. **Physics is generic and category-blind.**
   - `Vehicle` stores the lock value and blends driven-wheel angular velocities
     toward their driven average by that value after each step. No code checks
     the Drift category, car id, or pack.
   - The player and AI read their own pack's differential hint. A runtime setup
     applies through the normal `CarTuning` path.

4. **The Drift pack sets the differential to `1.0` (welded).**
   - Its steering lock, tyre coefficients, suspension, engine and gearing are
     also setup/tyre values in `fixtures/cars/mazda-rx7/drift-setup.json`.
   - The Drift category remains catalog/assist-defaults only; it does not
     select physics.

5. **Remove the global steering falloff tweak.**
   - `PhysicsTuning::steering_speed_falloff` returns to its original `0.09`.
   - Direct wheel steering remains an input mode available to every car; it is
     not drift physics.

## Consequences

### Positive

- No drift-specific physics branches to maintain.
- Any car can expose an LSD setting; welded is simply the fully locked end.
- Old packs and setup payloads remain readable.
- A locked diff improves both the drift car's ability to hold a slide and
  ordinary traction without changing the tyre model.

### Negative / risks

- The single lock value does not distinguish a clutch-type LSD from a viscous
  LSD or a spool; it is an effective lock, not a differential model with
  preload/ramps.
- A welded diff is represented by `1.0`; the setup UI labels this clearly but the
  JSON does not carry a separate type.
- The base differential is duplicated in the manifest and the setup; they must
  stay consistent when a pack is baked.

## Alternatives considered

- **Drift-specific physics or a drift mode.** Rejected: the product owner wants
  setup and tyres, not special physics.
- **Explicit `Open | Lsd | Welded` enum now.** Deferred: the physics only needs
  an effective lock; an enum can be added as additive setup metadata later.
- **Put the differential in the archived physics chunk.** Rejected for now:
  adding a field to the archived `DrivetrainSpec` would break existing packs or
  require a schema bump and re-baking every fixture. The manifest JSON hint and
  setup field are additive.

## Follow-up

- If the setup UI needs distinct LSD types, add an optional `differential.kind`
  metadata field while keeping the effective lock for physics.
- Consider preload/ramp-based LSD behaviour if the simple lock proves too coarse.
