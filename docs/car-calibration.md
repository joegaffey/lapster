# Car calibration tool

Dedicated in-browser tool for per-car camera, dash, collision-box, and
steering-wheel calibration. It mounts the selected car on the open concrete **Calibration
Bay** pad (`fixtures/tracks/calibration-bay/`, with painted floor bay outlines
and no enclosing walls), opens the calibration drawer automatically, and emits
the JSON baked into the car pack manifest. It is not part of the Drive page or
dev menu.

## Open it

From the launcher (**Tools → Car Calibration**), which opens
`/web/car-calibration/` for the currently selected car. Or open the tool URL
directly:

```text
http://localhost:3001/web/car-calibration/?category=road&car=skort
```

When accessing from another machine on the LAN, replace `localhost` with the
dev server's LAN address (for example `http://192.168.1.32:3001/...`). The
calibration drawer opens automatically on load; the side tab labelled **Car
calibration** reopens it after closing.

## Controls

- **Orbit / turntable**: preview mode `Orbit` is selected when the tool opens.
  Drag anywhere on the 3D view to rotate the car around, scroll to zoom, and
  use **Reset view** to return to the default three-quarter angle. Yaw, pitch,
  distance, and target-height fields are also available in the panel.
- **Car cameras**: preview `chase`, `bonnet`, `cockpit`, or `isometric`; edit
  the car-local `bonnet` and `cockpit` shot (`eye`, `target`, `fov_y`) live.
  Closing the panel restores the previous preview mode when orbit is active.
- **Driving**: the bay is driveable with `W`/`A`/`S`/`D` (or arrow keys),
  `Space` handbrake, and `R` reset; the orbit turntable remains the quickest
  way to inspect all sides.
- **Dash / dials**: per-dial `speed`, `rpm`, and `gear` xyz translations.
- **Collision box**: numeric `half_width`, `half_length`, `center_x`,
  `center_z` plus a top-down XZ pad. Drag the body to move the centre and drag
  an edge/corner handle to resize the half extents; the live 3D collision
  overlay follows. Values are the effective box with no extra skin.
- **Collision overlay display**: **Wireframe** (on by default) toggles the green
  line box; **Semi-transparent box** (off by default) adds a translucent green
  fill (alpha 0.22). Enable either or both, or turn both off to hide the
  physics box while calibrating.
- **Steering wheel**: car-local placement of the shared steering wheel mesh:
  position X/Y/Z in metres, rotation X/Y/Z in degrees (applied X then Y then Z)
  and uniform scale. Edits apply live; invalid or non-positive scale is
  rejected with an inline error. Use the cockpit preview to check the wheel in
  front of the driver.
- **Export**: copy or download `calibration.json` matching the
  `AssetManifest.calibration` contract. `window.__carCalibration` also exposes
  `open()`, `close()`, `isOpen()`, `exportCalibration()`, and
  `collisionDebugEnabled()` for console/testing; the viewer is available as
  `window.__carCalibrationViewer`.

Calibration values apply live to the viewer and the local vehicle in the page.
The collision-debug wireframe is enabled while the drawer is open and restored
on close.

## Persist through a bake

1. Download `calibration.json` from the tool.
2. Save it as `fixtures/cars/<id>/calibration.json`.
3. Pass it to `asset-compiler bake-glb`:

   ```bash
   cargo run -p asset-compiler -- bake-glb fixtures/cars/<id>/<id>.glb \
     fixtures/cars/<id>/<id>.sima --id <id> \
     --setup fixtures/cars/<id>/setup.json --category road \
     --scale <factor> --calibration fixtures/cars/<id>/calibration.json
   ```

4. Update the fixture README rebuild command and source notes, then inspect and
   validate the pack:

   ```bash
   cargo run -p asset-compiler -- inspect fixtures/cars/<id>/<id>.sima
   cargo run -p asset-compiler -- validate fixtures/cars/<id>/<id>.sima
   ```

The calibration JSON is validated before baking (finite values, positive
`fov_y`, positive collision-box half extents, positive steering-wheel scale),
stored in
`AssetManifest.calibration`, and folded into `source_hash` so a calibrated pack
has its own cache identity. Old packs without calibration keep the existing
heuristics and hardcoded fallbacks.

## Contract shape

```json
{
  "cockpit_camera": {
    "eye": [0.0, 1.1, 0.1],
    "target": [0.0, 1.0, -20.0],
    "fov_y": 1.0
  },
  "bonnet_camera": {
    "eye": [0.0, 1.0, -0.4],
    "target": [0.0, 0.9, -20.0],
    "fov_y": 1.0
  },
  "dash": {
    "speed": [0.0, 0.0, 0.0],
    "rpm": [0.0, -0.05, -0.01],
    "gear": [0.0, 0.0, 0.0]
  },
  "collision_box": {
    "half_width": 0.86,
    "half_length": 2.12,
    "center_x": 0.0,
    "center_z": 0.0
  },
  "steering_wheel": {
    "position": [-0.35, 0.88, -0.23],
    "rotation_deg": [-18.0, 0.0, 0.0],
    "scale": 1.0
  }
}
```

Every top-level calibration field is optional. When a pack supplies `dash`,
the legacy hardcoded 67GP RPM fallback is skipped for that car. An existing
`localStorage["lapster.cockpit.v1.<carId>"]` override still takes precedence
over the pack cockpit shot; clear that key to see calibrated pack values.

`steering_wheel` positions the shared `steering_wheel` mesh embedded in every
car pack. `rotation_deg` is XYZ euler degrees applied X then Y then Z
(`Rz * Ry * Rx`); the wheel plane is model local XY, faces +Z, and steering
spins about model-local Z before placement. `scale` defaults to `1.0`. Explicit
calibration wins over the pack's baked fallback placement; the wheel is shown
in cockpit and XR views and hidden in exterior views. See ADR-0034.

See ADR-0033 for the contract decision and fallback rules.
