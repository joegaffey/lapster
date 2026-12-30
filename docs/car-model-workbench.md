# Car Model Workbench

Car Model Workbench is a standalone local browser tool for cleaning, splitting,
mirroring, and versioning car meshes, then exporting GLB files.

Repository: <https://github.com/joegaffey/car-model-workbench>

It is a separate project, not part of the static Lapster Pages build. Lapster
links to it from the landing-page Tools section and keeps only this usage and
handoff documentation.

## Run locally

```bash
git clone https://github.com/joegaffey/car-model-workbench.git
cd car-model-workbench
npm install
npm run dev -- --host 0.0.0.0 --port 3000
```

Open <http://localhost:3000/>. The tool requires its local Vite model-store
plugin: static hosting or `vite preview` cannot provide `/api/*` or version
history.

## Model history and safety

- `.data/` is local-only and gitignored. It stores the version history
  (`state.json`, `versions/`, `selection.json`, `archive/`).
- Back it up by copying the directory; never commit it.
- Check `GET /api/model` before and after edits; another session may have saved a
  new version.
- Full-scene and per-version GLB downloads are read-only and do not change the
  current version.

## Typical workflow

1. Load the current model or upload a car GLB/glTF.
2. Select parts, faces, edges, or vertices.
3. Edit, separate, mirror, join, knife, fill, bridge, or transform geometry.
4. Save a new labelled version when persistence is expected.
5. Download the full scene or a specific version as GLB.

See the repository README and `.agents/skills/vehicle-mesh-cleanup/` for the
detailed workflow, geometry conventions, and validation checks.

## Lapster production handoff

1. Download the full-scene GLB from Car Model Workbench with
   `onlyVisible: false` so hidden parts are included.
2. Put the GLB under `fixtures/cars/<id>/`, with a `setup.json` and README.
3. Bake it with `asset-compiler` into `.sima` (`--scale` if the export is not
   in metres; `--setup` for physics).
4. Register the result in `web/src/ui/car-selection.ts`, `index.html`, audio
   mappings, and tests.

Follow `.agents/skills/import-car/SKILL.md` for the full checklist and the
input data to collect from the user. `.sima` is a runtime artefact, not
editable source.
The editable mesh and its local version history stay in Car Model Workbench,
not in this repository.
