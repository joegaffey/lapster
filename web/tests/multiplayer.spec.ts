import { expect, test } from "@playwright/test";

test("multiplayer lobby displays and carries the selected category", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto(
    "/web/multiplayer/?category=gp67&car=mazda-rx7&track=skidpad05",
  );

  await expect(page.locator("#category-name")).toHaveText("GP 67");
  await expect(page.locator("#car-name")).toHaveText("Cavallo 123");
  await expect(page.locator("#track-name")).toHaveText("Skidpad 0.5");

  const url = new URL(page.url());
  expect(url.searchParams.get("category")).toBe("gp67");
  expect(url.searchParams.get("car")).toBe("67gp-cavallo-123");
  expect(url.searchParams.get("track")).toBe("skidpad05");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.category.v1")),
  ).toBe("gp67");
  expect(pageErrors).toEqual([]);
});

test("multiplayer lobby defaults to the road category", async ({ page }) => {
  await page.goto("/web/multiplayer/?car=67gp-cavallo-123");

  await expect(page.locator("#category-name")).toHaveText("Road");
  await expect(page.locator("#car-name")).toHaveText("Mazda RX-7");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.category.v1")),
  ).toBe("road");
});

test("multiplayer lobby carries and clamps the room laps", async ({ page }) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));

  await page.goto(
    "/web/multiplayer/?car=mazda-rx7&track=skidpad05&laps=7&mode=race",
  );
  await expect(page.locator("#mode-name")).toHaveText("Race");
  await expect(page.locator("#laps-name")).toHaveText("7 laps");
  expect(new URL(page.url()).searchParams.get("laps")).toBe("7");
  expect(new URL(page.url()).searchParams.get("mode")).toBe("race");

  await page.locator("#customise-session").click();
  await expect(page.locator("#session-dialog")).toBeVisible();
  await expect(page.locator("#session-mode")).toHaveValue("race");
  await expect(page.locator("#session-laps-field")).toBeVisible();
  await expect(page.locator("#session-laps")).toHaveValue("7");
  await page.selectOption("#session-laps", "9");
  await page.locator("#session-save").click();
  await expect(page.locator("#session-dialog")).toBeHidden();
  await expect(page.locator("#laps-name")).toHaveText("9 laps");
  expect(new URL(page.url()).searchParams.get("laps")).toBe("9");

  await page.goto(
    "/web/multiplayer/?car=mazda-rx7&track=skidpad05&laps=99&mode=race",
  );
  await expect(page.locator("#laps-name")).toHaveText("10 laps");
  expect(new URL(page.url()).searchParams.get("laps")).toBe("10");
  await page.locator("#customise-session").click();
  await expect(page.locator("#session-laps")).toHaveValue("10");
  await page.locator("#session-cancel").click();

  await page.goto("/web/multiplayer/?car=mazda-rx7&track=skidpad05");
  await expect(page.locator("#mode-name")).toHaveText("Free drive");
  await expect(page.locator("#laps-name")).toBeHidden();
  expect(new URL(page.url()).searchParams.get("mode")).toBe("free");
  expect(new URL(page.url()).searchParams.get("laps")).toBeNull();
  await page.locator("#customise-session").click();
  await expect(page.locator("#session-mode")).toHaveValue("free");
  await expect(page.locator("#session-laps-field")).toBeHidden();
  await expect(page.locator("#session-laps")).toBeDisabled();
  await expect(page.locator("#session-laps")).toHaveValue("5");
  await page.locator("#session-cancel").click();
  expect(pageErrors).toEqual([]);
});

test("customise session saves mode, laps, category, car, and track", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          (window as any).__copied = text;
        },
      },
    });
  });

  await page.goto(
    "/web/multiplayer/?car=mazda-rx7&track=skidpad05&category=road&mode=free",
  );
  await page.locator("#customise-session").click();
  await expect(page.locator("#session-dialog")).toBeVisible();
  await expect(
    page.locator('#session-track option[value="race-loop"]'),
  ).toHaveCount(0);
  await expect(page.locator("#session-track option")).toHaveCount(3);
  expect(await page.evaluate(() => document.activeElement?.id)).toBe(
    "session-mode",
  );
  await expect(page.locator("#session-mode")).toHaveValue("free");
  await expect(page.locator("#session-laps-field")).toBeHidden();

  await page.selectOption("#session-mode", "race");
  await expect(page.locator("#session-laps-field")).toBeVisible();
  await expect(page.locator("#session-laps")).toBeEnabled();
  await page.selectOption("#session-laps", "8");
  await page.selectOption("#session-category", "gp67");
  await expect(page.locator("#session-car option")).toHaveCount(6);
  await page.selectOption("#session-car", "67gp-guthrie-eagle");
  await page.selectOption("#session-track", "loop-spline-point-terrain");
  await page.locator("#session-save").click();
  await expect(page.locator("#session-dialog")).toBeHidden();

  await expect(page.locator("#mode-name")).toHaveText("Race");
  await expect(page.locator("#laps-name")).toHaveText("8 laps");
  await expect(page.locator("#category-name")).toHaveText("GP 67");
  await expect(page.locator("#car-name")).toHaveText("Guthrie Eagle");
  await expect(page.locator("#track-name")).toHaveText("Loop Spline Point Terrain");

  const url = new URL(page.url());
  expect(url.searchParams.get("mode")).toBe("race");
  expect(url.searchParams.get("laps")).toBe("8");
  expect(url.searchParams.get("category")).toBe("gp67");
  expect(url.searchParams.get("car")).toBe("67gp-guthrie-eagle");
  expect(url.searchParams.get("track")).toBe("loop-spline-point-terrain");

  expect(
    await page.evaluate(() => localStorage.getItem("lapster.category.v1")),
  ).toBe("gp67");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.car.v1")),
  ).toBe("67gp-guthrie-eagle");
  expect(
    await page.evaluate(() => localStorage.getItem("lapster.track.v1")),
  ).toBe("loop-spline-point-terrain");

  await page.locator("#copy-invite").click();
  const copied = await page.evaluate(() => (window as any).__copied);
  const invite = new URL(copied);
  expect(invite.searchParams.get("room")).toBeTruthy();
  expect(invite.searchParams.get("mode")).toBe("race");
  expect(invite.searchParams.get("laps")).toBe("8");
  expect(invite.searchParams.get("category")).toBe("gp67");
  expect(invite.searchParams.get("car")).toBe("67gp-guthrie-eagle");
  expect(invite.searchParams.get("track")).toBe("loop-spline-point-terrain");

  await page.locator("#customise-session").click();
  await page.selectOption("#session-mode", "free");
  await expect(page.locator("#session-laps-field")).toBeHidden();
  await page.keyboard.press("Escape");
  await expect(page.locator("#session-dialog")).toBeHidden();
  await expect(page.locator("#mode-name")).toHaveText("Race");
  expect(pageErrors).toEqual([]);
});

test("multiplayer drive shows the pre-race roster, ready gate, votes, and results", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const sent: any[] = [];
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
    { id: 2, slot: 1, name: "Bob", ready: false, spectating: false },
  ];
  await page.routeWebSocket("**/ws", (ws) => {
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      sent.push(msg);
      if (msg.type === "join") {
        ws.send(
          JSON.stringify({
            type: "welcome",
            player_id: 1,
            slot: 0,
            room: msg.room,
            car: msg.car,
            track: msg.track,
            mode: "race",
            laps: msg.laps,
            max_players: 4,
            players,
            states: [],
            race: {
              phase: "lobby",
              race_id: 0,
              countdown_ms: 0,
              progress: [],
            },
          }),
        );
      } else if (msg.type === "ready") {
        players[0].ready = msg.ready === true;
        players[1].ready = msg.ready === true;
        ws.send(JSON.stringify({ type: "roster", players }));
        if (players[0].ready) {
          ws.send(
            JSON.stringify({
              type: "race_start",
              race_id: 7,
              laps: 5,
              countdown_ms: 5000,
            }),
          );
        }
      } else if (msg.type === "race_quit_vote") {
        players[0].ready = false;
        players[1].ready = false;
        ws.send(
          JSON.stringify({
            type: "race_finished",
            race_id: 7,
            reason: "quit",
            progress: [
              {
                player_id: 1,
                lap: 2,
                sector: 1,
                progress: 0.5,
                distance_m: 50,
                started: true,
                finished: true,
                finish_time: 30,
                best_lap_time: 20,
              },
              {
                player_id: 2,
                lap: 1,
                sector: 1,
                progress: 0.1,
                distance_m: 10,
                started: true,
                finished: false,
                finish_time: null,
                best_lap_time: null,
              },
            ],
          }),
        );
        ws.send(JSON.stringify({ type: "roster", players }));
      }
    });
  });

  await page.goto("/web/drive/?mp=1&room=ABC123&track=race-loop&laps=5");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();

  await expect(page.locator("#race-prerace")).toBeVisible();
  await expect(page.locator("#race-prerace-meta")).toHaveText("5 laps · 2 racers");
  await expect(
    page.locator("#race-prerace-field [data-testid=race-prerace-row]"),
  ).toHaveCount(2);
  await expect(page.locator("#race-prerace-field")).toContainText("Alice (you)");
  await expect(page.locator("#race-prerace-field")).toContainText("Bob");
  await expect(page.locator("#race-ready")).toHaveText("Ready");
  await expect(page.locator("#race-overlay")).toBeHidden();

  await page.locator("#race-ready").click();
  await expect(page.locator("#race-prerace")).toBeHidden();
  await expect(page.locator("#race-overlay")).toHaveAttribute("data-state", /^(1|2|3|4|5|GO)$/);
  expect(sent.some((msg) => msg.type === "ready" && msg.ready === true)).toBe(true);

  await expect(page.locator("#race-quit-vote")).toBeVisible();
  await page.locator("#race-quit-vote").click();
  expect(
    sent.some((msg) => msg.type === "race_quit_vote" && msg.race_id === 7),
  ).toBe(true);

  await expect(page.locator("#race-results")).toBeVisible();
  const resultRows = page.locator(
    "#race-results-rows [data-testid=race-result-row]",
  );
  await expect(resultRows).toHaveCount(2);
  await expect(resultRows.nth(0)).toContainText("Alice");
  await expect(resultRows.nth(0)).toContainText("0:30.00");
  await expect(resultRows.nth(1)).toContainText("Bob");
  await expect(resultRows.nth(1)).toContainText("—");

  await page.getByTestId("race-results-restart").click();
  await expect(page.locator("#race-results")).toBeHidden();
  await expect(page.locator("#race-prerace")).toBeVisible();
  await expect(page.locator("#race-overlay")).toBeHidden();
  expect(pageErrors).toEqual([]);
});

test("multiplayer standings update positions as relayed progress arrives", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
    { id: 2, slot: 1, name: "Bob", ready: false, spectating: false },
  ];
  let socket: { send: (data: string) => void } | null = null;
  await page.routeWebSocket("**/ws", (ws) => {
    socket = ws;
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      if (msg.type !== "join") {
        return;
      }
      ws.send(
        JSON.stringify({
          type: "welcome",
          player_id: 1,
          slot: 0,
          room: msg.room,
          car: msg.car,
          track: msg.track,
          mode: "race",
          laps: msg.laps,
          max_players: 4,
          players,
          states: [],
          race: {
            phase: "running",
            race_id: 9,
            countdown_ms: 0,
            progress: [],
          },
        }),
      );
      // Both cars sit behind the start line on the grid. Their raw distance is
      // near the end of the lap, not zero.
      ws.send(
        JSON.stringify({
          type: "race_progress",
          race_id: 9,
          progress: {
            player_id: 2,
            lap: 1,
            sector: 1,
            progress: 0.98,
            distance_m: 354,
            started: false,
            finished: false,
            finish_time: null,
            best_lap_time: null,
          },
        }),
      );
    });
  });

  await page.goto("/web/drive/?mp=1&room=POS1&track=race-loop&laps=5");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();

  // Before anyone crosses, the grid slot decides the order.
  await expect(page.locator("#race-position")).toHaveText("P1/2");

  // The remote crosses the line. Its raw distance drops to a small number, but
  // the shared grid offset keeps it ahead of the still grid-bound local car.
  socket!.send(
    JSON.stringify({
      type: "race_progress",
      race_id: 9,
      progress: {
        player_id: 2,
        lap: 1,
        sector: 1,
        progress: 0.02,
        distance_m: 5,
        started: true,
        finished: false,
        finish_time: null,
        best_lap_time: null,
      },
    }),
  );
  await expect(page.locator("#race-position")).toHaveText("P2/2");
  expect(pageErrors).toEqual([]);
});

test("multiplayer final results show later finishers and dash unfinished cars", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
    { id: 2, slot: 1, name: "Bob", ready: false, spectating: false },
    { id: 3, slot: 2, name: "Cara", ready: false, spectating: false },
  ];
  const progress = (id: number, overrides: Record<string, unknown> = {}) => ({
    player_id: id,
    lap: 5,
    sector: 1,
    progress: 1,
    distance_m: 0,
    started: true,
    finished: false,
    finish_time: null,
    best_lap_time: null,
    ...overrides,
  });
  let socket: { send: (data: string) => void } | null = null;
  await page.routeWebSocket("**/ws", (ws) => {
    socket = ws;
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      if (msg.type !== "join") {
        return;
      }
      ws.send(
        JSON.stringify({
          type: "welcome",
          player_id: 1,
          slot: 0,
          room: msg.room,
          car: msg.car,
          track: msg.track,
          mode: "race",
          laps: msg.laps,
          max_players: 4,
          players,
          states: [],
          race: {
            phase: "running",
            race_id: 11,
            countdown_ms: 0,
            progress: [],
          },
        }),
      );
    });
  });

  await page.goto("/web/drive/?mp=1&room=FIN1&track=race-loop&laps=5");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();

  // The client has now processed the welcome (mpFreeDrive follows its mode),
  // so the final table is accepted.
  socket!.send(
    JSON.stringify({
      type: "race_finished",
      race_id: 11,
      reason: "quit",
      progress: [
        progress(1, { finished: true, finish_time: 30 }),
        // Bob finished after the player; the final table still carries his
        // time and it must show in the results.
        progress(2, { finished: true, finish_time: 45.5 }),
        progress(3),
      ],
    }),
  );

  await expect(page.locator("#race-results")).toBeVisible();
  const resultRows = page.locator(
    "#race-results-rows [data-testid=race-result-row]",
  );
  await expect(resultRows).toHaveCount(3);
  await expect(resultRows.nth(0)).toContainText("Alice");
  await expect(resultRows.nth(0)).toContainText("0:30.00");
  await expect(resultRows.nth(1)).toContainText("Bob");
  await expect(resultRows.nth(1)).toContainText("0:45.50");
  await expect(resultRows.nth(2)).toContainText("Cara");
  await expect(resultRows.nth(2)).toContainText("—");
  expect(pageErrors).toEqual([]);
});

test("multiplayer spectator does not broadcast car state or show race controls", async ({
  page,
}) => {
  const sent: any[] = [];
  const players = [
    { id: 1, slot: 0, name: "Watcher", ready: false, spectating: true },
    { id: 2, slot: 1, name: "Racer", ready: false, spectating: false },
  ];
  await page.routeWebSocket("**/ws", (ws) => {
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      sent.push(msg);
      if (msg.type === "join") {
        ws.send(
          JSON.stringify({
            type: "welcome",
            player_id: 1,
            slot: 0,
            room: msg.room,
            car: msg.car,
            track: msg.track,
            mode: "race",
            laps: msg.laps,
            max_players: 4,
            players,
            states: [],
            race: {
              phase: "running",
              race_id: 5,
              countdown_ms: 0,
              progress: [],
            },
          }),
        );
      }
    });
  });

  await page.goto("/web/drive/?mp=1&room=SPECT&track=race-loop&laps=5");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();

  await expect(page.locator("#race-prerace")).toBeHidden();
  await expect(page.locator("#race-quit-vote")).toBeHidden();
  await page.waitForTimeout(1200);
  expect(sent.some((msg) => msg.type === "state")).toBe(false);
});

test("free room lands in free drive even when the URL hints race", async ({
  page,
}) => {
  const pageErrors: string[] = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const sent: any[] = [];
  const players = [
    { id: 1, slot: 0, name: "Alice", ready: false, spectating: false },
    { id: 2, slot: 1, name: "Bob", ready: false, spectating: false },
  ];
  await page.routeWebSocket("**/ws", (ws) => {
    ws.onMessage((message) => {
      const text = typeof message === "string" ? message : message.toString();
      let msg: any;
      try {
        msg = JSON.parse(text);
      } catch {
        return;
      }
      sent.push(msg);
      if (msg.type === "join") {
        ws.send(
          JSON.stringify({
            type: "welcome",
            player_id: 1,
            slot: 0,
            room: msg.room,
            car: msg.car,
            track: msg.track,
            mode: "free",
            laps: msg.laps,
            max_players: 4,
            players,
            states: [],
            race: {
              phase: "lobby",
              race_id: 0,
              countdown_ms: 0,
              progress: [],
            },
          }),
        );
        // A free room must ignore race lifecycle messages.
        ws.send(
          JSON.stringify({
            type: "race_start",
            race_id: 1,
            laps: 5,
            countdown_ms: 5000,
          }),
        );
      }
    });
  });

  await page.goto("/web/drive/?mp=1&room=FREE1&track=race-loop&laps=5&mode=race");
  await page.waitForFunction(
    () =>
      (window as any).__driveViewerReady === true ||
      (window as any).__driveViewerError,
    undefined,
    { timeout: 30_000 },
  );
  expect(await page.evaluate(() => (window as any).__driveViewerError)).toBeUndefined();
  expect(sent.some((msg) => msg.type === "join" && msg.mode === "race")).toBe(true);

  await expect(page.locator("#race-prerace")).toBeHidden();
  await expect(page.locator("#race-ready")).toBeHidden();
  await expect(page.locator("#race-panel")).toBeHidden();
  await expect(page.locator("#race-results")).toBeHidden();
  await expect(page.locator("#race-overlay")).toBeHidden();
  await expect(page.locator("#race-quit-vote")).toBeHidden();
  await page.waitForTimeout(400);
  await expect(page.locator("#race-prerace")).toBeHidden();
  await expect(page.locator("#race-overlay")).toBeHidden();

  const freeSpawn = await page.evaluate(async () => {
    const viewer = (window as any).__driveViewer;
    const telemetry = JSON.parse(viewer.telemetry());
    const race = JSON.parse(viewer.race());
    const response = await fetch("/fixtures/tracks/race-loop/track.json");
    const track = await response.json();
    return {
      raceAvailable: race.available,
      position: telemetry.position,
      grid: track.start_grid?.[0]?.position ?? null,
    };
  });
  expect(freeSpawn.raceAvailable).toBe(true);
  expect(freeSpawn.grid).not.toBeNull();
  expect(
    Math.hypot(
      freeSpawn.position[0] - freeSpawn.grid[0],
      freeSpawn.position[2] - freeSpawn.grid[2],
    ),
  ).toBeLessThan(3);

  // Reset in free drive re-spawns on the same start-grid slot.
  await page.keyboard.press("r");
  await page.waitForFunction(
    (grid) => {
      const viewer = (window as any).__driveViewer;
      const telemetry = JSON.parse(viewer.telemetry());
      return (
        Math.hypot(
          telemetry.position[0] - grid[0],
          telemetry.position[2] - grid[2],
        ) < 3
      );
    },
    freeSpawn.grid,
    { timeout: 10_000 },
  );
  expect(pageErrors).toEqual([]);
});

test("hidden ws parameter round-trips without visible relay controls", async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          (window as any).__copied = text;
        },
      },
    });
  });

  await page.goto(
    "/web/multiplayer/?car=mazda-rx7&track=skidpad05&ws=wss%3A%2F%2Frelay.example.test%2Fws",
  );
  await expect(page.locator("#relay")).toHaveCount(0);
  await expect(page.locator("#server-name")).toHaveCount(0);
  await expect(page.locator("main")).toContainText("Create or join a room");
  await expect(page.locator("main")).not.toContainText("relay");
  await expect(page.locator("main")).not.toContainText("server physics");

  await page.locator("#copy-invite").click();
  const copied = await page.evaluate(() => (window as any).__copied);
  expect(new URL(copied).searchParams.get("ws")).toBe(
    "wss://relay.example.test/ws",
  );

  await page.locator("#name").fill("Driver");
  await page.locator("#join-form button[type=submit]").click();
  await page.waitForURL(/\/web\/drive\//);
  expect(new URL(page.url()).searchParams.get("ws")).toBe(
    "wss://relay.example.test/ws",
  );
});
