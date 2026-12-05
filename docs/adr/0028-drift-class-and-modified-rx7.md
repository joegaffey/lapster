# 0028. Drift class and a modified RX-7 pack

- Status: accepted
- Date: 2026-12-04
- Deciders: architect, @joegaffey
- Related: ADR-0022, `agents/contracts.md`, `fixtures/cars/mazda-rx7/`

## Context

The anti-spin feel reported by the product owner is the stability-control
assist (`crates/sim-core/src/vehicle.rs`), not a gyroscopic term. Rather than
adding a hidden drift mode, the product owner wants a car and setup built for
drifting. The stock Mazda RX-7 is deliberately tuned for rear grip and mild
understeer, so it cannot hold a slide even with the assists off.

## Decision

1. **Add `CarCategory::Drift` as an additive enum variant.**
   - Serde name `drift`. The manifest field stays optional and
     `SCHEMA_VERSION` stays 3, following ADR-0022.
   - Mirror the value in `web/src/assets/types.ts`.

2. **Ship a separate `mazda-rx7-drift` car pack.**
   - Baked from the existing CC BY RX-7 GLB with an explicit `CarTuning`
     override and a distinct manifest id; the stock `mazda-rx7` pack is
     unchanged.
   - The drift tuning lowers rear grip, stiffens the rear axle, raises engine
     torque and steering lock, and shortens the final drive. Exact values live
     in `fixtures/cars/mazda-rx7/drift-setup.json`.

3. **The Drift category defaults traction, stability, and automatic
   gearbox/clutch assists off.**
   - Gameplay assists are stored per category so drift defaults do not leak
     into Road or GP 67. ABS remains on.
   - The player can still re-enable TC, ESC, Auto gears, or Auto clutch for
     Drift.
   - The drift car has no special physics; its handling comes from its setup,
     tyre compound, and differential. See ADR-0029.

4. **Same-category racing still applies.** A Drift grid repeats the available
   drift cars until more packs exist.

## Consequences

### Positive

- A playable drift car with no hidden physics mode and no change to the stock
  RX-7 handling.
- Reuses the existing category, garage, AI-roster, and pack pipeline.

### Negative / risks

- One drift car means repeated AI opponents.
- Per-category assist storage adds surface to `web/src/ui/assists.ts`.
- `steering_speed_falloff` is global; if it caps countersteer, a per-car
  steering falloff follow-up may be needed.

## Alternatives considered

- **Drift mode toggle on the existing car.** Rejected: the product owner wants
  a car/setup, not a mode.
- **Re-tune the stock RX-7.** Rejected: regresses the road car.
- **Setup preset only.** Rejected for the demo because it is per-device and
  cannot be selected as a class.

## Follow-up

- Add more drift packs so a Drift grid can mix models.
- Record whether per-car steering falloff is needed during validation.
