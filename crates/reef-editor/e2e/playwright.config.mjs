import { defineConfig } from "@playwright/test";

// Each test starts a server of its own on a port of its own. One browser: the
// headless shell of Chromium, which is all CI installs.
export default defineConfig({
  testDir: "tests",
  // It needs a Worker that is built, and has a config of its own.
  testIgnore: "worker.spec.mjs",
  timeout: 30_000,
  workers: process.env.CI ? 2 : 1,
  forbidOnly: Boolean(process.env.CI),
  reporter: "list",
  use: {
    browserName: "chromium",
    trace: "retain-on-failure",
  },
});
