import { defineConfig } from "@playwright/test";
import { existsSync } from "node:fs";
const localChrome =
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const baseURL = "http://127.0.0.1:1439";
const webkit = process.env.NBT_BROWSER === "webkit";
export default defineConfig({
  testDir: "./tests/ui",
  use: {
    baseURL,
    browserName: webkit ? "webkit" : "chromium",
    locale: "ru-RU",
    viewport: { width: 1040, height: 720 },
    launchOptions:
      !webkit && !process.env.CI && existsSync(localChrome)
        ? { executablePath: localChrome }
        : {},
  },
  webServer: {
    command: "npm run dev -- --host 127.0.0.1 --port 1439",
    url: baseURL,
    reuseExistingServer: false,
  },
  workers: 1,
});
