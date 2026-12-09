import { cpSync, existsSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const source = join(here, '..', 'node_modules', 'three', 'examples', 'jsm', 'libs', 'draco', 'gltf');
const target = join(here, '..', 'public', 'draco');

if (!existsSync(source)) {
  console.warn('[car-model-lab] Draco decoder source not found; Draco models will not load.');
  process.exit(0);
}

mkdirSync(target, { recursive: true });
cpSync(source, target, { recursive: true });
console.log('[car-model-lab] Copied Draco decoder to public/draco.');
