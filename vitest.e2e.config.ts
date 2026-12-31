import { defineConfig } from 'vitest/config';

// Tests of the Rust program against a real test IMAP/SMTP server.
export default defineConfig({
  test: {
    include: ['server/tests/e2e/**/*.test.ts'],
    globalSetup: ['server/tests/e2e/setup.ts'],
    environment: 'node',
    testTimeout: 60_000,
    hookTimeout: 120_000,
    fileParallelism: false,
  },
});
