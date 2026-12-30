# 0034. Steering wheel placement calibration

- Status: accepted
- Date: 2026-12-30
- Deciders: architect, @joegaffey
- Related: `crates/sim-types/src/asset.rs`, `web/src/assets/types.ts`,
  `agents/contracts.md`, ADR-0033, `docs/car-calibration.md`

## Context

Cockpit and VR modes have no steering wheel geometry. A shared real-scale
sports steering wheel model (`fixtures/steering-wheels/sport_steering_wheel.glb`)
is available and every car should show it in cockpit and VR views. Each car
interior differs, so the wheel placement is per-car calibration rather than a
global constant, and it must be editable live in the Car Calibration tool along
with cameras, dials, and the collision box.

## Decision

1. **Shared wheel, embedded in every car pack.** The asset compiler embeds the
   shared steering wheel GLB into every car pack it bakes (GLB and Speed Dreams
   paths) as a single vertex-coloured `steering_wheel` visual mesh using the
   `imported_steering_wheel` material. (The source model's only image is an
   `EXT_materials_bump` bump map, which the asset pipeline does not import.)
   Packs stay self-contained; runtime does not load an external GLB. The
   existing optional `CarVisual.steering_wheel` node transform holds the
   fallback placement baked into the pack.

2. **Additive optional `CarCalibration.steering_wheel`.** The field carries
   `SteeringWheelCalibration`:
   - `position: [f32; 3]`: wheel centre in car-local metres;
   - `rotation_deg: [f32; 3]`: car-local orientation in degrees, applied X then
     Y then Z (`Rz * Ry * Rx`);
   - `scale: f32`: uniform scale, defaulting to `1.0` when omitted.

   The manifest JSON uses snake_case, mirrored in
   `web/src/assets/types.ts`. Validation requires finite values and a positive
   scale. `SCHEMA_VERSION` does not change; old packs without the mesh or field
   remain readable and simply have no steering wheel.

3. **Model convention.** The wheel plane is model local XY, thickness along Z,
   with the wheel facing +Z; steering rotation is applied about the model-local
   Z column axis before the placement transform. Placement is car-local.

4. **Runtime.** `sim-render` renders the local car's steering wheel mesh in
   cockpit/interior and XR views, driven by the steering angle, and hides it in
   exterior views. Explicit `calibration.steering_wheel` wins over the baked
   `CarVisual.steering_wheel` fallback; cars without a wheel mesh keep the
   existing behavior.

5. **Workshop and bake.** The Car Calibration tool (the "workshop") exposes
   live steering wheel position, rotation, and scale controls over the preview,
   including the wheel turning with steering input, and exports them inside
   `calibration.json`. `asset-compiler bake-glb --calibration` validates and
   bakes the placement into both `AssetManifest.calibration` and the visual
   fallback, folding the calibration bytes into `source_hash`.

## Consequences

### Positive

- Every car shows a shared steering wheel in cockpit and VR with no per-car
  model duplication work by hand.
- Placement is reproducible, reviewable, and uses one calibration workflow.
- Additive optional contract; legacy packs stay readable with no schema bump.

### Negative / risks

- Car packs grow by the shared wheel mesh (small), and a wheel model change
  requires re-baking all car packs.
- Placement can drift if a car model's interior geometry changes; rerun the
  workshop and re-bake.
- The baked and calibrated placements must stay in sync; calibration overrides,
  so the manifest value is authoritative at runtime.

## Alternatives considered

- **Load a shared GLB at runtime.** Rejected: adds wasm/network GLB loading and
  caching to the renderer; packs are self-contained today.
- **Per-car steering wheel models.** Rejected: one shared sports wheel is
  intended for all cars.
- **Store placement in `CarTuning` / `lapster/setup@1`.** Rejected: placement
  is visual calibration, not physics setup.

## Follow-up

- Calibrate per-car placement in the Car Calibration tool and re-bake car
  fixtures so the checked-in default placements are tuned.
