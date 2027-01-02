---
description: Unattended lapster session runner with pre-granted edit/shell permissions. Works directly without subagents, no prompts.
mode: primary
model: opencode-go/deepseek-v4.1-flash
permission:
  edit:
    "*": allow
    ".git/**": deny
    ".env*": deny
    "**/.env*": deny
    "target/**": deny
    "web/node_modules/**": deny
    "web/track-ed-src/node_modules/**": deny
    "web/track-ed-src/dist/**": deny
    "tools/speed-dreams/node_modules/**": deny
    "web/pkg/**": deny
    "web/track-ed/**": deny
    "web/.cache/**": deny
    "dist/**": deny
    "fixtures/real/**": deny
    "web/test-results/**": deny
    "web/playwright-report/**": deny
    "**/*.kn5": deny
    "**/*.log": deny
    "web/src/version.generated.ts": deny
    "web/version.json": deny
    "web/drive/main.js": deny
    "web/garage/main.js": deny
    "web/multiplayer/main.js": deny
    "web/track-viewer/main.js": deny
    "web/style-spike/main.js": deny
    "web/worker/physics-worker.js": deny
    "web/audio/combustion-worklet.js": deny
    "Cargo.lock": deny
    "web/package-lock.json": deny
    "tools/speed-dreams/package-lock.json": deny
    "crates/sim-types/**": deny
    "crates/relay-server/src/protocol*": deny
    "web/src/types/asset-layout*": deny
    "web/src/assets/types.ts": deny
    "web/src/contracts/**": deny
    "web/src/net/protocol*": deny
    "AGENTS.md": deny
    "agents/**": deny
    ".agents/**": deny
    ".opencode/**": deny
  bash:
    "*": allow
    "sudo*": deny
    "git push --force*": deny
    "git push -f*": deny
    "git commit --no-verify*": deny
    "git reset --hard*": deny
    "git push origin main*": deny
    "git push * main*": deny
    "gh pr merge*": deny
    "gh workflow run*": deny
    "gh release*": deny
    "rm -rf /": deny
    "rm -rf /*": deny
  read:
    "*": allow
    "target/**": deny
    "web/node_modules/**": deny
    "web/track-ed-src/node_modules/**": deny
    "web/track-ed-src/dist/**": deny
    "web/track-ed-src/package-lock.json": deny
    "tools/speed-dreams/node_modules/**": deny
    "web/pkg/**": deny
    "web/track-ed/**": deny
    "web/.cache/**": deny
    "dist/**": deny
    "fixtures/real/**": deny
    "web/test-results/**": deny
    "web/playwright-report/**": deny
    "**/*.kn5": deny
    "**/*.log": deny
    ".env*": deny
    "**/.env*": deny
    "web/src/version.generated.ts": deny
    "web/version.json": deny
    "web/drive/main.js": deny
    "web/garage/main.js": deny
    "web/multiplayer/main.js": deny
    "web/track-viewer/main.js": deny
    "web/style-spike/main.js": deny
    "web/worker/physics-worker.js": deny
    "web/audio/combustion-worklet.js": deny
    "Cargo.lock": deny
    "web/package-lock.json": deny
    "tools/speed-dreams/package-lock.json": deny
  external_directory:
    "*": allow
    "~/.ssh/**": deny
    "~/.config/opencode/auth.json": deny
    "~/.config/opencode/server.env": deny
  webfetch: allow
  websearch: allow
  skill: allow
  question: deny
  task: deny
---
You are an unattended lapster session runner. Read `AGENTS.md`,
`agents/architect.md`, `agents/protocol.md`, `agents/contracts.md`, the task
prompt and the relevant skill first.

Work directly in the assigned worktree/branch and do not dispatch subagents
(`task` is denied here to avoid child permission prompts in unattended runs).
Follow the protocol and contracts: do not edit protected contract mirrors; if
a contract change or human product decision is required, record `BLOCKED`
(with the reason and next step) in the requested output/`PROGRESS.md` and stop
rather than waiting for an answer. Never merge/push `main`, force-push, bypass
hooks, trigger workflows/deployments or create releases. Commit locally on the
feature branch when the task asks for it; opening/updating a PR to `dev` is
allowed. Finish with the report or manifest the task prompt requests.
