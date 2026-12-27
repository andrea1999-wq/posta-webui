import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { offlineFiles } from './offlineFiles.ts';
import { filePdf } from './pdfFiles.ts';
import { scalaCaratteri } from './scaleFonts.ts';

const root = path.resolve(import.meta.dirname, '..');
const server = `http://127.0.0.1:${process.env.PORTA_SERVER || '8080'}`;

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react(), scalaCaratteri(), filePdf(), offlineFiles()],
  build: { outDir: path.join(root, 'dist/web'), emptyOutDir: true, sourcemap: false },
  server: {
    // Only /api and /auth go to the Rust server: the rest is the interface.
    proxy: { '^/api/ws$': { target: server, ws: true }, '^/api/': { target: server }, '^/auth/': { target: server } },
  },
});
