import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const root = path.resolve(import.meta.dirname, '..');
const server = `http://127.0.0.1:${process.env.PORTA_SERVER || '8080'}`;

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react()],
  build: { outDir: path.join(root, 'dist/web'), emptyOutDir: true, sourcemap: false },
  server: {
    // Solo /api e /auth vanno al server in Rust: il resto è l'interfaccia.
    proxy: { '^/api/ws$': { target: server, ws: true }, '^/api/': { target: server }, '^/auth/': { target: server } },
  },
});
