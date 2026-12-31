# Lapster

A web-native vehicle simulation engine written in Rust and WebAssembly: a custom
500 Hz vehicle model, deterministic asset packs, wgpu rendering, audio, and a
small set of browser demos. It is an early vertical slice, not a finished game.

- Live demo: **https://joegaffey.com/lapster/**
- Development preview: **https://joegaffey.com/lapster-dev/**

## Demos

- **Drive** — the simulator: keyboard, touch, or WebHID wheel; chase, bonnet,
  cockpit, and isometric cameras; AI races, tuning, and assists. WebGPU with a
  WebGL2 fallback, installable PWA, and WebXR.
- **Garage** — the car catalog and paint selection; the selected car and track
  carry into Drive.
- **Track viewer** — inspect a track's render, spawn, bounds, and collision
  surfaces with orbit/pan/zoom.
- **Track editor** — track-ed, the venue editor, plus **Import track-ed** for
  existing `track.glb` + `track.json` pairs; both compile and open Test drive.
- **Multiplayer** — relay-only rooms for up to four players on one car and track.
  Free-drive by default on the track start grid, or ready up for a race with a
  5 s countdown and shared standings/results (ADR-0031/ADR-0032). Physics stays
  local; remote cars are collidable kinematic proxies, so both drivers feel
  contact without server authority (ADR-0030). See
  [`docs/multiplayer.md`](docs/multiplayer.md).
- **Style spike** — the painterly-toon grass and foliage validation page.

Append `?dev=1` to Drive for the developer drawer (physics, audio, rendering,
and car tuning).

## Highlights

- 500 Hz custom vehicle dynamics: load transfer, Pacejka tyres, suspension,
  engine/gearbox/brakes, ABS/TC/ESC, and co-simulated contact.
- Rust/Wasm physics worker over a versioned SharedArrayBuffer mailbox, with a
  main-thread `?physics=main` fallback.
- wgpu 30 renderer with WebGPU and WebGL2 paths, baked/hybrid/dynamic shadows,
  and a painterly-toon art direction ([`docs/art-style.md`](docs/art-style.md)).
- Versioned asset packs with rkyv chunks and SHA-256 verification, an offline
  compiler/validator, and Speed Dreams import
  ([`docs/speed-dreams-pipeline.md`](docs/speed-dreams-pipeline.md)).
- Engine_Sim AudioWorklet audio and WebHID wheel/FFB support
  ([`docs/audio.md`](docs/audio.md)).
- Relay-only multiplayer with local physics and local car contact (ADR-0030).

## Controls

| Input | Action |
| --- | --- |
| `W` / `↑` | Throttle; brakes while reversing |
| `S` / `↓` | Brake; release and press again at rest to engage reverse |
| `A` / `D` or `←` / `→` | Steer |
| `C` | Cycle chase / bonnet / cockpit / isometric camera |
| `Space` | Handbrake (rear wheels only) |
| `R` | Reset |

Toolbar actions: **Reset**, **Camera**, **Audio**, **Tuning**, and **Settings**.
Touch devices get on-screen steering, throttle, and brake.

## Build and run

Prerequisites: stable Rust, the `wasm32-unknown-unknown` target,
`wasm-bindgen` 0.2.129, Node 24+, and Python 3. Rebuilding the Speed Dreams car
also needs Assimp 5.3.x and `tools/speed-dreams/`; see its docs.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked

cd web
npm ci
npm run build:viewer
cd ..

python3 -m http.server 8123 --bind 127.0.0.1
```

Open `http://127.0.0.1:8123/`. The viewer build downloads Binaryen to
`web/.cache` on first use.

For a LAN-accessible Vite dev preview (live TypeScript modules, repo-root
static files and fixtures), run once after dependency changes and then start
the dev server:

```bash
npm --prefix web ci
npm --prefix web run dev
```

Open `http://<host>:3004/` (Vite prints the Network URL). `web/vite.config.ts`
is dev-only: it binds `0.0.0.0:3004` (`strictPort`), serves viewer `main.ts`
and `physics-worker.ts` directly, and uses a no-cache self-unregistering
service-worker stub. Production and Pages still use `build:viewer` /
`build-pages.sh`.

For multiplayer, build the Pages site and run the relay on one origin:

```bash
cd web
npm run build:viewer
bash scripts/build-pages.sh
npm run serve:multiplayer
```

Open the printed URL (`http://127.0.0.1:3000/web/multiplayer/` by default). See
[`docs/multiplayer.md`](docs/multiplayer.md) for the relay, contact, and
Codespace/mobile notes.

## Test

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p sim-types -p sim-asset -p sim-core -p sim-render -p sim-worker \
  --target wasm32-unknown-unknown

npm --prefix web test
npm --prefix web run test:viewer
npm --prefix web run bench:physics
```

`test:viewer` builds the Wasm and runs Playwright in Chromium. Set
`PLAYWRIGHT_WORKERS=2` to parallelise, or pass a spec path to run only part of
the suite. `bench:physics` is the opt-in main-thread vs worker benchmark.

## Workspace

```text
crates/
  sim-types/       shared ABI, SAB layout, asset schema
  sim-asset/       runtime pack validation and typed archive access
  asset-compiler/  offline bake/inspect/validate CLI
  sim-core/        vehicle dynamics and collision
  sim-worker/      Rust/Wasm physics worker entry
  sim-render/      wgpu renderer and Wasm viewers
web/               TypeScript glue, viewers, build scripts, tests
tools/speed-dreams/ offline Speed Dreams car conversion
fixtures/          synthetic cars/tracks plus baked packs
```

The vehicle model is intentionally first-party; general-purpose physics engines
are not used as the vehicle model (see [`SPEC.md`](SPEC.md)).

## Documentation

- [`PROGRESS.md`](PROGRESS.md) — current state and resume checklist
- [`SPEC.md`](SPEC.md) and [`PLAN.md`](PLAN.md) — specification and plan
- [`docs/adr/`](docs/adr/) — architecture decisions
- [`docs/multiplayer.md`](docs/multiplayer.md) — relay multiplayer and contact
- [`docs/audio.md`](docs/audio.md), [`docs/art-style.md`](docs/art-style.md),
  [`docs/speed-dreams-pipeline.md`](docs/speed-dreams-pipeline.md)

## Credits

- **Mazda RX-7** by IvOfficial, CC BY 3.0, via Poly Pizza.
- **Drift Tracks** by The-Third-Dimension, CC BY 4.0, via Sketchfab.
- **Deckard Conejo RR** from Speed Dreams, Free Art License 1.3.
- **Engine_Sim** by Yigit Salih Emecen, MIT, powers Drive engine audio.
- **Stylized Components** by Christian Ortiz, MIT, reference for the grass shader.

Skidpad 0.5's source archive has no license metadata; replace it or confirm
rights before a public or commercial release. See
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for full attribution.

## License

Licensed under either of:

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this project by you shall be dual licensed as above, without any
additional terms or conditions.
