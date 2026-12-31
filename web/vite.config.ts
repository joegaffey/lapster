import { existsSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";

const webDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(webDir, "..");

const DEV_SERVICE_WORKER = `// Dev-only no-op service worker: unregisters itself so the preview never caches.
self.addEventListener("install", () => {
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    self.clients.claim().then(() => self.registration.unregister()),
  );
});
`;

function devViewerPlugin(): Plugin {
  return {
    name: "lapster-dev-viewer",
    apply: "serve",
    transformIndexHtml(html, ctx) {
      if (!ctx.filename) {
        return html;
      }
      const rel = relative(repoRoot, ctx.filename).split(sep).join("/");
      if (!/^web\/[^/]+\/index\.html$/.test(rel)) {
        return html;
      }
      if (!existsSync(join(dirname(ctx.filename), "main.ts"))) {
        return html;
      }
      return html.replace(
        '<script type="module" src="./main.js"></script>',
        '<script type="module" src="./main.ts"></script>',
      );
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        if (!req.url) {
          next();
          return;
        }
        const url = new URL(req.url, "http://localhost");
        if (url.pathname === "/web/sw.js") {
          res.statusCode = 200;
          res.setHeader("Content-Type", "application/javascript; charset=utf-8");
          res.setHeader("Cache-Control", "no-store");
          res.end(DEV_SERVICE_WORKER);
          return;
        }
        if (url.pathname === "/web/worker/physics-worker.js") {
          req.url = `/web/worker/physics-worker.ts${url.search}`;
        }
        next();
      });
    },
  };
}

export default defineConfig({
  root: repoRoot,
  cacheDir: resolve(webDir, ".cache/vite"),
  appType: "mpa",
  plugins: [devViewerPlugin()],
  server: {
    host: true,
    port: 3004,
    strictPort: true,
    fs: {
      allow: [repoRoot],
    },
  },
});
