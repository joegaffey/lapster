# 0024. VR PWA and Drive integration

- Status: Accepted
- Date: 2026-11-28
- Accepted: 2026-12-01
- Verified: 2026-12-04 (Drive flat/XR entry on S25 and desktop WMR/PCVR; PWA
  and Store packaging remain deferred T4 work)
- Released: 2026-12-04 (`9e57c0b`, PR #94)
- Deciders: architect, product owner (technical)
- Related: `docs/spikes/vr-study.md`, `docs/adr/0023-vr-webxr-rendering-path.md`,
  `web/xr-lab/`, `web/drive/`, `web/manifest.webmanifest`, `docs/art-style.md` §8
  and §10

## Context

The product owner wants the VR slice to be a mode of the existing Drive page, not a
separate VR product: the same page should serve single-player first and remain the
page used for multiplayer. There is no separate VR UI in the first slice; UI comes
later and must not become a parallel DOM/canvas layer in XR. Controls are a
wheel/pedals plus other supported inputs (Gamepad/WebHID where available). The
experience is seated with 6DoF and no extra comfort constraints yet. Distribution
starts as a PWA; conversion to production (including Store packaging) happens only
if the study succeeds.

The current Drive page already owns car/track selection, the physics worker/SAB
client, race direction, results, and the multiplayer relay path. The current PWA
manifest is shared by all pages (`display: standalone`, `orientation: any`), and the
service worker sets cross-origin isolation headers on navigation. Quest PWA rules
differ from desktop Chrome:

- An installed immersive PWA should call `requestSession` after load; the
  app-icon tap is the user activation. Meta documents gating this on
  `getDigitalGoodsService` so it only runs in the installed PWA; a flat browser tab
  keeps an Enter VR button.
- WebXR requires HTTPS (secure context).
- Quest Browser does not support `display: fullscreen` for PWA installability; Meta
  requires `display` to be `standalone` or `minimal-ui` and does not support other
  values (<https://developers.meta.com/vr/documentation/web/pwa-gs/>); use
  `standalone`.
- Background execution, push, and storage are constrained/experimental on Quest;
  the experience must not depend on them.
- Store distribution uses Bubblewrap/Trusted Web Activity; the manifest and app mode
  (`2D` vs `immersive`) are packaging decisions.

## Decision

Accepted. The Drive integration landed in T3e; PWA auto-entry and Store
packaging remain future work.

1. **One Drive page.** XR is a presentation mode of `web/drive/`, not a new route.
   The same car/track/race state, `PhysicsClient`, `RaceDirector`, and net client
   are used. An XR presenter consumes the same race/render state; it does not own
   gameplay.
2. **No separate VR UI.** In the first slice, the existing DOM HUD is flat-only.
   Inside XR, cockpit/telemetry must be 3D geometry (gauges, needles) or nothing;
   no flat DOM or canvas overlay in XR. A world-space 3D quad whose texture is
   sourced from a canvas is permitted (for example the race-over panel); a 2D
   screen overlay is not. The T1 `xr-lab` panel is a debug tool, not product UI.
   A steering wheel is expected soon as cockpit geometry, not as a 2D control.
3. **Input abstraction.** Gamepad API is the portable path for wheel/pedals and
   other controllers; `XRInputSource.gamepad` covers XR controller buttons/axes.
   WebHID is progressive enhancement for force feedback only, and only if T3
   verifies it on Quest Browser. Map all of these into the existing input layer so
   the flat Drive page and XR share bindings.
4. **PWA target (deferred).** The eventual Drive entry should have a manifest
   whose `start_url` is the Drive page (or the launcher that immediately routes
   there), `display: standalone` (Quest does not support `fullscreen`),
   `orientation: landscape`, icons, and a service worker. Keep an Enter VR button
   in a flat tab. In an installed immersive PWA, auto-enter `requestSession`
   after load, gated on `getDigitalGoodsService`. HTTPS is required. Do not
   depend on background execution, push, or large background storage. This item
   is not part of the accepted Drive integration; it remains T4 work.
5. **Single-player first, multiplayer-compatible.** Ship single-player first, but
   keep the existing net/relay path and race director untouched. Multiplayer uses
   the same Drive page and XR presenter. Do not create an XR-only net path.
6. **Performance target.** The no-flags target is the WebGL2 XR path at the
   device's measured capability (72/90 Hz where supported). WebGPU-XR remains
   research until it ships unflagged. Use `supportedFrameRates` /
   `updateTargetFrameRate`, fixed foveation, and per-eye budgets. Do not claim
   90 Hz until measured on the target device.

## Consequences

### Positive

- No Drive/VR fork; multiplayer and single-player share one page and one state
  model.
- The DOM HUD can be retired from XR without inventing a parallel 2D VR UI.
- The PWA path is possible today; Store packaging can be deferred until the study
  succeeds.
- Input mapping stays in one place.

### Negative / risks

- A real VR cockpit (wheel, dash, gauges) is 3D work, not a CSS change.
- The DOM HUD is invisible in XR; testers need a mirror or remote debugging for the
  debug panel.
- PWA user-activation, manifest, and Store app-mode details differ between desktop
  Chrome and Quest Browser.
- WebHID/force feedback on Quest is unverified; force feedback may be unavailable.
- Landscape is right for a cockpit, but the shared manifest currently says
  `orientation: any`; changing it affects other pages unless the Drive entry gets
  its own manifest.
- Multiplayer in XR inherits the relay and clock behavior; it must be measured, not
  assumed.

## Alternatives considered

- **Separate `web/xr/` product page.** Rejected: forks the Drive page and risks
  splitting single-player/multiplayer behavior.
- **Separate VR UI/DOM overlay.** Rejected: the product owner explicitly does not
  want a separate VR UI; art-style already forbids canvas overlays in XR.
- **XR-only multiplayer path.** Rejected: architecting multiplayer out is a
  non-goal.
- **Native app first.** Rejected for the exploratory study; PWA first.

## Follow-up

- T3: landed. A single `DriveViewer` owns flat and external XR presentation; the
  page enters/exits VR without a separate route or DOM overlay.
- The real Mazda + spline scene passed on S25 Android Chrome (3DoF, smooth) and
  desktop WMR/PCVR (6DoF, stereo, ~90 fps). Quest-class fixed foveation,
  target-rate, and memory remain deferred under TD-0029.
- T4: install as a PWA, verify auto-enter in the installed immersive app, and
  verify single-player and multiplayer on the same page.
- Add the Drive-specific manifest/orientation change through the architect-owned
  build path.
- Record cockpit/UI debt and any input gaps in `docs/tech-debt.md`.
