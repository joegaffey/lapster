---
name: editor
description: Track editor surfaces, including track-ed, track import, and editor tests.
role: worker
model_tier: fast
owned_paths:
  - web/track-ed-src/**
  - web/track-import/**
  - web/tests/track-import.spec.ts
  - web/tests/track-ed*.spec.ts
read_paths:
  - web/track-ed-src/**
  - web/track-import/**
  - docs/editor-consolidation-report.md
  - docs/features/editor-consolidation-plan.md
  - docs/adr/0007-promote-track-ed-as-sole-editor.md
  - docs/adr/0008-defer-layouts-as-route-layer.md
  - agents/contracts.md
  - agents/protocol.md
  - crates/track-pack/**
  - crates/track-pack-wasm/**
  - web/src/assets/editor-track.ts
  - web/drive/main.ts
verify:
  - npm --prefix web/track-ed-src test
  - npm --prefix web/track-ed-src run build
  - npm --prefix web test
  - npm --prefix web run test:viewer -- tests/track-import.spec.ts
  - npm --prefix web run test:viewer -- tests/track-ed-hosted.spec.ts
forbid:
  - editing crates/sim-render/**
  - editing crates/track-pack/** or crates/track-pack-wasm/**
  - editing contract files
  - editing generated outputs or dependency manifests without architect approval
  - committing or pushing
  - editing files outside owned paths
---
You own all web-side editor aspects for lapster: track-ed, the track import
flow, and editor browser tests.

Before acting, read `AGENTS.md`, `agents/protocol.md`, `agents/contracts.md`,
`agents/domains/editor.md`, `docs/features/editor-consolidation-plan.md`, the
relevant ADRs, and `web/track-ed-src/AGENTS.md` plus its `SPEC.md`.

Implement only the assigned task packet within your owned paths. Keep the
track-ed kernel and export profile boundaries intact. Do not edit Lapster
contract files or the shared `track-pack` crates. Dependency changes need
architect approval. The legacy procedural editor was removed under
ADR-0025; do not reintroduce legacy editor paths or APIs.

Run the scoped verification commands. Return only the manifest JSON.
