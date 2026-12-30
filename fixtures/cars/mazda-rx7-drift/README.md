# Mazda RX-7 — Drift Demo Car

## Attribution

- **Title:** Mazda RX-7
- **Creator:** IvOfficial
- **Source:** https://poly.pizza/m/SnIoWlh7S2
- **License:** Creative Commons Attribution 3.0 Unported (CC BY 3.0)
- **License URL:** https://creativecommons.org/licenses/by/3.0/
- **Downloaded:** 2026-10-23

Required credit line:

> Mazda RX-7 by IvOfficial, CC BY 3.0, via Poly Pizza.

CC BY covers copyright only. Mazda and RX-7 are trademarks of their respective owners. The
import removes the source `Logos` mesh; do not imply Mazda affiliation.

## Files

- `calibration.json`: copy of the stock RX-7's per-car `CarCalibration` visual
  overrides exported by the Car Calibration tool and baked into the pack manifest.
- `mazda-rx7-drift.sima`: baked drift pack, derived from
  `fixtures/cars/mazda-rx7/mazda-rx7.glb` (not duplicated) with
  `fixtures/cars/mazda-rx7/drift-setup.json` and this fixture's
  `calibration.json`.

Rebuild the pack:

```bash
cargo run -p asset-compiler -- bake-glb fixtures/cars/mazda-rx7/mazda-rx7.glb fixtures/cars/mazda-rx7-drift/mazda-rx7-drift.sima --id mazda-rx7-drift --setup fixtures/cars/mazda-rx7/drift-setup.json --livery drift --category drift --calibration fixtures/cars/mazda-rx7-drift/calibration.json
```

The rebuild also embeds the shared sports steering wheel mesh (`steering_wheel`), vertex-coloured
from the source materials using the single `imported_steering_wheel` material. It uses the stock
RX-7 calibration: the cockpit and bonnet camera shots, zeroed dial offsets, planar XZ collision
box, and steering wheel placement at `[-0.35, 0.85, -0.15]` m, rotation `[-18, 0, 0]` degrees,
and uniform scale `1.0`. The calibration JSON is baked into `AssetManifest.calibration` and
folded into `source_hash`.

The source GLB has no baked texture atlas, so the no-texture bake merges the body's material
groups into a single `body` mesh. The renderer therefore builds its synthetic cockpit for the
drift pack — dashboard, brake/reverse lights, and the stock dial layout — exactly as it does for
the stock RX-7, rather than treating a separate `body_interior` mesh as the interior.

The drift setup keeps the stock 4.1 final drive, fits a ~360 Nm engine, and uses high-lock drift
steering (`maxAngle` 1.2 rad, the sanitize clamp maximum) so the driver can countersteer a slide.
It also keeps a progressive rear tune — a raised yaw inertia (1450, versus the 1300 stock), rear
anti-roll (10000) matched to the front to shift roll stiffness rearward from the earlier
front-stiff stability tune, and slower rear relaxation (0.38) — so the breakaway builds gradually
instead of snapping, while the drift compound and reduced rear grip let the slip build sooner.

The rear axle uses a dedicated drift compound biased toward lateral grip rather than the stock
rear tyre: lateral `b 8.0 / c 1.6 / d 1.0 / e 0.85`, longitudinal `b 8.0 / c 1.4 / d 0.80 /
e 0.80`, `relaxationLength` 0.38, `peakSlipRatio` 0.12, and `frictionScale` 0.94. The lower
longitudinal peak keeps full throttle from saturating the friction circle and spinning the rear,
while the lateral curve holds a sustained angle. The front tyre keeps its higher longitudinal
peak for steering authority. The setup JSON is folded into the manifest `source_hash`, so the
stock and drift packs are distinct.

`--livery drift` adds a transparent `body_livery` overlay mesh with a generated 1024x512 RGBA
texture: black racing stripes on the top surfaces and a white outlined "DRIFT" wordmark with a
checker strip on the flanks. The overlay is separate from the `body` mesh and restricted to the
painted body faces, leaving trim and lights untouched, so runtime paint and lights remain
underneath and the body colour stays customisable. The livery name is also folded into
`source_hash`.
