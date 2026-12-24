import { defineConfig } from "@playwright/test";

// Tests of the interface in a browser, with a simulated backend.
export default defineConfig({
  testDir: "tests/ui",
  fullyParallel: true,
  timeout: 15_000,
  reporter: "list",
  use: {
    baseURL: "http://127.0.0.1:4173",
    locale: "de-DE",
    viewport: { width: 1400, height: 900 },
  },
  webServer: {
    command: "npm run build && npm run preview -- --host 127.0.0.1 --port 4173 --strictPort",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: true,
  },
});
