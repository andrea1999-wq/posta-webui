import { defineConfig } from 'vitest/config';

// Prove del programma Rust contro un vero server IMAP/SMTP di prova.
export default defineConfig({
  test: { include: ['motore/prove/server/**/*.test.ts'], globalSetup: ['motore/prove/server/preparazione.ts'], environment: 'node', testTimeout: 60_000, hookTimeout: 120_000, fileParallelism: false },
});
