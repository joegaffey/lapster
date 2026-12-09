import { createReadStream } from 'node:fs';
import {
  copyFile,
  mkdir,
  readFile,
  rename,
  stat,
  writeFile,
} from 'node:fs/promises';
import { randomBytes } from 'node:crypto';
import { extname, join, resolve } from 'node:path';
import type { IncomingMessage, ServerResponse } from 'node:http';
import type { Plugin, PreviewServer, ViteDevServer } from 'vite';

const MAX_UPLOAD_BYTES = 256 * 1024 * 1024;
const MAX_JSON_BYTES = 64 * 1024;
const MAX_VERSIONS = 200;

interface Version {
  id: string;
  name: string;
  label: string;
  size: number;
  createdAt: string;
  file: string;
}

interface ModelState {
  projectName: string | null;
  currentId: string | null;
  versions: Version[];
}

const EMPTY_STATE: ModelState = {
  projectName: null,
  currentId: null,
  versions: [],
};

/**
 * Local model store for the scratch viewer.
 *
 * Uploading through the viewer writes the file here, so the server-side copy is
 * the same file the agent processes. Every processing result is appended as an
 * immutable version; switching versions (undo) never deletes anything.
 */
export function modelStorePlugin(): Plugin {
  let dataDir = '';
  const clients = new Set<ServerResponse>();

  const versionsDir = (): string => join(dataDir, 'versions');
  const statePath = (): string => join(dataDir, 'state.json');
  const selectionPath = (): string => join(dataDir, 'selection.json');

  async function ensureDirs(): Promise<void> {
    await mkdir(versionsDir(), { recursive: true });
  }

  async function readState(): Promise<ModelState> {
    try {
      const raw = await readFile(statePath(), 'utf8');
      const parsed = JSON.parse(raw) as Partial<ModelState>;
      return {
        projectName: parsed.projectName ?? null,
        currentId: parsed.currentId ?? null,
        versions: Array.isArray(parsed.versions) ? parsed.versions : [],
      };
    } catch {
      return { ...EMPTY_STATE, versions: [] };
    }
  }

  async function writeState(state: ModelState): Promise<void> {
    await ensureDirs();
    const temporary = `${statePath()}.tmp`;
    await writeFile(temporary, `${JSON.stringify(state, null, 2)}\n`, 'utf8');
    await rename(temporary, statePath());
  }

  async function archiveState(state: ModelState): Promise<void> {
    if (state.versions.length === 0) return;
    const archiveDir = join(dataDir, 'archive', new Date().toISOString().replaceAll(':', '-'));
    await mkdir(archiveDir, { recursive: true });
    await copyFile(statePath(), join(archiveDir, 'state.json')).catch(() => undefined);
  }

  function currentState(): Promise<ModelState> {
    return readState();
  }

  function broadcast(state: ModelState): void {
    const payload = `data: ${JSON.stringify({ type: 'state', state })}\n\n`;
    for (const client of clients) {
      client.write(payload);
    }
  }

  async function commit(state: ModelState): Promise<ModelState> {
    const trimmed: ModelState = {
      ...state,
      versions: state.versions.slice(-MAX_VERSIONS),
    };
    await writeState(trimmed);
    broadcast(trimmed);
    return trimmed;
  }

  function sendJson(res: ServerResponse, status: number, body: unknown): void {
    const payload = JSON.stringify(body);
    res.statusCode = status;
    res.setHeader('content-type', 'application/json; charset=utf-8');
    res.setHeader('cache-control', 'no-store');
    res.end(payload);
  }

  function sendError(res: ServerResponse, status: number, message: string): void {
    sendJson(res, status, { ok: false, error: message });
  }

  function readBody(req: IncomingMessage, limit: number): Promise<Buffer> {
    return new Promise((resolveBody, reject) => {
      const chunks: Buffer[] = [];
      let size = 0;
      let settled = false;

      const fail = (error: Error): void => {
        if (settled) return;
        settled = true;
        reject(error);
      };

      req.on('data', (chunk: Buffer) => {
        size += chunk.length;
        if (size > limit) {
          fail(new Error(`Upload exceeds ${Math.round(limit / (1024 * 1024))} MB.`));
          req.destroy();
          return;
        }
        chunks.push(chunk);
      });
      req.on('end', () => {
        if (settled) return;
        settled = true;
        resolveBody(Buffer.concat(chunks));
      });
      req.on('error', fail);
    });
  }

  function safeName(input: string): string {
    return input.replace(/[\\/]/g, '_').replace(/\s+/g, ' ').trim().slice(0, 160) || 'model.glb';
  }

  function validModel(buffer: Buffer): boolean {
    if (buffer.length >= 4 && buffer.toString('utf8', 0, 4) === 'glTF') return true;
    if (buffer.length === 0 || buffer[0] !== 0x7b) return false;
    try {
      const json = JSON.parse(buffer.toString('utf8', 0, Math.min(buffer.length, 1024 * 1024)));
      return Boolean(json?.asset?.version);
    } catch {
      return false;
    }
  }

  async function storeVersion(
    name: string,
    label: string,
    buffer: Buffer,
  ): Promise<Version> {
    await ensureDirs();
    const id = `v_${Date.now()}_${randomBytes(4).toString('hex')}`;
    const extension = extname(name).toLowerCase() === '.gltf' ? '.gltf' : '.glb';
    const file = `${id}${extension}`;
    const target = join(versionsDir(), file);
    const temporary = `${target}.tmp`;
    await writeFile(temporary, buffer);
    await rename(temporary, target);
    return {
      id,
      name,
      label: label.slice(0, 160),
      size: buffer.length,
      createdAt: new Date().toISOString(),
      file,
    };
  }

  function versionById(state: ModelState, id: string): Version | undefined {
    return state.versions.find((version) => version.id === id);
  }

  async function handle(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const url = new URL(req.url ?? '/', 'http://localhost');
    const path = url.pathname;

    if (!path.startsWith('/api/')) {
      // Let Vite handle the app and assets.
      res.statusCode = 404;
      res.end();
      return;
    }

    try {
      if (path === '/api/model' && req.method === 'GET') {
        sendJson(res, 200, { ok: true, state: await currentState() });
        return;
      }

      if (path === '/api/model' && req.method === 'POST') {
        const name = safeName(url.searchParams.get('name') ?? 'model.glb');
        const buffer = await readBody(req, MAX_UPLOAD_BYTES);
        if (buffer.length === 0) return sendError(res, 400, 'Empty upload.');
        if (!validModel(buffer)) return sendError(res, 415, 'Not a GLB or self-contained glTF.');

        const previous = await currentState();
        await archiveState(previous);

        const version = await storeVersion(name, `Source · ${name}`, buffer);
        const state: ModelState = {
          projectName: name,
          currentId: version.id,
          versions: [version],
        };
        sendJson(res, 200, { ok: true, state: await commit(state) });
        return;
      }

      if (path === '/api/model/version' && req.method === 'POST') {
        const state = await currentState();
        if (!state.projectName) return sendError(res, 409, 'Upload a model first.');

        const buffer = await readBody(req, MAX_UPLOAD_BYTES);
        if (buffer.length === 0) return sendError(res, 400, 'Empty version.');
        if (!validModel(buffer)) return sendError(res, 415, 'Not a GLB or self-contained glTF.');

        const name = safeName(url.searchParams.get('name') ?? state.projectName);
        const label = url.searchParams.get('label') ?? 'Processed version';
        const version = await storeVersion(name, label, buffer);
        const next: ModelState = {
          ...state,
          currentId: version.id,
          versions: [...state.versions, version],
        };
        sendJson(res, 200, { ok: true, state: await commit(next) });
        return;
      }

      if (path === '/api/model/current' && req.method === 'POST') {
        const state = await currentState();
        const body = await readBody(req, MAX_JSON_BYTES);
        const parsed = JSON.parse(body.toString('utf8') || '{}') as { id?: string };
        if (!parsed.id || !versionById(state, parsed.id)) {
          return sendError(res, 404, 'Unknown version.');
        }
        const next: ModelState = { ...state, currentId: parsed.id };
        sendJson(res, 200, { ok: true, state: await commit(next) });
        return;
      }

      if (path === '/api/model/undo' && req.method === 'POST') {
        const state = await currentState();
        const index = state.versions.findIndex((version) => version.id === state.currentId);
        if (index <= 0) return sendError(res, 409, 'No previous version to undo to.');
        const next: ModelState = {
          ...state,
          currentId: state.versions[index - 1].id,
        };
        sendJson(res, 200, { ok: true, state: await commit(next) });
        return;
      }

      if (path.startsWith('/api/model/file/') && req.method === 'GET') {
        const id = path.slice('/api/model/file/'.length);
        const state = await currentState();
        const version = versionById(state, id);
        if (!version) return sendError(res, 404, 'Unknown version.');
        const filePath = resolve(versionsDir(), version.file);
        const info = await stat(filePath);
        res.statusCode = 200;
        res.setHeader(
          'content-type',
          version.file.endsWith('.gltf') ? 'model/gltf+json' : 'model/gltf-binary',
        );
        res.setHeader('content-length', String(info.size));
        res.setHeader('cache-control', 'no-store');
        createReadStream(filePath).pipe(res);
        return;
      }

      if (path === '/api/events' && req.method === 'GET') {
        res.statusCode = 200;
        res.setHeader('content-type', 'text/event-stream');
        res.setHeader('cache-control', 'no-cache, no-transform');
        res.setHeader('connection', 'keep-alive');
        res.setHeader('x-accel-buffering', 'no');
        res.flushHeaders();
        res.write(`data: ${JSON.stringify({ type: 'state', state: await currentState() })}\n\n`);
        clients.add(res);
        const heartbeat = setInterval(() => res.write(': ping\n\n'), 25000);
        req.on('close', () => {
          clearInterval(heartbeat);
          clients.delete(res);
        });
        return;
      }

      if (path === '/api/selection' && req.method === 'GET') {
        try {
          const raw = await readFile(selectionPath(), 'utf8');
          sendJson(res, 200, { ok: true, selection: JSON.parse(raw) });
        } catch {
          sendJson(res, 200, { ok: true, selection: null });
        }
        return;
      }

      if (path === '/api/selection' && req.method === 'POST') {
        const body = await readBody(req, 4 * 1024 * 1024);
        let parsed: unknown;
        try {
          parsed = JSON.parse(body.toString('utf8') || 'null');
        } catch {
          return sendError(res, 400, 'Selection must be JSON.');
        }
        if (
          !parsed ||
          typeof parsed !== 'object' ||
          !Array.isArray((parsed as { items?: unknown }).items)
        ) {
          return sendError(res, 400, 'Selection must contain an items array.');
        }
        await ensureDirs();
        const temporary = `${selectionPath()}.tmp`;
        await writeFile(temporary, `${JSON.stringify(parsed, null, 2)}\n`, 'utf8');
        await rename(temporary, selectionPath());
        sendJson(res, 200, {
          ok: true,
          count: (parsed as { items: unknown[] }).items.length,
        });
        return;
      }

      if (path === '/api/health' && req.method === 'GET') {
        const state = await currentState();
        sendJson(res, 200, {
          ok: true,
          dataDir,
          versions: state.versions.length,
          currentId: state.currentId,
        });
        return;
      }

      sendError(res, 404, 'Unknown API route.');
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      sendError(res, 400, message);
    }
  }

  function attach(server: ViteDevServer | PreviewServer): void {
    dataDir = resolve(server.config.root, '.data');
    server.middlewares.use((req, res, next) => {
      if (!(req.url ?? '').startsWith('/api/')) {
        next();
        return;
      }
      void handle(req, res);
    });
  }

  return {
    name: 'car-viewer-model-store',
    configureServer(server) {
      attach(server);
    },
    configurePreviewServer(server) {
      attach(server);
    },
  };
}
