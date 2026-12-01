// Headless validation for the T3a/T3b probe. The wrapper starts a static server.
// Uses the repo's Playwright install via PLAYWRIGHT_PATH. Handles both the
// real-scene (?scene=1) and cube (?selftest=1) checks.
const path = require("path");
const os = require("os");
const playwrightPath =
  process.env.PLAYWRIGHT_PATH ||
  path.resolve(__dirname, "../../../web/node_modules/playwright");
const { chromium } = require(playwrightPath);

const url =
  process.argv[2] ||
  "http://127.0.0.1:8811/web/wgpu-gl-xr-probe/?scene=1";
const sceneMode = url.includes("scene=1");
const driveMode = url.includes("drive.html");
const screenshotPath =
  process.env.SCREENSHOT ||
  path.join(
    os.tmpdir(),
    driveMode
      ? "lapster-t3c-production.png"
      : sceneMode
        ? "lapster-t3b-scene.png"
        : "lapster-t3a-cube.png",
  );

(async () => {
  const browser = await chromium.launch({
    headless: true,
    args: [
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--use-gl=angle",
      "--use-angle=swiftshader",
      "--enable-unsafe-swiftshader",
      "--ignore-gpu-blocklist",
      "--enable-webgl",
    ],
  });
  const page = await browser.newPage();
  const logs = [];
  page.on("console", (message) => logs.push(`${message.type()}: ${message.text()}`));
  page.on("pageerror", (error) => logs.push(`pageerror: ${error.message}`));
  await page.goto(url, { waitUntil: "load" });
  await page.waitForFunction(
    () =>
      window.__driveDone === true ||
      window.__sceneDone === true ||
      window.__selftestDone === true,
    { timeout: 240000 },
  );
  const result = await page.evaluate(
    () =>
      window.__driveResult ||
      window.__sceneResult ||
      window.__selftestResult,
  );
  const panel = await page.evaluate(
    () => document.querySelector("#panel")?.textContent || "",
  );
  const error = await page.evaluate(
    () => document.querySelector("#error")?.textContent || "",
  );
  // The real-scene and T3c pages draw the validation readback into #preview.
  const target = sceneMode || driveMode ? "#preview" : "#gl";
  try {
    const element = await page.$(target);
    if (element) await element.screenshot({ path: screenshotPath });
  } catch (captureError) {
    logs.push(`screenshot failed: ${captureError.message}`);
  }
  console.log(
    JSON.stringify({ result, panel, error, logs, screenshot: screenshotPath }, null, 2),
  );
  await browser.close();
  if (!result || !result.passed) process.exit(1);
})().catch((error) => {
  console.error(error);
  process.exit(2);
});
