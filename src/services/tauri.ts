import { invoke } from "@tauri-apps/api/core";
import type {
  Access,
  DeviceError,
  InventoryDelta,
  VolumeIssue,
  Snapshot,
} from "../types/devices";
import type { MessageKey } from "../i18n";
export type Scope = "adapters" | "volumes" | "all";
export const readDevices = (revision: string | null, scope: Scope) =>
  invoke<InventoryDelta>("snapshot", { revision, scope });
export const checkAccess = (args: Record<string, unknown>, erase: boolean) =>
  invoke<Access>("device_access", { ...args, erase });
export const errors = {
  device_busy: "device.deviceBusy",
  timeout: "device.timeout",
  inventory_timeout: "volume.deadline",
  cancelled: "common.cancelled",
  missing_tool: "device.tool",
  permission_denied: "access.denied",
  media_changed: "usb.changed",
  busy: "access.busy",
  unavailable: "access.missing",
  eject_failed: "usb.ejectFailed",
} satisfies Record<Extract<DeviceError, string>, MessageKey>;
export function errorKey(value: unknown) {
  return typeof value === "string" && Object.hasOwn(errors, value)
    ? errors[value as keyof typeof errors]
    : undefined;
}
export function mergeDelta(
  old: Snapshot | undefined,
  delta: InventoryDelta,
): Snapshot {
  if (old && !delta.link && !delta.volumes && !delta.adapters && !delta.os)
    return old;
  const os = delta.os ?? old?.os,
    volumes = delta.volumes ?? old?.volumes,
    adapters = delta.adapters ?? old?.adapters;
  if (!os || !volumes || !adapters) throw Error("Incomplete inventory");
  const link = delta.link ?? old?.link ?? "unknown";
  return {
    os,
    volumes,
    link,
    adapters:
      link === "local"
        ? adapters
        : adapters.map((a) => (a.local ? { ...a, local: false } : a)),
  };
}
export const volumeMessages = {
  read_only: "usb.readOnly",
  size: "volume.size",
  partitions: "volume.partitions",
  permission: "access.denied",
  timed_out: "volume.timed_out",
  missing_tool: "device.tool",
  unreadable: "volume.unreadable",
  unsupported: "usb.unsupported",
} satisfies Record<VolumeIssue, MessageKey>;
