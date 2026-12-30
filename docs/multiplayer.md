# Relay Multiplayer

Basic multiplayer is a relay-only prototype. Clients keep their existing local
physics; the server only manages rooms, rosters, passwords, and the latest
dashboard state for each player. It does not simulate, validate, or arbitrate
vehicle physics.

## Scope

- One car model and one track per room.
- Up to four players.
- Optional room password.
- Local physics at 500 Hz, state upload at 30 Hz.
- Remote cars render from a 30 ms multiplayer snapshot timeline and are
  collidable kinematic contact proxies resolved locally, so both drivers feel
  contact without server authority (ADR-0030).
- A stale remote stream (>250 ms) becomes a translucent, non-colliding ghost and
  recovers after 500 ms of fresh data.
- Rooms are **free drive** (default) or **race**, chosen by the creator at room
  creation and fixed like car/track (ADR-0031).
- Races: the creator sets laps; all racers ready up and a 5 s countdown starts,
  with shared standings/results computed by each client.
- Late joiners spectate the current race.
- Offline Pages deployment and the single-player physics worker are unchanged.

## Contact

- Each client simulates only its own car. Remote cars are collidable kinematic
  proxies driven by the rendered 64-float snapshot; a contact impulse moves only
  the local car, so both clients resolve their own side.
- The proxy uses the same interpolated pose that is drawn. The web client sends
  it to the physics worker at 30 Hz; the worker extrapolates between updates and
  resolves at 500 Hz.
- Contact is rate-limited per pair (20 ms cooldown) and capped (about ±20 m/s
  and ±3 rad/s). The remote car is never moved or corrected by another client,
  so outcomes can diverge; this is accepted (ADR-0030).
- `?contact=observe` is a hidden rollback (render/audio only, no physical
  response). The multiplayer default is `proxy`.
- `?contactDelay=30|50|100` is a debug override; the default is 30 ms.
- One car per room: the proxy mass, inertia, and contact box come from the
  shared car pack. No snapshot or net-protocol change is involved.

## Races

- A room is **free drive** (default) or **race**. Free drive spawns on the
  track start grid and keeps contact with no ready/countdown/standings; race
  uses the flow below. The creator sets the mode at room creation; it is fixed,
  and the relay ignores ready/race messages in free rooms. The lobby, invite,
  and Drive URL carry `mode`.
- Tracks carry one unified start grid; free drive and race use its first N
  slots (ADR-0032). The Skidpad keeps its bay positions, Loop Spline uses its
  ten-slot AI grid, and Drift uses its six visible markers.
- The room creator sets laps when creating a race room (1-10, default 5); the
  room fixes them like car and track. The lobby, invite, and Drive URL carry
  `laps`.
- Each player toggles Ready with Enter, the on-screen button, a configured
  WebHID wheel button, or the gamepad Ready action (A by default). When at least
  two racers are present and every racer is ready, the relay broadcasts one
  `race_start`; clients run a 5 s countdown and start. The start is locked;
  readiness cannot cancel it.
- A player joining during the countdown or race spectates: no grid car, no
  input, no progress reporting, and no contact proxy. A spectator can ready only
  after the race finishes.
- Racing clients report their local lap/sector/distance/finish at about 4 Hz.
  The relay relays the reports verbatim; every client ranks them with the same
  rules as the AI race director, including the start-grid offset, so all
  clients see the same standings/results.
- A race ends when every racer finishes or a strict majority votes to quit.
  Results reuse the AI result rows with player names; they keep updating as
  later finishers cross the line, and only a car that never finishes (for
  example after a quit vote) shows a dash. Afterwards everyone is unready and a
  new Ready cycle starts the next race.
- Gamepad driving and Ready are supported through the Gamepad API with
  auto-configured defaults and per-device overrides in Settings > Controls.
  Single-player AI races use the same Ready gate.

## Run Locally

```bash
cd web
npm run build:viewer
bash scripts/build-pages.sh
npm run serve:multiplayer
```

The script prints the URL. It starts at port 3000 and uses the next free port if
3000 is occupied. For example:

```text
http://127.0.0.1:3010/web/multiplayer/?room=TEST&car=mazda-rx7&track=skidpad05
http://127.0.0.1:3010/web/drive/?mp=1&room=TEST&car=mazda-rx7&track=skidpad05
```

Do not use a plain static server for the shared URL: `/ws` must be served by
`relay-server`. If `/ws` returns 404, the page is being served by the wrong
process.

The relay server can also be run directly:

```bash
cargo run -p relay-server -- --static-dir dist --bind 0.0.0.0:3000
```

## External Relay

The dev/static Pages build cannot host WebSockets itself. Host `relay-server`
separately and point the browser at it with the `ws` query parameter:

```text
https://joegaffey.com/lapster-dev/web/multiplayer/?ws=wss%3A%2F%2Frelay.example.test%2Fws
```

The lobby preserves `ws` when redirecting to Drive and when copying an invite.
The relay URL must use `wss://` when the page is served over HTTPS. The relay
server itself still needs no track or car assets in this mode; use any existing
directory for `--static-dir`.

### Production deployment: bring your own relay

Production (`main`, https://joegaffey.com/lapster/) follows the same model: the
Pages build ships the client only, and there is no first-party production relay.
Multiplayer in production is **bring your own relay (BYO relay)**: an operator
hosts `relay-server` and points players at it with `?ws=wss://…/ws` (or the
lobby's relay setting). Without an operator-supplied relay, the production
multiplayer page cannot connect; single-player and the rest of the site are
unaffected. Codespaces and local relay runs are development/playtest paths, not
production hosting.

## Codespaces

Codespaces is used as a **relay-only** host to keep startup fast. The browser
client comes from the dev Pages build.

1. Create a Codespace from this branch.
2. The devcontainer builds only `relay-server` and starts it on port `3000`.
   If it is not running, use `bash web/scripts/serve-relay.sh`.
3. Set port `3000` to **Public** in the Ports panel, or run
   `gh codespace ports visibility 3000:public`.
4. Open `https://<codespace-name>-3000.app.github.dev/`. It redirects to the dev
   multiplayer client with the correct `ws=` relay URL.
5. Check `/tmp/lapster-relay.log` inside the Codespace if the relay does not start.

This avoids installing Node, wasm-bindgen, and the full viewer build in the
Codespace. Only Rust and the small relay binary are required.

The invite link contains the room, car, and track. Share the password separately
when one is set. Codespaces is suitable for development and short playtests; it
sleeps when idle and is not a persistent production host.

### Why use a Codespace for mobile testing

The relay is served over HTTPS/WSS by the Codespace, and the client comes from
the HTTPS dev preview. Both are secure contexts, so the browser starts the
physics worker (multiplayer needs `crossOriginIsolated` and
`SharedArrayBuffer`). A plain-HTTP LAN address such as
`http://192.168.1.32:3000` is not a secure context: mobile browsers refuse the
worker there even with the relay's COOP/COEP headers.

The landing page hardcodes the dev preview as the client, so a Codespace tests
the deployed `dev` build; deploy another branch to the preview with
`ref=<branch>` if you need a different client. The landing preserves other
query parameters (room, car, track, and a hidden `contact=observe`). Keep the
Codespace awake during the test.

## Room Behaviour

- The first join creates the room and fixes its car/track pair, mode, and laps.
- Later joins must use the same car/track; the room's mode and laps win.
- Ready and spectating are per player. Readiness resets after every race.
- Room slots map to the first N positions of the track start grid; the garage
  bay layout is used by the garage and as the empty-grid fallback.
- Empty rooms are removed immediately.
- The room password is compared in memory and is never sent back to clients.
- If someone joins without the password, the room rejects them.

## Wire Protocol

Control and state messages are JSON over `/ws`.

Client to server:

```json
{"type":"join","room":"TEST","password":"","name":"Driver","car":"mazda-rx7","track":"skidpad05","mode":"race","laps":5}
{"type":"state","seq":1,"tick":123,"state":[0.0,0.0,0.0,0.0]}
{"type":"ready","ready":true}
{"type":"race_progress","race_id":1,"lap":1,"sector":2,"progress":0.31,"distance_m":240.5,"started":true,"finished":false,"finish_time":null,"best_lap_time":null}
{"type":"race_quit_vote","race_id":1,"vote":true}
{"type":"ping"}
```

Server to client:

```json
{"type":"welcome","player_id":1,"slot":0,"room":"TEST","car":"mazda-rx7","track":"skidpad05","mode":"race","laps":5,"max_players":4,"players":[],"states":[],"race":{"phase":"lobby","race_id":0,"countdown_ms":5000,"progress":[]}}
{"type":"roster","players":[]}
{"type":"state","player_id":1,"seq":1,"tick":123,"state":[]}
{"type":"race_start","race_id":1,"laps":5,"countdown_ms":5000}
{"type":"race_progress","race_id":1,"progress":{"player_id":1,"lap":1,"sector":2,"progress":0.31,"distance_m":240.5,"started":true,"finished":false,"finish_time":null,"best_lap_time":null}}
{"type":"race_quit_vote","player_id":1,"votes":2,"total":3}
{"type":"race_finished","race_id":1,"reason":"finished","progress":[]}
{"type":"player_left","player_id":1}
{"type":"error","message":"wrong room password"}
{"type":"pong"}
```

`PlayerInfo` carries `ready` and `spectating`. The `state` array is the existing
64-float simulation snapshot; the relay checks length, finiteness, and monotonic
sequence numbers. Race progress is checked for shape, finiteness, race id, and
rate; the relay relays it and never ranks it.

## Manual Verification

Use two separate browser profiles or two machines so both pages remain active.

1. Open the multiplayer lobby and create or enter a room code.
2. Set a name and optional password, then join.
3. Share the invite URL; give the password separately.
4. Confirm both players appear in the room badge and roster count.
5. Confirm each car starts in a different start-grid slot on the track.
6. Drive one car and confirm the other client sees it move and turn.
7. Confirm brake and reverse lights update on the remote car.
8. Drift or spin a car and confirm the other client sees remote tyre smoke.
9. Enable Audio and confirm the remote engine and tyre noise get quieter as the car moves away.
10. Leave one client and confirm the other roster drops back to one player.
11. Join with a wrong password and confirm the room rejects it.
12. Reload the offline Drive page and confirm single-player behaviour is unchanged.
13. With two clients, drive into each other and confirm both cars are pushed
    (proxy is the default).
14. Reload one client with `?contact=observe` and confirm remote cars pass
    through (no physical response).
15. Background one client for more than 250 ms; confirm the other draws a
    translucent ghost and stops colliding, then recovers after fresh data.
16. Try `?contactDelay=30|50|100` and confirm the shared timeline changes.
17. With two clients, both press Ready; confirm one countdown starts and both
    cars start from the grid.
18. Confirm both clients show the same standings order and results.
19. Join during a race and confirm the new client spectates with no car, input,
    or collision, and can ready only after the finish.
20. Vote to quit with a majority and confirm the race ends and shows results.
21. Press Ready again after results and confirm a new race starts on a fresh
    grid.
22. In single-player, load a race and confirm it waits for Ready; Enter and the
    on-screen button both start the countdown.
23. Create a **free drive** room and confirm there is no ready gate or race HUD
    and the cars spawn on the track start grid; create a **race** room and
    confirm the ready/countdown flow.

The automated suite covers the relay room/race logic, client protocol helpers,
and standings. The two-browser game test is kept manual for now because headless
Chromium throttles background tabs, which makes keyboard input timing unreliable.

## Security and Limits

This is not an authoritative or cheat-resistant implementation. A client can
send arbitrary positions, teleport, or impersonate a room member if it knows the
password. Do not use it for competitive results. The room password is access
control only, not authentication.

Contact is resolved locally and is not validated by the relay, so clients can
disagree about a bump, and a client can apply unrealistic contact to its own
car. Contact does not change race state.

Race progress is client-reported and relayed verbatim, so a client can spoof a
lap or finish. Results are for the prototype only and are not competitive.
Gamepad Start/Esc opens the menu without pausing a multiplayer session; pause
is single-player only.

The websocket must be reached over `wss://` when the page is served over HTTPS.
Serving the page and relay from the same origin avoids CORS and mixed-content
issues.
