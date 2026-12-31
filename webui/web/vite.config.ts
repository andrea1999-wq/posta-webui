import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { compressedFiles } from './compressedFiles.ts';
import { offlineFiles } from './offlineFiles.ts';
import { filePdf } from './pdfFiles.ts';
import { fontScale } from './scaleFonts.ts';

const root = path.resolve(import.meta.dirname, '..');
const server = `http://127.0.0.1:${process.env.PORTA_SERVER || '8080'}`;

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react(), fontScale(), filePdf(), offlineFiles(), compressedFiles()],
  // Two pages: Posta, and the documentation of its API at /api-docs/, so that Swagger is downloaded only by whoever opens it.
  build: {
    outDir: path.join(root, 'dist/web'),
    emptyOutDir: true,
    sourcemap: false,
    rolldownOptions: {
      input: [path.join(import.meta.dirname, 'index.html'), path.join(import.meta.dirname, 'api-docs/index.html')],
    },
  },
  server: {
    // Only /api and /auth go to the Rust server: the rest is the interface.
    proxy: { '^/api/ws$': { target: server, ws: true }, '^/api/': { target: server }, '^/auth/': { target: server } },
  },
});
