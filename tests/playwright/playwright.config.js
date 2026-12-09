// Playwright configuration for the Qubit Studio acceptance test.
//
// The Studio is started as a real process on loopback with a fixed test token.
// Build the launcher first: cargo build -p qubit-studio
const path = require("node:path");

const binary = process.env.QUBIT_BIN
  ? path.resolve(process.env.QUBIT_BIN)
  : path.resolve(__dirname, "../../target/debug/qubit");
const port = process.env.QUBIT_TEST_PORT || "7393";
const token = "playwright-token";

module.exports = {
  testDir: ".",
  testMatch: "studio.spec.js",
  timeout: 45000,
  expect: { timeout: 20000 },
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    headless: true,
    viewport: { width: 1440, height: 980 },
    actionTimeout: 15000,
  },
  webServer: {
    command: `"${binary}"`,
    url: `http://127.0.0.1:${port}/api/health?token=${token}`,
    reuseExistingServer: false,
    timeout: 30000,
    env: {
      QUBIT_PORT: port,
      QUBIT_TOKEN: token,
      QUBIT_NO_OPEN: "1",
    },
  },
};
