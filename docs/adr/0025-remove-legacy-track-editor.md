# 0025. Remove the legacy procedural track editor

- Status: accepted
- Date: 2026-11-30
- Deciders: architect, @joegaffey (product owner)
- Supersedes: ADR-0010
- Related: ADR-0007, `docs/features/editor-consolidation-plan.md`, TD-0007,
  TD-0008, TD-0014

## Context

ADR-0010 kept `/web/track-editor/` reachable for one deprecation window so
users could export browser-local `lapster/track-project@6` projects or
re-author them in track-ed. The window was scheduled to end at the later of the
first production release after ADR-0010 or 30 days after that release, with a
removal review no earlier than 2026-12-20.

track-ed is the sole supported editor (ADR-0007). The legacy page has already
been removed from primary navigation and carries a deprecation/export notice.
The product owner has decided to close the window early: legacy projects that
were not exported are no longer recoverable through the product, and no
`lapster/track-project@6` to `track-ed/project@5` converter will be built.

## Decision

Remove the legacy procedural editor now.

- Delete `/web/track-editor/`, its build entries, its dev menu, and its
  editor-only Playwright specs.
- Delete the legacy editor-only Rust module
  `crates/sim-render/src/track_editor.rs` and the editor-only `TrackViewer`
  wasm APIs.
- Keep the new hosted track-ed editor, `track-pack`/`track-pack-wasm`, and
  shared renderer/viewer utilities.
- Keep imported-track rendering, including the runtime edge-line extraction and
  the hard-tarmac/soft-dirt-grass blend.
- Do not build a legacy project converter. Treat
  `lapster.track-editor.project.v6` browser data as unsupported.
- Make track-ed the only editor path in docs, agent ownership, CI, and Pages.

## Consequences

### Positive

- Removes roughly 7,000 lines of legacy Rust bake code and the remaining legacy
  TypeScript editor, tests, and build/CI surface.
- Eliminates the synchronous legacy editor API and its recursive-use failure
  mode.
- Leaves one authoring path and one editor data contract.

### Negative / risks

- Users who did not export a `lapster/track-project@6` project before this
  change cannot recover it through Lapster. The product owner accepted this
  break.
- The legacy editor's procedural rendering coverage disappears; track-ed and
  imported-track coverage remain.

## Follow-up

1. Remove the legacy page, tests, Rust module, wasm APIs, dev menu, build
   entries, Playwright project, and CI smoke job.
2. Update `AGENTS.md`, the editor/web domain cards, opencode adapters, ADR
   index, tech debt, and progress state.
3. Run the full gate and verify the hosted track-ed page and Test drive on the
   dev preview.
