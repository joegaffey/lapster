import { defineConfig } from 'vite';
import { modelStorePlugin } from './server/model-store';

export default defineConfig({
  plugins: [modelStorePlugin()],
  server: {
    host: '0.0.0.0',
    port: 3000,
    strictPort: true,
  },
  preview: {
    host: '0.0.0.0',
    port: 3000,
    strictPort: true,
  },
});
