# Car Model Lab — tool-scoped agent instructions

This is a local browser car-model studio. It is **not** part of the static
Pages build. It runs against a local Vite plugin model store; it cannot be
hosted on static Pages.

## Commands

```bash
npm run dev -- --host 0.0.0.0 --port 3000
npx tsc --noEmit
```

- Local: `http://localhost:3000/`
- LAN: `http://192.168.1.32:3000/`

The dev server is the only supported way to run the viewer because the model
store is a Vite plugin (`server/model-store.ts`). A preview or static host has
no `/api/*` routes.

## Data safety

- `.data/` is local-only and gitignored. It holds the version history
  (`state.json`, `versions/`, `selection.json`, `archive/`). Back it up
  separately (copy the directory); never commit it.
- `GET /api/model` reports the current version. Check it **before** and
  **after** any work: another session or the user may have saved meanwhile.
- Never save a scene version unless the user expects persistence.
- Never delete or replace a version unless explicitly asked. Prefer saving a
  new labelled version over overwriting.
- Full-scene and per-version GLB downloads are read-only. They must not switch
  the current version or save anything.

See `.agents/skills/vehicle-mesh-cleanup/SKILL.md` and its `references/` for the
detailed workflow and geometry rules.

## Modeling conventions

- Preserve part names, transforms, materials, and hidden parts unless the task
  changes them.
- Work in `+X/-X` halves split at the centerline (`x = 0`). Mirror one side to
  the other; keep the centerline seam open unless a cap is explicitly requested.
- Do not add center caps unless asked. An uncapped seam stays open by design.
- Preview destructive geometry operations before committing them.
- Validate triangle counts, world bounds, normals, and seam continuity.
- Dedupe profile boundary vertices by coordinate before building bridges so
  bridge faces do not overlap.

## UI conventions

- Keep controls labelled with `title` and `aria-label`.
- Help text and toasts are part of the UI. Update them when behaviour changes.
- Toasts only for discrete completed actions, not continuous state.
- `?` opens help; `Esc` closes it.
- If the shared checkout has other agents' changes, use a separate feature
  worktree for this tool.

## Production handoff

1. Download the full scene GLB from the viewer (`onlyVisible: false`).
2. Put the GLB under `fixtures/cars/`.
3. Bake it with `asset-compiler` into `.sima`.
4. Register the result in `web/src/ui/car-selection.ts`.

`.sima` is a runtime artefact, not editable source. Static Pages cannot host
this viewer or its version history.
