const { defineConfig } = require('@playwright/test');

module.exports = defineConfig({
  testDir: './tests/ui',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  workers: 2,
  use: {
    browserName: 'chromium',
    // PW_CHANNEL=chromium runs the suite without Edge (for example on Linux or macOS).
    channel: process.env.PW_CHANNEL === 'chromium' ? undefined : process.env.PW_CHANNEL || (process.env.CI ? undefined : 'msedge'),
    headless: true,
    trace: 'retain-on-failure',
  },
});
