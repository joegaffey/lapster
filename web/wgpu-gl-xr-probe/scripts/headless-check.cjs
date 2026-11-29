// Headless validation for the T3a probe. Serves nothing; the wrapper starts a
// static server. Uses the repo's Playwright install via PLAYWRIGHT_PATH.
const path = require("path");
const playwrightPath =
  process.env.PLAYWRIGHT_PATH ||
  path.resolve(__dirname, "../../../web/node_modules/playwright");
const { chromium } = require(playwrightPath);

const url =
  process.argv[2] ||
  "http://127.0.0.1:8811/web/wgpu-gl-xr-probe/?selftest=1";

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
  await page.waitForFunction(() => window.__selftestDone === true, { timeout: 90000 });
  const result = await page.evaluate(() => window.__selftestResult);
  const panel = await page.evaluate(
    () => document.querySelector("#panel")?.textContent || "",
  );
  const error = await page.evaluate(
    () => document.querySelector("#error")?.textContent || "",
  );
  console.log(JSON.stringify({ result, panel, error, logs }, null, 2));
  await browser.close();
  if (!result || !result.passed) process.exit(1);
})().catch((error) => {
  console.error(error);
  process.exit(2);
});
