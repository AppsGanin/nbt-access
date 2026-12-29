import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "@tauri-apps/api/core";
import type { Scope } from "../services/tauri";

// The clock detects suspended WebViews. It does not poll devices.
export function useDevicePolling(tick: (scope: Scope) => void) {
  useEffect(() => {
    let disposed = false,
      retry: number | undefined,
      last = Date.now();
    const update = (scope: Scope = "all") => {
      if (!disposed && !document.hidden) tick(scope);
    };
    const wake = () => {
      window.dispatchEvent(new Event("inventory-resumed"));
      last = Date.now();
      update();
    };
    let resumedAt = -Infinity;
    let previousEvent: string | undefined;
    const resume = (event?: Event) => {
      if (document.hidden) {
        resumedAt = -Infinity;
        previousEvent = undefined;
        return;
      }
      if (event?.type === "visibilitychange" || event?.type === "focus") {
        if (
          previousEvent &&
          previousEvent !== event.type &&
          Date.now() - resumedAt < 120
        ) {
          previousEvent = undefined;
          return;
        }
        previousEvent = event.type;
        resumedAt = Date.now();
      }
      if (Date.now() - last > 7500) return wake();
      last = Date.now();
      update();
    };
    const stop = isTauri()
      ? listen<Scope | "wake">("inventory-dirty", (e) =>
          e.payload === "wake" ? wake() : update(e.payload),
        )
      : undefined;
    if (stop)
      void stop.then(
        () => resume(),
        () => {
          if (!disposed) {
            resume();
            retry = window.setInterval(resume, 30000);
          }
        },
      );
    else resume();
    const timer = window.setInterval(() => {
      const now = Date.now();
      if (now - last > 7500 || now < last) wake();
      last = now;
    }, 2500);
    document.addEventListener("visibilitychange", resume);
    for (const name of ["pageshow", "focus", "online", "offline"])
      window.addEventListener(name, resume);
    return () => {
      disposed = true;
      window.clearInterval(timer);
      window.clearInterval(retry);
      void stop?.then((fn) => fn()).catch(() => {});
      document.removeEventListener("visibilitychange", resume);
      for (const name of ["pageshow", "focus", "online", "offline"])
        window.removeEventListener(name, resume);
    };
  }, [tick]);
}
