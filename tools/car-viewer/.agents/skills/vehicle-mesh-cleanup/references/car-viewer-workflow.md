# Car Model Lab viewer workflow

Reference for the local viewer in `tools/car-viewer/`. The model store is a
Vite plugin (`server/model-store.ts`); static Pages cannot provide it.

## Run and typecheck

```bash
npm run dev -- --host 0.0.0.0 --port 3000
npx tsc --noEmit
```

- Local: `http://localhost:3000/`
- LAN: `http://192.168.1.32:3000/`

`vite.config.ts` binds the dev and preview servers to `0.0.0.0:3000` with
`strictPort: true`, and installs `modelStorePlugin()`. Without the plugin there
are no `/api/*` routes, so a plain static host cannot run the viewer.

## HTTP API

All routes are served by the Vite middleware. JSON responses are
`{ ok: true, ... }` on success or `{ ok: false, error }` on failure.

| Method + path | Purpose |
|---|---|
| `GET /api/model` | Read the full state: `projectName`, `currentId`, `versions[]`. |
| `POST /api/model?name=<file>` | Upload a new source GLB/glTF; archives the previous state, replaces the version list with this source, sets it current. |
| `POST /api/model/version?label=<label>&name=<file>` | Append a new immutable processed version and make it current. |
| `POST /api/model/current` | Body `{ "id": "<versionId>" }`; switch the current version. |
| `POST /api/model/undo` | Step back to the previous version. |
| `GET /api/model/file/:id` | Stream a version's GLB/glTF bytes (read-only). |
| `GET /api/selection` | Read the last selection JSON, or `null`. |
| `POST /api/selection` | Write selection JSON; must contain an `items` array. |
| `GET /api/events` | Server-Sent Events: `state` messages plus heartbeats. |
| `GET /api/health` | `{ dataDir, versions, currentId }` diagnostics. |

Version IDs look like `v_<epochMillis>_<hex>`. `MAX_VERSIONS` is 200; the store
keeps the last 200 entries.

## `.data/` layout

`.data/` is local-only and gitignored.

```text
.data/
  state.json          # { projectName, currentId, versions[] }
  versions/           # immutable <versionId>.glb / .gltf files
  selection.json      # last selection sent to the agent
  archive/<timestamp>/state.json   # snapshot taken before a source upload
```

`state.json` is written atomically via a `.tmp` rename. Each version record
carries `id`, `name`, `label`, `size`, `createdAt`, `file`.

## Check current version

Do this before and after any work:

```bash
curl -s http://127.0.0.1:3000/api/model
```

Record `currentId` and `versions.length`. If `currentId` changed under you,
another session saved; reload before continuing. A selection snapshot's
`versionId` must match the current version, or it is stale.

## Save vs export vs download

- **Save scene version** (`POST /api/model/version`): exports **all** parts,
  including hidden ones (`onlyVisible: false`), and appends a new version. Only
  do this when persistence is expected.
- **Download GLB** (full scene): client-side `GLTFExporter` with
  `onlyVisible: false`; downloads a file and does **not** change the version.
- **Version GLB download** (`GET /api/model/file/:id`): downloads a specific
  version without switching to it. Read-only.
- **Part export**: exports one part's geometry; does not touch the store.

Never delete or replace a version unless explicitly asked; prefer a new label.

## Browser / Playwright validation

- Load the viewer, perform the edit, and watch the console for errors.
- Assert on the scene: part names, triangle/material counts, world bounds,
  visible/hidden state, and that mirrored halves align.
- Assert on the store via `GET /api/model`: current version unchanged unless a
  save was intended, and no extra versions appeared.
- Dynamic `three/addons/*` imports may warn during load; confirm the model
  still renders rather than treating a warning as a failure.
- HMR or a page reload can clear the selection; re-verify the active part.

## History backup and restore

- Back up: copy `.data/` to a safe location (e.g. `cp -a .data .data.bak`).
  Do not commit it.
- Restore: stop the dev server, replace `.data/` from the backup, restart. The
  store re-reads `state.json` on each request.
- Uploading a new source archives the previous `state.json` under
  `.data/archive/<timestamp>/`, but version files are kept; undo switches
  `currentId` and never deletes files.
