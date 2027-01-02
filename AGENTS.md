# lapster — multi-agent development

This repository uses a contract-bound multi-agent workflow. Read this file,
then the canonical layer under `agents/`.

## Read order

1. `agents/contracts.md` — canonical contracts and mirrors.
2. `agents/protocol.md` — task packet, manifest, lifecycle.
3. Your role card:
   - Architect: `agents/architect.md`
   - Worker: `agents/domains/<domain>.md`

Per-role read matrix: `agents/README.md`.

## Topology

```text
human (technical product manager / product owner)
  -> architect (primary)
    -> contracts (architect-owned)
      -> physics | render | assets | multiplayer | web | editor (short-lived workers)
    -> reviewer (optional, read-only subagent)
    -> spike (optional, architect-dispatched subagent, no push)
```

- **Human** is the technical product manager / product owner. They own product
  intent, priorities, acceptance, scope, risk and release approval. The
  architect proposes technical options; the human decides product questions.
- **Architect** owns contracts, mirrors, docs, workspace/build/CI config, and
  delegation. It does not edit domain implementation.
- **Workers** are short-lived: one task, one session, then terminated. They
  read contracts, never edit them, and return a manifest only.

## Contract registry

| Contract | Canonical | Mirror | Owner |
|---|---|---|---|
| SAB ABI v2 | `crates/sim-types/src/abi.rs` | `web/src/types/asset-layout.ts` | architect |
| Asset schema v3 / pack format (optional Race chunk) | `crates/sim-types/src/asset.rs`, `crates/sim-types/src/race.rs` | `web/src/assets/types.ts`, `web/src/contracts/**` | architect |
| Race state view | `crates/sim-types/src/race.rs` (`RaceState`) | `web/src/contracts/race-state.ts` | architect |
| Car tuning | `crates/sim-types/src/setup.rs` | `lapster/setup@1` schema tag in `web/src/ui/car-setup.ts` | architect |
| Net protocol | `crates/relay-server/src/protocol.rs` | `web/src/net/protocol.ts` | architect |
| Core public API | `crates/sim-core/src/lib.rs` re-exports | — | physics |

Full detail: `agents/contracts.md`.

## Domains

| Worker | Owned paths | Verify |
|---|---|---|
| `physics` | `crates/sim-core/**`, `crates/sim-worker/**` | `cargo test -p sim-core -p sim-worker`, clippy, wasm check |
| `render` | `crates/sim-render/**` | `cargo test -p sim-render`, clippy, wasm check |
| `assets` | `crates/sim-asset/**`, `crates/asset-compiler/**`, `crates/track-pack/**`, `crates/track-pack-wasm/**`, `tools/speed-dreams/**`, `fixtures/**` | `cargo test -p sim-asset -p asset-compiler -p track-pack`, clippy |
| `multiplayer` | `crates/relay-server/**` except `protocol.rs` | `cargo test -p relay-server`, clippy |
| `web` | `web/**` except editor-owned paths, the three contract files and generated outputs | `npm --prefix web test`, focused `npm --prefix web run test:viewer -- <spec>` |
| `editor` | `web/track-ed-src/**`, `web/track-import/**`, editor browser specs | focused `npm --prefix web/track-ed-src test -- <files>`, `npm --prefix web/track-ed-src run build`, `npm --prefix web test` |

Workers run focused verification only: scoped unit tests plus the touched
browser/editor spec(s) or a targeted `--grep`. Do not run the unfiltered full
`test:viewer`, full editor suite, workspace-wide Rust gate, or full batch gate
from a worker. The architect runs the full gate once per batch; PR CI mirrors
full regression. There is no separate full-regression test agent.

## Review

`reviewer` is an optional read-only subagent. The architect may dispatch it
after workers and before commit for high-risk batches. It returns findings by
severity; the architect decides. See `agents/reviewer.md` and
`agents/review-protocol.md`.

## Spike mode

`spike` is an optional architect-dispatched subagent for isolated prototype and
architecture-spike work. It may test interface/contract changes only in a
`spike/<name>` worktree or branch, writes `docs/spikes/<name>.md`, commits
locally, and never pushes. It is not a primary agent. Spikes do not trigger
deployments. The architect reviews the report and diff, signs off, and decides
discard/test/share/promote.
After sign-off, the architect may push a shared spike branch and deploy it to
the dev preview. For rig testing, the architect may authorize a test share to a
dedicated spike remote or a git bundle; the spike agent never pushes. See
`agents/spike.md` and `agents/spike-protocol.md`.

## Context protocol

Architect sends one task packet per worker. Workers return only a manifest.

Task packet:

```text
DOMAIN
GOAL
CONTRACTS (read-only)
OWNED PATHS
VERIFY
ACCEPTANCE
FORBIDDEN
RETURN: manifest JSON only
```

Manifest:

```json
{
  "status": "COMPLETED | FAILED | BLOCKED",
  "domain": "<domain>",
  "contracts": ["<path>"],
  "contract_change": null,
  "tests": { "cmd": "<command>", "passed": true },
  "files": ["<path>"],
  "summary": "<1-2 sentences>"
}
```

Full detail: `agents/protocol.md`.

## Durable state

`GOALS.md`, `PROGRESS.md`, `SPEC.md`, `PLAN.md`, and `README.md` are the
resumable project state. `docs/adr/` records decision history.
`docs/tech-debt.md` tracks known debt. Do not rely on chat history.

## Goals

`GOALS.md` states the vision, goals, success criteria, and non-goals. The
architect maintains it and reviews it at phase changes. Workers read it for
context; they do not edit it.

## Technical debt

The architect owns `docs/tech-debt.md`. Workers and the reviewer may identify
debt; only the architect records it. Triage at batch boundaries: fix now,
schedule, accept, or escalate. See `docs/tech-debt.md`.

## Architecture decisions

Significant decisions are recorded as ADRs in `docs/adr/`. The architect owns
the directory and accepts ADRs. Required for breaking contract changes, new
contract layers, topology changes, cross-domain architecture decisions, and
spike promotions that change architecture. See `docs/adr/README.md`.

## Branching and gate

- `main` is protected: PR + `gate` CI + architect review comment + human
  product-owner approval (@joegaffey).
- `dev` is the integration branch: the architect may push directly and merge
  PRs.
- `feat/<name>` branches: the architect pushes and opens a PR to `dev` (or
  `main` for hotfixes).
- Workers never commit or push. The architect commits after the applicable
  gate.

Gate scope:

- Code or contract changes: run the full gate once per batch.
- Docs, agent config, or workspace metadata only: run `git diff --check` and any
  relevant doc/sync check; do not run cargo or web builds.
- After a `main` merge, sync `dev` with `main` (`/sync-dev`) before new work.

Path classification (CI mirrors this):

| Changed paths | Gate |
|---|---|
| `docs/**`, `agents/**`, `.opencode/**`, `**/*.md`, `opencode.json` | `git diff --check` + agent sync |
| `crates/relay-server/**` only (excluding `protocol.rs`) | rust gate; no web |
| `web/**`, `fixtures/**`, `crates/sim-types/**`, `crates/sim-asset/**`, `crates/sim-core/**`, `crates/sim-render/**`, `crates/sim-worker/**`, `crates/asset-compiler/**`, `crates/track-pack/**`, `crates/track-pack-wasm/**`, `Cargo.*` | full gate |
| `.github/workflows/**` | full gate |

Do not skip web tests for wasm crates (`sim-types`, `sim-asset`, `sim-core`,
`sim-render`, `sim-worker`, `track-pack-wasm`) or `fixtures/**`; the viewer
tests exercise them.

For car imports and UI/browser changes, browser-check on a local Vite server
(for example port 3001 exposed to LAN) before running the full viewer suite.
The full viewer suite is serial SwiftShader (~25–30 min) and `test:viewer`
rebuilds release wasm on every run; use focused specs while iterating, run the
full suite once after visual sign-off, and close manual browser sessions when
done.

PR CI runs the hosted track-ed smoke when editor or web paths change. Run the
full editor suite on demand with `npm --prefix web/track-ed-src test` and
`npm --prefix web run test:viewer -- tests/track-ed-hosted.spec.ts`.

CI excludes the two WebGL2 fallback browser tests. Run them before any external
commit or push:

```bash
npm --prefix web run test:viewer -- --project=default --grep "WebGL2 fallback"
```

CI runs one lazy-XR smoke test in `web-smoke`; the full Drive XR suite is a
local/pre-push prerequisite:

```bash
npm --prefix web run test:viewer -- tests/drive-xr.spec.ts
```

Once hooks are installed with `bash scripts/setup-hooks.sh`, the
`.githooks/pre-push` hook runs both the WebGL2 fallback tests and the full Drive
XR suite automatically before a push.

The architect posts a PR comment with the gate result. See
`agents/architect.md`.

## Deployment and preview

- Production: https://joegaffey.com/lapster/ from `main`.
- Dev preview: https://joegaffey.com/lapster-dev/ via
  `gh workflow run pages.yml -R joegaffey/lapster-dev -f ref=<branch-or-tag>`.
- The architect triggers previews for browser/UI validation; workers do not
  deploy. See `agents/architect.md` for spike external-validation paths.

## Commands

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p sim-types -p sim-asset -p sim-core -p sim-render -p sim-worker \
  --target wasm32-unknown-unknown

npm --prefix web test
npm --prefix web run test:viewer
npm --prefix web/track-ed-src test
npm --prefix web/track-ed-src run build
npm --prefix web run bench:physics
```

Prefer `npm --prefix web ...` over `cd web && ...`; the bash tool may split
compound commands into separate checks and reject the `cd`.

## Context exclusions

Never read: `target/`, `web/node_modules/`, `web/track-ed-src/node_modules/`,
`web/track-ed-src/dist/`, `tools/speed-dreams/node_modules/`, `web/pkg/`,
`web/track-ed/`, `web/.cache/`, `dist/`, `fixtures/real/`, `web/test-results/`,
`web/playwright-report/`, `**/*.kn5`, `**/*.log`, `.env*`,
`web/src/version.generated.ts`, `web/version.json`, generated
`web/{drive,garage,multiplayer,track-viewer,style-spike}/main.js`,
`web/worker/physics-worker.js`, `web/audio/combustion-worklet.js`,
`Cargo.lock`, `package-lock.json`, `web/track-ed-src/package-lock.json`.

## Tooling

Only opencode has committed adapters: `.opencode/agents/*.md` and
`opencode.json`. Other assistants use this file and `agents/` directly.
Agent Skills use the cross-client `.agents/skills/<name>/SKILL.md` layout; see
`.agents/skills/import-car/SKILL.md` for adding a car model.

Portable pattern:
https://gist.github.com/joegaffey/27366c537daf1b9e5799e2c71bdac4f7
