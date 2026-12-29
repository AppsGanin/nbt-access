import { useInventory } from "./useInventory";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import type { MessageKey } from "../i18n";

import type { Volume, Adapter } from "../types/devices";
import { checkAccess, errorKey } from "../services/tauri";
import { useProgress } from "./useProgress";
export type NbtEndpoint = { ip: string; port: number; banner: string };
export type Gateway = { ip: string; mac: string; vin: string };
type RebootReply = { nbt: NbtEndpoint; gateway: Gateway; detail: string };
type PersistReply = { nbt: NbtEndpoint; detail: string };
export type Result = {
  state: "pending" | "success" | "error" | "cancel";
  labelKey: MessageKey;
  detailKey?: MessageKey;
  detail?: string;
  at?: number;
};
export type ProgressStep = { stage: string; detail?: string | null };
export type ProgressSteps = Record<string, ProgressStep[]>;

export type Operation =
  | "format_volume"
  | "nbt_reboot"
  | "nbt_persist"
  | "nbt_verify"
  | "nbt_scan"
  | "nbt_connect_ip"
  | "nbt_gateway"
  | "nbt_unpin"
  | "eject_volume";
const operationLabels: Record<
  Operation,
  { pending: MessageKey; success: MessageKey }
> = {
  format_volume: { pending: "usb.pending", success: "usb.success" },
  nbt_reboot: { pending: "nbt.pending", success: "nbt.success" },
  nbt_persist: { pending: "ssh.persistPending", success: "ssh.persistSuccess" },
  nbt_verify: { pending: "ssh.verifyPending", success: "ssh.verifySuccess" },
  nbt_scan: { pending: "ssh.scanPending", success: "ssh.scanFound" },
  nbt_connect_ip: {
    pending: "ssh.manualPending",
    success: "ssh.manualSuccess",
  },
  nbt_gateway: { pending: "nbt.gatewayPending", success: "nbt.gatewayFound" },
  nbt_unpin: { pending: "ssh.unlockPending", success: "ssh.unlockSuccess" },
  eject_volume: { pending: "usb.ejectPending", success: "usb.ejectSuccess" },
};
const message = (error: unknown) =>
  error instanceof Error ? error.message : String(error);
export function useOperations() {
  const lastAutoGuideAt = useRef<number | undefined>(undefined);
  const formatSucceeded = useRef(false);
  const [nbt, setNbt] = useState<NbtEndpoint>();
  const [gateway, setGateway] = useState<Gateway>();
  const [debug, setDebug] = useState<number>();
  const [results, setResults] = useState<Record<string, Result>>({});
  const [progress, setProgress] = useProgress();
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);
  const lastNbtIp = useRef<string | undefined>(
    (() => {
      try {
        return window.localStorage.getItem("nbt-access.lastIp") ?? undefined;
      } catch {
        return undefined;
      }
    })(),
  );
  useEffect(() => {
    if (!nbt?.ip) return;
    lastNbtIp.current = nbt.ip;
    try {
      window.localStorage.setItem("nbt-access.lastIp", nbt.ip);
    } catch {
      // Подсказка всё равно останется в памяти до перезапуска.
    }
  }, [nbt?.ip]);
  const [notice, setNotice] = useState<Result>();
  function show(key: string, value: Result) {
    if (
      !["nbt_scan", "nbt_gateway"].includes(key) &&
      (key === "warning" ||
        value.state === "success" ||
        value.state === "error")
    )
      setNotice({ ...value, at: Date.now() });
    setResults((old) => ({ ...old, [key]: { ...value, at: Date.now() } }));
  }
  const {
    data,
    selected,
    setSelected,
    reading,
    poll,
    flush,
    canAct,
    canUseDisk,
  } = useInventory(lock, setResults, formatSucceeded);
  useEffect(() => {
    if (!isTauri()) return;
    const stop = listen("usb-close-blocked", () =>
      show("warning", { state: "error", labelKey: "usb.cannotClose" }),
    );
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  async function run(op: Operation, args?: Record<string, unknown>) {
    if (lock.current || document.hidden || results.snapshot?.state === "error")
      return;
    lock.current = true;
    setBusy(true);
    formatSucceeded.current = false;
    const labels = operationLabels[op];
    const disk = op === "format_volume" ? String(args?.path) + " · " : "";
    setProgress((old) => {
      const next = { ...old };
      delete next[op];
      return next;
    });
    if (op === "nbt_reboot") {
      setNbt(undefined);
      setGateway(undefined);
      setDebug(undefined);
      setResults((old) => {
        const next = { ...old };
        delete next.nbt_verify;
        delete next.nbt_persist;
        delete next.nbt_unpin;
        delete next.nbt_scan;
        delete next.nbt_connect_ip;
        delete next.nbt_gateway;
        return next;
      });
    } else if (op === "nbt_persist") {
      setResults((old) => {
        const next = { ...old };
        delete next.nbt_verify;
        return next;
      });
    }
    try {
      if (reading.current) await reading.current;
      const diskAction = op === "format_volume" || op === "eject_volume";
      if (diskAction && !canUseDisk(args?.path)) throw "media_changed";
      if (!diskAction && !canAct()) {
        if (!["nbt_scan", "nbt_gateway"].includes(op))
          show(op, { state: "error", labelKey: "device.refresh" });
        return;
      }
      show(op, { state: "pending", labelKey: labels.pending });

      if ((op === "format_volume" || op === "eject_volume") && args) {
        const access = await checkAccess(args, op === "format_volume");
        if (!canUseDisk(args.path)) throw "media_changed";
        if (access === "authorization_required")
          show("warning", { state: "pending", labelKey: "access.prompt" });
        else if (access !== "ready") throw "unavailable";
      }
      const raw = await invoke<unknown>(op, args);
      if (op === "nbt_scan") {
        if (raw === null) {
          setNbt(undefined);
          setGateway(undefined);
          setDebug(undefined);
          show(op, { state: "cancel", labelKey: "ssh.scanNotFound" });
        } else {
          setNbt(raw as NbtEndpoint);
          setResults((old) => {
            const next = { ...old };
            delete next.nbt_unpin;
            delete next.nbt_connect_ip;
            return next;
          });
          show(op, { state: "success", labelKey: labels.success });
        }
      } else if (raw === null) {
        show(op, { state: "cancel", labelKey: "common.cancelled" });
      } else if (op === "nbt_reboot") {
        const reply = raw as RebootReply;
        setNbt(reply.nbt);
        setGateway(reply.gateway);
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: reply.detail,
        });
      } else if (op === "nbt_persist") {
        const reply = raw as PersistReply;
        setNbt(reply.nbt);
        setDebug(1);
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: reply.detail,
        });
      } else if (op === "nbt_verify") {
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: String(raw),
        });
      } else if (op === "nbt_connect_ip") {
        setNbt(raw as NbtEndpoint);
        setDebug(undefined);
        setResults((old) => {
          const next = { ...old };
          delete next.nbt_unpin;
          return next;
        });
        show(op, { state: "success", labelKey: labels.success });
      } else if (op === "nbt_gateway") {
        setGateway(raw as Gateway);
        show(op, { state: "success", labelKey: labels.success });
      } else if (op === "nbt_unpin") {
        setNbt(undefined);
        setGateway(undefined);
        setDebug(undefined);
        setResults((old) => {
          const next = { ...old };
          delete next.nbt_scan;
          delete next.nbt_persist;
          delete next.nbt_verify;
          delete next.nbt_gateway;
          return next;
        });
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: String(raw),
        });
      } else if (op === "eject_volume") {
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: String(raw),
        });
      } else {
        if (op === "format_volume") formatSucceeded.current = true;
        show(op, {
          state: "success",
          labelKey: labels.success,
          detail: disk + String(raw),
        });
      }
    } catch (error) {
      const detail = message(
        error && typeof error === "object" && "format_failed" in error
          ? error.format_failed
          : error,
      );
      const key = errorKey(error);
      if (key) {
        show(op, { state: "error", labelKey: key });
        return;
      }
      if (op === "nbt_gateway") setGateway(undefined);
      if (op === "nbt_unpin" && /SYS_DEBUG.*(сохранён|saved)/i.test(detail)) {
        setDebug(0);
      }
      show(op, {
        state: "error",
        labelKey: "common.error",
        detail: disk + detail,
      });
    } finally {
      if (op === "format_volume" || op === "eject_volume")
        await poll(true, "volumes");
      setProgress((old) => {
        const next = { ...old };
        delete next[op];
        return next;
      });
      lock.current = false;
      setBusy(false);
      flush();
    }
  }
  const adapterArgs = (a: Adapter) => ({ name: a.name, address: a.address });
  return {
    lastVolumes: data?.volumes,
    data: results.snapshot?.state === "error" ? undefined : data,
    notice,
    linkError: () => setNotice({ state: "error", labelKey: "apps.linkError" }),
    selected,
    setSelected,
    lastAutoGuideAt,
    nbt: data && !results.snapshot ? nbt : undefined,
    gateway: data && !results.snapshot ? gateway : undefined,
    debug,
    busy,
    results,
    progress,
    clearFormat: () => {
      setResults((old) => {
        const next = { ...old };
        delete next.format_volume;
        delete next.eject_volume;
        return next;
      });
    },
    format: (v: Volume) =>
      run("format_volume", { path: v.path, target: v.target }),
    clearNbt: () => {
      setNbt(undefined);
      setGateway(undefined);
      setDebug(undefined);
      setResults((old) => {
        const next = { ...old };
        delete next.nbt_reboot;
        delete next.nbt_persist;
        delete next.nbt_verify;
        delete next.nbt_scan;
        delete next.nbt_connect_ip;
        delete next.nbt_gateway;
        delete next.nbt_unpin;
        return next;
      });
      setProgress((old) => {
        const next = { ...old };
        delete next.nbt_reboot;
        delete next.nbt_persist;
        delete next.nbt_verify;
        delete next.nbt_scan;
        delete next.nbt_gateway;
        return next;
      });
    },
    rebootNbt: (a: Adapter) =>
      run("nbt_reboot", {
        ...adapterArgs(a),
        hint: nbt?.ip ?? lastNbtIp.current ?? null,
      }),
    scanSsh: (a: Adapter) =>
      run("nbt_scan", {
        ...adapterArgs(a),
        hint: lastNbtIp.current ?? null,
      }),
    connectIp: (a: Adapter, ip: string) =>
      run("nbt_connect_ip", { ...adapterArgs(a), ip }),
    checkGateway: (a: Adapter) => run("nbt_gateway", adapterArgs(a)),
    warmupLocalNetwork: (a: Adapter) =>
      isTauri()
        ? invoke<void>("warmup_local_network", adapterArgs(a))
        : Promise.resolve(),
    unpinSsh: (a: Adapter) =>
      nbt
        ? run("nbt_unpin", {
            ...adapterArgs(a),
            ip: nbt.ip,
            port: nbt.port,
          })
        : Promise.resolve(),
    eject: (v: Volume) =>
      v.target
        ? run("eject_volume", {
            path: v.path,
            target: v.target,
          })
        : Promise.resolve(),
    cancelNbt: () => {
      if (isTauri()) void invoke("nbt_cancel");
    },
    persistSsh: (a: Adapter) =>
      nbt
        ? run("nbt_persist", {
            ...adapterArgs(a),
            ip: nbt.ip,
            port: nbt.port,
          })
        : Promise.resolve(),
    verifySsh: (a: Adapter) =>
      nbt
        ? run("nbt_verify", {
            ...adapterArgs(a),
            ip: nbt.ip,
            port: nbt.port,
          })
        : Promise.resolve(),
  };
}
export type Actions = ReturnType<typeof useOperations>;
