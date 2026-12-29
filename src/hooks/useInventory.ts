import { useUsb } from "./useUsb";
import {
  mergeDelta,
  readDevices,
  errorKey,
  type Scope,
} from "../services/tauri";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";
import { useI18n } from "../i18n";
import type { Snapshot, Result } from "../useSnapshot";
import {
  sameMedia,
  selectedVolume,
  unchangedDrive,
  volumeKey,
} from "./volumes";
import { useDevicePolling } from "./useDevicePolling";

export function useInventory(
  lock: { current: boolean },
  setResults: Dispatch<SetStateAction<Record<string, Result>>>,
  formatSucceeded: { current: boolean },
) {
  const { lang } = useI18n();
  const { selected, setSelected, reconcile } = useUsb();
  const selection = useRef(selected);
  selection.current = selected;
  const revision = useRef<string | null>(null);
  const queued = useRef<Scope | null>(null);
  const [data, setData] = useState<Snapshot>();
  // snapshot and device operations share a non-blocking mutex in Rust.
  // Never send two IPC requests concurrently or disable the UI for polling.
  const reading = useRef<Promise<void> | null>(null);
  const previous = useRef<Snapshot | undefined>(undefined);
  const retry = useRef<number | undefined>(undefined);
  const attempts = useRef(0);
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      window.clearTimeout(retry.current);
    };
  }, []);
  const lastError = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (isTauri())
      void invoke("set_language", { language: lang }).catch(() => {});
  }, [lang]);
  const poll = useCallback(
    (afterFormat = false, scope: Scope = "all") => {
      if (reading.current) {
        queued.current =
          queued.current && queued.current !== scope ? "all" : scope;
        return reading.current;
      }
      window.clearTimeout(retry.current);
      if (queued.current && queued.current !== scope) scope = "all";
      queued.current = null;
      const read = async () => {
        try {
          if (!isTauri()) throw "error.needApp";
          const delta = await readDevices(revision.current, scope);
          if (!mounted.current) return;
          const old = previous.current;
          const next = mergeDelta(old, delta);
          revision.current = delta.revision;
          attempts.current = 0;
          const changed = next !== old;
          if (!changed && lastError.current === undefined) return;
          lastError.current = undefined;
          previous.current = next;
          if (changed) setData(next);
          const disksChanged =
            old?.volumes !== next.volumes &&
            !sameMedia(old?.volumes, next.volumes);
          const prior = selectedVolume(old?.volumes ?? [], selection.current);
          const replaced = prior && !unchangedDrive(prior, next.volumes);
          if (disksChanged) {
            const formatted =
              prior && afterFormat && formatSucceeded.current
                ? (next.volumes.find((v) => v.path === prior.path) ??
                  next.volumes.find(
                    (v) =>
                      prior.target && v.target?.device === prior.target.device,
                  ) ??
                  (next.volumes.length === 1 ? next.volumes[0] : undefined))
                : undefined;
            if (formatted) setSelected(volumeKey(formatted));
            else reconcile(next.volumes);
          }
          setResults((current) => {
            if (!current.snapshot && !replaced) return current;
            const kept = { ...current };
            delete kept.snapshot;
            if (replaced) {
              if (
                !afterFormat ||
                (current.format_volume?.state === "success" &&
                  (!formatSucceeded.current || next.volumes.length === 0))
              )
                delete kept.format_volume;
              if (
                !afterFormat ||
                (next.volumes.length && current.eject_volume?.state !== "error")
              )
                delete kept.eject_volume;
            }
            return kept;
          });
        } catch (error) {
          if (!mounted.current) return;
          revision.current = null;
          if (isTauri() && !document.hidden) {
            const delay = [1000, 3000, 5000, 15000, 30000][
              Math.min(4, attempts.current++)
            ];
            retry.current = window.setTimeout(() => {
              if (!mounted.current || document.hidden) return;
              if (lock.current) queued.current = "all";
              else void poll();
            }, delay);
          }
          const detailKey =
            error === "error.needApp" ? "error.needApp" : errorKey(error);
          const detail = error instanceof Error ? error.message : String(error);
          const signature = detailKey ?? detail;
          if (lastError.current === signature) return;
          lastError.current = signature;
          setResults((old) => ({
            ...old,
            snapshot: {
              state: "error",
              labelKey: "snapshot.error",
              detailKey,
              detail: detailKey ? undefined : detail,
              at: Date.now(),
            },
          }));
        }
      };
      reading.current = read().finally(() => {
        reading.current = null;
        if (
          mounted.current &&
          !document.hidden &&
          queued.current &&
          !lock.current
        )
          void poll(false, queued.current);
      });
      return reading.current;
    },
    [setResults, lock, reconcile, formatSucceeded, setSelected],
  );

  useDevicePolling(
    useCallback(
      (scope: Scope) => {
        if (lock.current) {
          queued.current =
            queued.current && queued.current !== scope ? "all" : scope;
          return;
        }
        void poll(false, scope);
      },
      [lock, poll],
    ),
  );
  return {
    data,
    canUseDisk: (path: unknown) => {
      const original = selectedVolume(data?.volumes ?? [], selected);
      return (
        !!original &&
        original.path === path &&
        !document.hidden &&
        lastError.current === undefined &&
        (!queued.current || queued.current === "adapters") &&
        unchangedDrive(original, previous.current?.volumes ?? [])
      );
    },
    canAct: () =>
      !document.hidden &&
      !queued.current &&
      !lastError.current &&
      previous.current === data,
    selected,
    setSelected,
    reading,
    poll,
    flush: () => {
      if (!document.hidden && queued.current) void poll(false, queued.current);
    },
  };
}
