import { defineConfig, devices } from '@playwright/test';

// Not the app's own dev port, so tests can run beside `tauri dev`.
const PORT = 1431;

export default defineConfig({
  testDir: 'e2e',
  testMatch: '*.spec.ts',
  outputDir: 'test-results',
  // One browser at a time: the PC is shared with other agents.
  workers: 1,
  reporter: 'list',
  use: {
    baseURL: `http://localhost:${PORT}`,
    // The Edge already on the PC, which runs the same engine as the app's
    // WebView2. Always headless: no window ever opens.
    ...devices['Desktop Edge'],
    channel: 'msedge',
    headless: true,
    viewport: { width: 1200, height: 800 },
    deviceScaleFactor: 1,
    // WebGL without a GPU window.
    launchOptions: {
      args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
    },
  },
  webServer: {
    command: `npx vite --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}/e2e/harness.html`,
    reuseExistingServer: false,
  },
});
