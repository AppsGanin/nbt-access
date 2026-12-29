import { test, expect, type Page } from "@playwright/test";
import { drive } from "../volumes";
import type { Volume } from "../../src/useSnapshot";

declare global {
  interface Window {
    mock: {
      drives: Volume[];
      calls: string[];
      fail: boolean;
      link?: import("../../src/types/devices").Link;
      error?: string;
      networkDuringCheck?: boolean;
      pauseRead?: boolean;
      releaseRead?: () => void;
      busyAfterTimeout?: boolean;

      denied?: boolean;
      adapters?: import("../../src/types/devices").Adapter[];
      emit: (name: string, payload?: string) => void;
      success?: () => void;
      finish?: () => void;
    };
    isTauri: boolean;
    __TAURI_INTERNALS__: unknown;
  }
}
const a = drive("ALPHA"),
  b = { ...drive("BETA"), scheme: "MBR", fs: "FAT32", patch_ready: true };
async function open(page: Page, drives: Volume[]) {
  await page.addInitScript((initial) => {
    const handlers = new Map<string, number>(),
      callbacks: ((event: { payload?: string }) => void)[] = [];
    const m = (window.mock = {
      drives: initial,
      calls: [] as string[],
      fail: false,
      emit: (name: string, payload?: string) =>
        callbacks[handlers.get(name) ?? -1]?.({ payload }),
    } as Window["mock"]);
    Object.assign(window, {
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
    window.isTauri = true;
    // Synthetic inventory only. No native IPC, hardware, or network access.
    window.__TAURI_INTERNALS__ = {
      transformCallback: (fn: (typeof callbacks)[number]) =>
        callbacks.push(fn) - 1,
      unregisterCallback: () => {},
      invoke: async (cmd: string, args: { event: string; handler: number }) => {
        m.calls.push(cmd);
        if (cmd === "plugin:event|listen") {
          handlers.set(args.event, args.handler);
          return args.handler;
        }
        if (cmd === "device_access") {
          if (m.error === "permission_denied") throw m.error;
          if (m.networkDuringCheck) m.emit("inventory-dirty", "adapters");
          if (m.denied) throw "permission_denied";
          return "ready";
        }
        if (cmd === "snapshot") {
          if (m.pauseRead) {
            m.pauseRead = false;
            await new Promise<void>((resolve) => {
              m.releaseRead = resolve;
            });
          }
          if (m.fail) throw m.error ?? Error("Read error");
          return {
            link:
              m.link ?? (m.adapters?.some((a) => a.local) ? "local" : "absent"),
            revision: String(m.calls.length),
            os: "test",
            adapters: structuredClone(m.adapters ?? []),
            volumes: structuredClone(m.drives),
          };
        }
        if (cmd === "format_volume" || cmd === "eject_volume") {
          if (m.busyAfterTimeout) {
            m.fail = true;
            throw "timeout";
          }
          if (m.error) throw m.error;
          return new Promise((resolve, reject) => {
            m.success = () => resolve("OK");
            m.finish = () => reject("media_changed");
          });
        }
        if (cmd === "set_language" || cmd.startsWith("plugin:event|")) return 1;
        throw new Error("Unexpected operation: " + cmd);
      },
    };
  }, drives);
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Съёмные тома" }),
  ).toBeVisible();
}
async function replace(page: Page, drives: Volume[]) {
  await page.evaluate((items) => {
    window.mock.drives = items;
    window.dispatchEvent(new Event("focus"));
  }, drives);
}
const prepare = (page: Page) =>
  page.getByRole("button", { name: "Подготовить USB", exact: true });
test("two drives: state and actions follow the selected one", async ({
  page,
}) => {
  await open(page, [a, b]);
  const select = page.getByRole("combobox");
  await expect(select).toHaveValue("");
  await expect(prepare(page)).toBeDisabled();
  await select.selectOption({ label: "ALPHA · /Volumes/ALPHA" });
  await expect(page.locator(".side-title")).toHaveText(
    "Флешка не подготовлена",
  );
  await expect(page.getByText("USB готов", { exact: true })).toHaveCount(0);
  await select.selectOption({ label: "BETA · /Volumes/BETA" });
  await expect(page.locator(".status")).toContainText("USB готов");
  await replace(page, [a]);
  await expect(select).toHaveValue("");
  await expect(prepare(page)).toBeDisabled();
});
test("a matching file does not certify GPT or exFAT", async ({ page }) => {
  await open(page, [{ ...a, patch_ready: true }]);
  await expect(page.locator(".status")).toContainText("не подтверждены");
  await expect(page.locator(".side-title")).toHaveText(
    "Флешка не подготовлена",
  );
});
test("replacement at same path invalidates the open confirmation", async ({
  page,
}) => {
  await open(page, [a]);
  await prepare(page).click();
  const dialog = page.getByRole("dialog");
  for (const part of [a.name, a.path, "test-ALPHA", "8 ГБ", "exFAT", "GPT"])
    await expect(dialog).toContainText(part);
  const submit = dialog.getByRole("button", { name: "Перезаписать" });
  await expect(submit).toBeDisabled();
  await dialog.getByRole("checkbox").check();
  await expect(submit).toBeEnabled();
  await replace(page, [{ ...b, path: a.path }]);
  await expect(dialog).toHaveCount(0);
  await expect(prepare(page)).toBeDisabled();
  expect(await page.evaluate(() => window.mock.calls)).not.toContain(
    "format_volume",
  );
});
test("disconnect during a pending operation never transfers success to another disk", async ({
  page,
}) => {
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Перезаписать" }).click();
  await page.waitForFunction(() => !!window.mock.finish);
  await page.evaluate((other) => {
    window.mock.drives = [other];
    window.mock.finish?.();
  }, b);
  await expect(page.getByRole("combobox")).toHaveValue("");
  await expect(prepare(page)).toBeDisabled();
  await expect(page.locator(".side-title")).toHaveText(
    "Флешка не подготовлена",
  );
  await expect(page.getByRole("dialog")).toHaveCount(0);
});
test("stale snapshot blocks erase and recovery re-enables it", async ({
  page,
}) => {
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.evaluate(() => {
    window.mock.fail = true;
    window.dispatchEvent(new Event("focus"));
  });
  await expect(prepare(page)).toBeDisabled();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.evaluate(() => {
    window.mock.fail = false;
    window.dispatchEvent(new Event("focus"));
  });
  await expect(prepare(page)).toBeEnabled();
  await prepare(page).click();
  await expect(page.getByRole("checkbox")).not.toBeChecked();
});
test("hidden window suspends inventory and resumes on visibility", async ({
  page,
}) => {
  await page.clock.install();
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  const samples = () =>
    page.evaluate(
      () => window.mock.calls.filter((c) => c === "snapshot").length,
    );
  const before = await samples();
  await page.evaluate(() => {
    Object.defineProperty(document, "hidden", {
      value: true,
      configurable: true,
    });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await page.clock.fastForward(6500);
  expect(await samples()).toBe(before);
  await page.evaluate(() => {
    Reflect.deleteProperty(document, "hidden");
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(await samples()).toBe(before + 1);
});
test("language and compact layout", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 580 });
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Prepare USB", exact: true }),
  ).toBeVisible();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await expect(page.locator("header")).not.toContainText(/\d+\.\d+\.\d+/);
});
test("disconnect during eject does not select a replacement", async ({
  page,
}) => {
  await open(page, [b]);
  await expect(page.locator(".status")).toContainText("USB готов");
  await page.getByRole("button", { name: "Что дальше?" }).click();
  await page.getByRole("button", { name: "Извлечь флешку" }).click();
  await page.waitForFunction(() => !!window.mock.finish);
  await page.evaluate((other) => {
    window.mock.drives = [other];
    window.mock.finish?.();
  }, a);
  await expect(page.getByRole("combobox")).toHaveValue("");
  await expect(prepare(page)).toBeDisabled();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      window.mock.calls.filter((cmd) => cmd === "eject_volume"),
    ),
  ).toHaveLength(1);
});
test("same names remain distinct, unplug and reconnect invalidate consent", async ({
  page,
}) => {
  await open(page, [a, { ...b, name: a.name }]);
  const select = page.getByRole("combobox");
  await select.selectOption({ label: "ALPHA · /Volumes/ALPHA" });
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.evaluate(() => {
    window.mock.drives = [];
    window.mock.emit("inventory-dirty", "volumes");
  });
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.evaluate((item) => {
    window.mock.drives = [item];
    window.mock.emit("inventory-dirty", "volumes");
  }, a);
  await expect(select).toHaveValue("");
  await expect(prepare(page)).toBeDisabled();
});
async function confirmErase(page: Page) {
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Перезаписать" }).click();
}
test("permission denial blocks the operation", async ({ page }) => {
  await open(page, [a]);
  await page.evaluate(() => {
    window.mock.denied = true;
  });
  await confirmErase(page);
  await expect(page.getByRole("alert")).toContainText("Недостаточно прав");
  expect(await page.evaluate(() => window.mock.calls)).not.toContain(
    "format_volume",
  );
});
test("double submit and blocked close while busy", async ({ page }) => {
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Перезаписать" }).evaluate((el) => {
    (el as HTMLButtonElement).click();
    (el as HTMLButtonElement).click();
  });
  await page.waitForFunction(() => !!window.mock.finish);
  await expect(prepare(page)).toHaveAttribute("aria-busy", "true");
  await page.evaluate(() => window.mock.emit("usb-close-blocked"));
  await expect(page.getByRole("alert")).toContainText("Дождитесь окончания");
  expect(
    await page.evaluate(() =>
      window.mock.calls.filter((c) => c === "format_volume"),
    ),
  ).toHaveLength(1);
  await page.evaluate(() => window.mock.finish?.());
  await expect(prepare(page)).toBeEnabled();
});
test("local adapter changes and loss", async ({ page }) => {
  await open(page, []);
  await page.getByRole("tab", { name: /Перезагрузка/ }).click();
  await page.evaluate(() => {
    window.mock.adapters = [
      { name: "Ethernet", address: "169.254.8.9/16", local: true },
    ];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(page.getByText("ENET подключён", { exact: true })).toBeVisible();
  await page.evaluate(() => {
    window.mock.adapters = [
      { name: "Ethernet", address: "169.254.8.10/16", local: true },
    ];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(page.locator(".info strong")).toContainText("169.254.8.10/16");
  await page.evaluate(() => {
    window.mock.adapters = [];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(
    page.getByText("ENET не подключён", { exact: true }),
  ).toBeVisible();
});
test("sleep gap causes refresh, ordinary idle time does not", async ({
  page,
}) => {
  await page.clock.install();
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  const count = () =>
    page.evaluate(
      () => window.mock.calls.filter((c) => c === "snapshot").length,
    );
  const start = await count();
  await page.clock.runFor(12000);
  expect(await count()).toBe(start);
  await page.evaluate(() => {
    window.mock.drives = [];
  });
  await page.clock.fastForward(60000);
  await expect(prepare(page)).toBeDisabled();
  expect(await count()).toBe(start + 1);
});
test("success toast disappears without moving controls", async ({ page }) => {
  await page.clock.install();
  await open(page, [b]);
  await page.getByRole("button", { name: "Что дальше?" }).click();
  await page.getByRole("button", { name: "Извлечь флешку" }).click();
  await page.waitForFunction(() => !!window.mock.success);
  await page.evaluate(() => {
    window.mock.drives = [];
    window.mock.success?.();
  });
  await expect(page.locator(".toast")).toBeVisible();
  const bounds = await prepare(page).boundingBox();
  await page.clock.runFor(4000);
  await expect(page.locator(".toast")).toHaveCount(0);
  expect(await prepare(page).boundingBox()).toEqual(bounds);
});
for (const deviceScaleFactor of [1.25, 1.5, 2]) {
  test.describe("scale " + deviceScaleFactor, () => {
    test.use({ deviceScaleFactor, viewport: { width: 760, height: 580 } });
    test("long names in both languages", async ({ page }) => {
      await open(page, [
        { ...a, name: "Очень длинное имя накопителя ".repeat(20) },
      ]);
      for (const lang of ["RU", "EN"]) {
        await page.getByRole("button", { name: lang, exact: true }).click();
        await expect(page.locator(".info strong")).toBeVisible();
        expect(
          await page.evaluate(
            () =>
              document.documentElement.scrollWidth <= innerWidth &&
              document.querySelector(".panel")!.scrollWidth <=
                document.querySelector(".panel")!.clientWidth,
          ),
        ).toBe(true);
        await expect(
          page.locator(".tool-row .action").first(),
        ).toBeInViewport();
      }
    });
  });
}
test("waking invalidates a prior erase confirmation on the same volume", async ({
  page,
}) => {
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.evaluate(() => window.mock.emit("inventory-dirty", "wake"));
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await prepare(page).click();
  await expect(page.getByRole("checkbox")).not.toBeChecked();
});
async function hide(page: Page, hidden: boolean) {
  await page.evaluate((h) => {
    if (h)
      Object.defineProperty(document, "hidden", {
        value: true,
        configurable: true,
      });
    else Reflect.deleteProperty(document, "hidden");
    document.dispatchEvent(new Event("visibilitychange"));
  }, hidden);
}
test("a hidden window cannot keep consent even when the same drive returns", async ({
  page,
}) => {
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await hide(page, true);
  await page.evaluate((item) => {
    window.mock.drives = [];
    window.mock.emit("inventory-dirty", "volumes");
    window.mock.drives = [item];
    window.mock.emit("inventory-dirty", "volumes");
  }, a);
  await hide(page, false);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await prepare(page).click();
  await expect(page.getByRole("checkbox")).not.toBeChecked();
  expect(await page.evaluate(() => window.mock.calls)).not.toContain(
    "format_volume",
  );
});
test("transient read failures retry with bounded backoff and stop after recovery", async ({
  page,
}) => {
  await page.clock.install();
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  const reads = () =>
    page.evaluate(
      () => window.mock.calls.filter((k) => k === "snapshot").length,
    );
  await page.evaluate(() => {
    window.mock.fail = true;
    window.mock.emit("inventory-dirty", "volumes");
  });
  await expect(prepare(page)).toBeDisabled();
  for (const ms of [1000, 3000, 5000, 15000, 30000, 30000]) {
    const base = await reads();
    await page.clock.runFor(ms);
    expect(await reads()).toBe(base + 1);
  }
  await page.evaluate(() => {
    window.mock.fail = false;
  });
  await page.clock.runFor(30000);
  await expect(prepare(page)).toBeEnabled();
  const base = await reads();
  await page.clock.runFor(61000);
  expect(await reads()).toBe(base);
});
test("network controls fail closed on stale inventory", async ({ page }) => {
  await open(page, []);
  await page.getByRole("tab", { name: /Перезагрузка/ }).click();
  await page.evaluate(() => {
    window.mock.adapters = [
      { name: "Ethernet", address: "169.254.1.1/16", local: true },
    ];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(page.getByText("ENET подключён", { exact: true })).toBeVisible();
  await page.evaluate(() => {
    window.mock.fail = true;
    window.mock.adapters = [];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(page.getByText("ENET подключён", { exact: true })).toHaveCount(
    0,
  );
  await expect(page.locator(".tool-row .action").first()).toBeDisabled();
});
test("no periodic network checks in hidden window", async ({ page }) => {
  await page.clock.install();
  await open(page, []);
  await page.getByRole("tab", { name: /Перезагрузка/ }).click();
  await page.evaluate(() => {
    window.mock.adapters = [
      { name: "Ethernet", address: "169.254.1.1/16", local: true },
    ];
    window.mock.emit("inventory-dirty", "adapters");
  });
  await expect(page.getByText("ENET подключён", { exact: true })).toBeVisible();
  await hide(page, true);
  const calls = () =>
    page.evaluate(() =>
      window.mock.calls.filter((c) => !c.startsWith("plugin:")),
    );
  const base = await calls();
  await page.clock.runFor(32000);
  expect(await calls()).toEqual(base);
});
test("Wi-Fi with link-local address is not a wired connection", async ({
  page,
}) => {
  await open(page, []);
  await page.evaluate(() => {
    window.mock.adapters = [
      { name: "Wi-Fi", address: "169.254.1.1/16", local: true },
    ];
    window.mock.link = "absent";
    window.mock.emit("inventory-dirty", "adapters");
  });
  await page.getByRole("tab", { name: /Перезагрузка/ }).click();
  await expect(
    page.getByText("ENET не подключён", { exact: true }),
  ).toBeVisible();
  await expect(page.locator(".tool-row .action").first()).toBeDisabled();
});
for (const [error, expected] of [
  ["permission_denied", "Недостаточно прав"],
  ["device_busy", "Накопитель занят"],
  ["timeout", "вовремя"],
  ["missing_tool", "Системная утилита"],
  ["cancelled", "Отменено"],
]) {
  test(
    "eject dialog retains " + error + " after toast expires",
    async ({ page }) => {
      await page.clock.install();
      await open(page, [b]);
      await page.getByRole("button", { name: "Что дальше?" }).click();
      await page.evaluate((code) => {
        window.mock.error = code;
      }, error);
      await page.getByRole("button", { name: "Извлечь флешку" }).click();
      const alert = page.getByRole("dialog").getByRole("alert");
      await expect(alert).toContainText(expected);
      await page.clock.runFor(8100);
      await expect(alert).toBeVisible();
      await expect(page.locator(".toast")).toHaveCount(0);
    },
  );
}
test("cable, address and ambiguous Ethernet states block actions", async ({
  page,
}) => {
  await open(page, []);
  await page.getByRole("tab", { name: /Перезагрузка/ }).click();
  for (const [link, text] of [
    ["disconnected", "Нет связи по кабелю"],
    ["waiting", "Ожидание IP-адреса"],
    ["ambiguous", "Несколько подключений Ethernet"],
  ] as const) {
    await page.evaluate((state) => {
      window.mock.link = state;
      window.mock.emit("inventory-dirty", "adapters");
    }, link);
    await expect(page.getByText(text, { exact: true })).toBeVisible();
    await expect(page.locator(".tool-row .action").first()).toBeDisabled();
  }
});
test("hidden window suspends retries and refreshes on return", async ({
  page,
}) => {
  await page.clock.install();
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  await page.evaluate(() => {
    window.mock.fail = true;
    window.mock.emit("inventory-dirty", "all");
  });
  await expect(prepare(page)).toBeDisabled();
  await hide(page, true);
  const reads = () =>
    page.evaluate(
      () => window.mock.calls.filter((k) => k === "snapshot").length,
    );
  const count = await reads();
  await page.clock.runFor(45000);
  expect(await reads()).toBe(count);
  await page.evaluate(() => {
    window.mock.fail = false;
  });
  await hide(page, false);
  await expect(prepare(page)).toBeEnabled();
  expect(await reads()).toBe(count + 1);
});
async function guide(page: Page) {
  await open(page, [b]);
  await page.getByRole("button", { name: "Что дальше?" }).click();
}
const ejectButton = (page: Page) =>
  page.getByRole("button", { name: "Извлечь флешку" });
test("network event does not invalidate eject preflight", async ({ page }) => {
  await guide(page);
  await page.evaluate(() => (window.mock.networkDuringCheck = true));
  await ejectButton(page).click();
  await page.waitForFunction(() => !!window.mock.success);
  expect(
    await page.evaluate(() =>
      window.mock.calls.filter((k) => k === "eject_volume"),
    ),
  ).toHaveLength(1);
  await page.evaluate(() => window.mock.success?.());
});
test("consent is revoked when displayed disk details change", async ({
  page,
}) => {
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.evaluate(() => {
    window.mock.drives[0].name = "OTHER";
    window.mock.drives[0].fs = "FAT32";
    window.mock.emit("inventory-dirty", "volumes");
  });
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await prepare(page).click();
  await expect(page.getByRole("checkbox")).not.toBeChecked();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});
test("slow snapshot with new free space does not swallow eject", async ({
  page,
}) => {
  await guide(page);
  await page.evaluate(() => {
    window.mock.pauseRead = true;
    window.mock.drives[0].free--;
    window.mock.emit("inventory-dirty", "volumes");
  });
  await page.waitForFunction(() => !!window.mock.releaseRead);
  await ejectButton(page).click();
  await page.evaluate(() => window.mock.releaseRead?.());
  await page.waitForFunction(() => !!window.mock.success);
  await page.evaluate(() => window.mock.success?.());
});
test("inserting another volume preserves the selected disk error", async ({
  page,
}) => {
  await guide(page);
  await page.evaluate(() => (window.mock.error = "device_busy"));
  await ejectButton(page).click();
  const error = page.getByRole("dialog").getByRole("alert");
  await expect(error).toContainText("Накопитель занят");
  await replace(page, [a, b]);
  await expect(page.locator("select option")).toHaveCount(2);
  await expect(error).toContainText("Накопитель занят");
});
test("busy inventory after timeout keeps warning and blocks retry", async ({
  page,
}) => {
  await page.clock.install();
  await guide(page);
  await page.evaluate(() => (window.mock.busyAfterTimeout = true));
  await ejectButton(page).click();
  await page.clock.runFor(16000);
  await expect(page.getByRole("dialog").getByRole("alert")).toContainText(
    "вовремя",
  );
  await expect(ejectButton(page)).toHaveCount(0);
});
test("focus and visibility request a single refresh", async ({ page }) => {
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  const reads = () =>
    page.evaluate(
      () => window.mock.calls.filter((k) => k === "snapshot").length,
    );
  const n = await reads();
  await hide(page, true);
  await hide(page, false);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await page.evaluate(
    () => new Promise<void>((r) => requestAnimationFrame(() => r())),
  );
  expect(await reads()).toBe(n + 1);
});
test("changing language leaves device inventory untouched", async ({
  page,
}) => {
  await open(page, [a]);
  await expect(prepare(page)).toBeEnabled();
  const reads = () =>
    page.evaluate(
      () => window.mock.calls.filter((k) => k === "snapshot").length,
    );
  const n = await reads();
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Prepare USB", exact: true }),
  ).toBeVisible();
  expect(await reads()).toBe(n);
});
test("unavailable disk explains partition restriction in both languages", async ({
  page,
}) => {
  await open(page, [{ ...a, target: null, issue: "partitions" }]);
  await expect(prepare(page)).toHaveAttribute("title", /одним разделом/);
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Prepare USB", exact: true }),
  ).toHaveAttribute("title", /one partition/);
});
test("successful format reselects the reformatted volume and opens the guide", async ({
  page,
}) => {
  if (!a.target) throw new Error("test drive without target");
  const formatted = {
    ...a,
    name: "NBTUSB",
    path: "/Volumes/NBTUSB",
    fs: "FAT32",
    scheme: "MBR",
    patch_ready: true,
    target: { ...a.target, device: "test-NBTUSB", identity: "id-NBTUSB" },
  };
  await open(page, [a]);
  await prepare(page).click();
  await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Перезаписать", exact: true }).click();
  await page.waitForFunction(() => !!window.mock.success);
  await page.evaluate((next) => {
    window.mock.drives = [next];
    window.mock.success?.();
  }, formatted);
  await expect(page.locator(".status")).toContainText("USB готов");
  await expect(page.getByRole("dialog")).toContainText("После подготовки USB");
});
test("status rows align at the same height across tabs", async ({ page }) => {
  await open(page, [a]);
  const statusTop = async () => {
    const box = await page.locator(".tab-panel .status").first().boundingBox();
    if (!box) throw new Error("status is not visible");
    return Math.round(box.y);
  };
  const usb = await statusTop();
  await page.getByRole("tab", { name: /Перезагрузка NBT/ }).click();
  await expect.poll(statusTop).toBe(usb);
  await page.getByRole("tab", { name: /Проверка SSH/ }).click();
  await expect.poll(statusTop).toBe(usb);
});

test("inventory timeout details change language without a new snapshot", async ({
  page,
}) => {
  await page.clock.install();
  await open(page, [a]);
  await page.evaluate(() => {
    window.mock.fail = true;
    window.mock.error = "inventory_timeout";
    window.mock.emit("inventory-dirty", "all");
  });
  const button = page.locator(".heading .indicator button");
  await expect(button).toHaveAttribute("title", /Превышено время/);
  const count = () =>
    page.evaluate(
      () => window.mock.calls.filter((c) => c === "snapshot").length,
    );
  const before = await count();
  await page.getByRole("button", { name: "EN", exact: true }).click();
  await expect(button).toHaveAttribute("title", /Device refresh timed out/);
  expect(await count()).toBe(before);
  await button.click();
  await expect(page.getByRole("dialog")).toContainText(
    "Device refresh timed out",
  );
});

test("ENET down and back up with unchanged name and address", async ({
  page,
}) => {
  await open(page, []);
  await page.locator("#tab-nbt").click();
  async function change(connected: boolean) {
    await page.evaluate((up) => {
      window.mock.adapters = [
        { name: "en7", address: "169.254.8.9/16", local: true },
      ];
      window.mock.link = up ? "local" : "disconnected";
      window.mock.emit("inventory-dirty", "adapters");
    }, connected);
  }
  await change(true);
  await expect(page.locator(".info strong")).toContainText("169.254.8.9");
  await change(false);
  await expect(page.getByText("Нет связи по кабелю")).toBeVisible();
  await expect(page.locator(".info strong")).toHaveCount(0);
  await expect(page.locator(".tool-row .action").first()).toBeDisabled();
  await change(true);
  await expect(page.locator(".info strong")).toContainText("169.254.8.9");
});
