import { defineConfig } from "@playwright/test";

import shared from "./playwright.config.mjs";

// The editor as a Worker serves it: `npm run worker`, once `just worker --build`
// made the Worker, and `npm ci` in deploy/worker/tests its runtime.
export default defineConfig(shared, { testIgnore: [], testMatch: "worker.spec.mjs" });
