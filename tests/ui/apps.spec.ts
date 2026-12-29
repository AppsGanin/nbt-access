import { test, expect } from "@playwright/test";

const api = "https://api.github.com/repos/**";
const release = {
  draft: false,
  prerelease: false,
  tag_name: "v2026.12.25.154-0d6c4616",
  published_at: "2026-12-25T10:06:54Z",
};

test("catalog loads on demand, handles prereleases and caches by project", async ({
  page,
}) => {
  let count = 0;
  await page.route(api, (route) => {
    count++;
    const url = route.request().url();
    if (url.includes("JayJay3071") || url.includes("hu-craft1")) {
      if (url.endsWith("/latest")) return route.fulfill({ status: 404 });
      return route.fulfill({
        json: url.includes("JayJay3071")
          ? [{ ...release, prerelease: true, tag_name: "v2-beta" }]
          : [],
      });
    }
    return route.fulfill({ json: release });
  });
  await page.goto("/");
  await expect(page.locator("#tab-apps")).toBeVisible();
  expect(count).toBe(0);
  await page.locator("#tab-usb").press("End");
  await expect(page.getByText("v2-beta")).toBeVisible();
  await expect(page.getByText("Предварительный релиз")).toBeVisible();
  await expect(page.getByText("Нет релизов")).toBeVisible();
  await expect(page.getByText(release.tag_name)).toHaveCount(2);
  await page.reload();
  await expect(page.getByText("v2-beta")).toBeVisible();
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await expect(page.getByText("Pre-release")).toBeVisible();
  expect(count).toBe(6);
});

test("stale releases survive outages and update on reconnect", async ({
  page,
}) => {
  await page.addInitScript((item) => {
    localStorage.setItem(
      "nbt-access.release.valinet/nbt-aacp",
      JSON.stringify({ checked: Date.now() - 7200000, item }),
    );
  }, release);
  let online = false;
  await page.route(api, (route) =>
    online
      ? route.fulfill({ json: { ...release, tag_name: "v3" } })
      : route.fulfill({ status: 503 }),
  );
  await page.goto("/");
  await page.locator("#tab-apps").click();
  await expect(page.getByText("Из кэша")).toBeVisible();
  await expect(page.getByText(release.tag_name)).toBeVisible();
  await expect(page.getByText("GitHub недоступен")).toHaveCount(3);
  online = true;
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(page.getByText("v3")).toHaveCount(4);
  await expect(page.getByText("Из кэша")).toHaveCount(0);
});

test("catalog fits desktop window in both languages", async ({ page }) => {
  await page.route(api, (route) =>
    route.fulfill({ json: { ...release, tag_name: "v".repeat(150) } }),
  );
  await page.goto("/");
  await page.locator("#tab-apps").click();
  await expect(page.locator(".app-card strong")).toHaveText(
    Array(4).fill("v".repeat(150)),
  );
  for (const lang of ["RU", "EN"]) {
    await page.getByRole("button", { name: lang, exact: true }).click();
    for (const [width, height] of [
      [760, 580],
      [820, 621],
      [1040, 580],
      [1440, 580],
      [1920, 580],
      [1440, 681],
      [1040, 720],
    ]) {
      await page.setViewportSize({ width, height });
      const overflow = await page
        .locator(".tabs,.tab-panel")
        .evaluateAll((nodes) =>
          nodes.map((el) => [
            el.scrollWidth - el.clientWidth,
            el.scrollHeight - el.clientHeight,
          ]),
        );
      expect(overflow, lang + width).toEqual([
        [0, 0],
        [0, 0],
      ]);
    }
  }
});
test("catalog links to each GitHub repository and its release download page", async ({
  page,
}) => {
  await page.route(api, (route) => route.fulfill({ json: release }));
  await page.goto("/");
  await page.locator("#tab-apps").click();
  const card = page.locator(".app-card").filter({ hasText: "myNBT-iD4-Apps" });
  await expect(card.getByRole("link", { name: /GitHub/ })).toHaveAttribute(
    "href",
    "https://github.com/Kammelleon/myNBT-iD4-Apps",
  );
  await expect(card.getByRole("link", { name: /Скачать/ })).toHaveAttribute(
    "href",
    "https://github.com/Kammelleon/myNBT-iD4-Apps/releases/tag/" +
      encodeURIComponent(release.tag_name),
  );
});

test("GitHub cooldown survives tab changes, reload and reconnect", async ({
  page,
}) => {
  await page.clock.install();
  let requests = 0;
  let limited = true;
  await page.route(api, (route) => {
    requests++;
    return limited
      ? route.fulfill({
          status: 429,
          headers: {
            "retry-after": "90",
            "access-control-expose-headers": "retry-after",
          },
        })
      : route.fulfill({ json: release });
  });
  await page.goto("/");
  await page.locator("#tab-apps").click();
  const limit = page.getByText(/Лимит GitHub до/);
  await expect(limit).toHaveCount(4);
  const initial = requests;
  expect(initial).toBeGreaterThan(0);
  for (let i = 0; i < 2; i++) {
    await page.locator("#tab-usb").click();
    await page.locator("#tab-apps").click();
    await expect(limit).toHaveCount(4);
  }
  await page.reload();
  await expect(limit).toHaveCount(4);
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await page.clock.fastForward(80000);
  await expect(limit).toHaveCount(4);
  expect(requests).toBe(initial);
  limited = false;
  await page.clock.fastForward(15000);
  await expect(page.getByText(release.tag_name)).toHaveCount(4);
  expect(requests).toBe(initial + 4);
});

test("expired cache is visibly checked without moving the card", async ({
  page,
}) => {
  await page.setViewportSize({ width: 760, height: 580 });
  await page.goto("/");
  await page.evaluate(
    (item) =>
      localStorage.setItem(
        "nbt-access.release.valinet/nbt-aacp",
        JSON.stringify({ checked: Date.now() - 7200000, item }),
      ),
    release,
  );
  let finish!: () => void;
  const pending = new Promise<void>((resolve) => {
    finish = resolve;
  });
  await page.route(api, async (route) => {
    await pending;
    await route.fulfill({ json: { ...release, tag_name: "v3" } });
  });
  await page.locator("#tab-apps").click();
  const card = page.locator(".app-card").filter({ hasText: "valinet" });
  await expect(card.getByText("Из кэша")).toBeVisible();
  await expect(card.getByText("Проверяем релизы…")).toBeVisible();
  await expect(card.getByText(release.tag_name)).toBeVisible();
  await expect(card.getByText("Последний релиз")).toHaveCount(0);
  const bounds = await card.boundingBox();
  finish();
  await expect(card.getByText("v3")).toBeVisible();
  await expect(card.getByText("Последний релиз")).toBeVisible();
  await expect(card.getByText("Из кэша")).toHaveCount(0);
  expect(await card.boundingBox()).toEqual(bounds);
});

test("native link failures show a dismissible toast", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (err) => errors.push(err.message));
  await page.route(api, (route) => route.fulfill({ json: release }));
  await page.goto("/");
  await page.locator("#tab-apps").click();
  await expect(page.locator(".app-link")).toHaveCount(8);
  await page.evaluate(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: async (cmd: string) => {
          if (cmd === "open_url" || cmd === "open_github")
            throw Error("Browser unavailable");
        },
      },
    });
  });
  for (const link of [
    page.locator(".app-link").first(),
    page.locator(".app-link").nth(1),
    page.locator(".github-link"),
  ]) {
    await link.click();
    const toast = page.locator(".toast");
    await expect(toast).toHaveText("Не удалось открыть ссылку GitHub");
    await toast.getByRole("button").click();
    await expect(toast).toHaveCount(0);
  }
  expect(errors).toEqual([]);
});

test("secondary 403 without Retry-After blocks online retries", async ({
  page,
}) => {
  let count = 0;
  await page.route(api, (route) => {
    count++;
    return route.fulfill({
      status: 403,
      headers: {
        "x-ratelimit-remaining": "39",
        "access-control-expose-headers": "x-ratelimit-remaining",
      },
      json: { message: "You have exceeded a secondary rate limit." },
    });
  });
  await page.goto("/");
  await page.locator("#tab-apps").click();
  const limit = page.getByText(/Лимит GitHub до/);
  await expect(limit).toHaveCount(4);
  const before = count;
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await page.reload();
  await expect(limit).toHaveCount(4);
  expect(count).toBe(before);
});

test("revalidate latest and prerelease using only the matching ETag", async ({
  page,
  browserName,
}) => {
  const seen: string[] = [];
  await page.route(api, (route) => {
    const req = route.request();
    const url = req.url();
    if (req.method() === "OPTIONS")
      return route.fulfill({
        status: 204,
        headers: {
          "access-control-allow-origin": "*",
          "access-control-allow-headers": "if-none-match",
        },
      });
    const validator = req.headers()["if-none-match"];
    const list = url.includes("?per_page");
    if (validator) {
      seen.push((list ? "list" : "latest") + ":" + validator);
      // Playwright WebKit cannot fulfill a 304 response through route.fulfill.
      // Return the same validated payload instead; the request still proves
      // that the matching ETag was sent back to GitHub.
      if (browserName === "webkit")
        return route.fulfill({
          headers: { "access-control-expose-headers": "etag", etag: validator },
          json: list
            ? [{ ...release, prerelease: true, tag_name: "v2-test" }]
            : release,
        });
      return route.fulfill({ status: 304 });
    }
    if (url.includes("JayJay3071") && !list)
      return route.fulfill({ status: 404 });
    return route.fulfill({
      headers: {
        "access-control-expose-headers": "etag",
        etag: list ? '"preview"' : 'W/"stable"',
      },
      json: list
        ? [{ ...release, prerelease: true, tag_name: "v2-test" }]
        : release,
    });
  });
  await page.goto("/");
  await page.locator("#tab-apps").click();
  await expect(page.locator(".app-card time")).toHaveCount(4);
  await page.evaluate(() => {
    for (const key of Object.keys(localStorage).filter((k) =>
      k.startsWith("nbt-access.release."),
    )) {
      const entry = JSON.parse(localStorage.getItem(key)!);
      localStorage.setItem(
        key,
        JSON.stringify({ ...entry, checked: Date.now() - 7200000 }),
      );
    }
  });
  await page.reload();
  await expect(page.getByText("Последний релиз")).toHaveCount(3);
  await expect(page.getByText("Предварительный релиз")).toHaveCount(1);
  await expect(page.getByText("v2-test")).toHaveCount(1);
  expect(seen.sort()).toEqual([
    ...Array(3).fill('latest:W/"stable"'),
    'list:"preview"',
  ]);
});

test("clean expired, corrupt and removed catalog items without deleting preferences", async ({
  page,
}) => {
  await page.addInitScript((item) => {
    const entry = JSON.stringify({ checked: Date.now() - 8 * 86400000, item });
    localStorage.setItem("nbt-access.release.valinet/nbt-aacp", entry);
    localStorage.setItem("nbt-access.release.removed/repo", entry);
    localStorage.setItem("nbt-access.release.hu-craft1/NBTmonitor", "bad-json");
    localStorage.setItem("nbt-access.language", "en");
  }, release);
  await page.goto("/");
  await expect(page.locator("#tab-apps")).toContainText("Apps");
  expect(
    await page.evaluate(() =>
      Object.keys(localStorage).filter((k) =>
        k.startsWith("nbt-access.release."),
      ),
    ),
  ).toEqual([]);
});
