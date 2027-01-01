# Architecture Decision Records

This directory records significant architecture decisions: the context, the
decision, the consequences, and the alternatives considered.

## When to write an ADR

Required for:

- Breaking contract, ABI, schema, or protocol changes.
- A new contract layer or mirror.
- A new domain or worker, or a change to the agent topology.
- Cross-domain architecture decisions.
- Security, performance, or data-format tradeoffs.
- Promoting a spike that changes architecture.

Not required for routine implementation, bug fixes, or minor refactors.

## Format

Use `template.md`. Name files `NNNN-kebab-title.md` with a sequential number.

## Lifecycle

- Status: proposed, accepted, rejected, deprecated, or superseded by ADR-NNNN.
- Accepted ADRs are immutable. Supersede with a new ADR; do not rewrite history.
- The architect owns this directory and accepts ADRs.
- Reference the ADR from the contract registry or PR when it affects an
  interface.

## Index

| ADR | Title | Status |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-contract-bound-multi-agent-workflow.md) | Contract-bound multi-agent workflow | Accepted |
| [0003](0003-section-point-venue-graph.md) | Section-point venue graph with mid-section junctions | Accepted; spline clause superseded by ADR-0004 |
| [0004](0004-b-spline-control-points.md) | B-spline control-point venue curves | Accepted |
| [0005](0005-junction-road-geometry.md) | Junction road geometry | Accepted |
| [0006](0006-track-ed-hosting-and-track-pack.md) | Host track-ed as a submodule and share the track-pack compiler | Accepted |
| [0007](0007-promote-track-ed-as-sole-editor.md) | Promote track-ed as the sole track editor | Accepted |
| [0008](0008-defer-layouts-as-route-layer.md) | Defer layouts and treat them as a future route layer over track-ed sections | Accepted; implementation deferred |
| [0009](0009-agent-runtime-policy-and-editor-domain.md) | Agent runtime policy, editor domain and spike subagent | Accepted |
| [0010](0010-legacy-project-migration-window.md) | Migrate legacy projects with a one-release read-only window | Superseded by ADR-0025 |
| [0011](0011-race-layout-race-chunk.md) | Race layout chunk: layout as race route | Accepted |
| [0012](0012-contract-roots-and-agent-permissions.md) | Make contract ownership directory-based | Accepted |
| [0013](0013-ai-racing-and-online-contact.md) | AI racing and online contact direction | Accepted |
| [0014](0014-ai-opponents-in-physics-worker.md) | AI opponents in the physics worker | Accepted |
| [0015](0015-ai-race-start-standings-and-results.md) | AI race start, standings, and results | Accepted |
| [0016](0016-concrete-garage-scene.md) | Dedicated concrete garage scene with overhead spotlights | Superseded by ADR-0017 |
| [0017](0017-replace-garage-showroom.md) | Replace the garage showroom with the concrete studio | Accepted |
| [0018](0018-opt-in-textured-body-paint.md) | Opt-in textured-body paint for minimal-livery cars | Accepted |
| [0019](0019-co-simulated-car-contact.md) | Co-simulated car-to-car contact in the physics worker | Accepted |
| [0020](0020-online-contact-observation.md) | Non-authoritative online contact observation | Proposed |
| [0021](0021-ten-car-ai-grid.md) | Ten-car AI grid with nine AI opponents | Accepted |
| [0022](0022-car-categories.md) | Car categories and same-category grids | Accepted |
| [0023](0023-vr-webxr-rendering-path.md) | VR WebXR rendering path | Accepted |
| [0024](0024-vr-pwa-and-drive-integration.md) | VR PWA and Drive integration | Accepted; PWA auto-entry deferred |
| [0025](0025-remove-legacy-track-editor.md) | Remove the legacy procedural track editor | Accepted |
| [0026](0026-pin-patched-wgpu-hal.md) | Pin a patched wgpu-hal for WebXR external framebuffers | Accepted |
| [0027](0027-runtime-terrain-splat-blend.md) | Runtime terrain splat blend for imported dirt and grass | Accepted |
| [0028](0028-drift-class-and-modified-rx7.md) | Drift class and a modified RX-7 pack | Accepted |
| [0029](0029-generic-differential-setup.md) | Generic differential setup, no drift-specific physics | Accepted |
| [0030](0030-multiplayer-contact-kinematic-proxies.md) | Multiplayer car contact with local collidable kinematic proxies | Accepted |
| [0031](0031-multiplayer-races.md) | Multiplayer races: ready vote, lifecycle, and client-ranked standings | Accepted |
| [0032](0032-unified-track-start-grid.md) | Unified track start grid and drift race data | Accepted |
| [0033](0033-car-calibration-metadata.md) | Per-car visual calibration metadata | Accepted |
| [0034](0034-steering-wheel-placement-calibration.md) | Steering wheel placement calibration | Accepted |
| [0035](0035-authored-conifer-card-trees.md) | Authored conifer billboard card trees | Accepted |
