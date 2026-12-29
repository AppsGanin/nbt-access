import type { Link } from "../types/devices";
import type { MessageKey } from "../i18n";
import { useEffect, useRef } from "react";
import type { Adapter } from "../types/devices";
export const adapterKey = (a: Adapter) => a.name + "|" + a.address;
export function useNetwork(
  adapters: Adapter[],
  link: Link | undefined,
  onLost: () => void,
) {
  const adapter = adapters.find((item) => item.local) ?? adapters[0];
  const previous = useRef<string | null>(null);
  const key = adapter
    ? JSON.stringify([adapter.name, adapter.address, adapter.local, link])
    : null;
  useEffect(() => {
    if (previous.current !== null && previous.current !== key) onLost();
    previous.current = key;
  }, [key, onLost]);
  return adapter;
}
const labels = {
  local: "nbt.enetConnected",
  absent: "nbt.enetDisconnected",
  disconnected: "device.disconnected",
  unknown: "device.unknown",
  waiting: "device.waiting",
  addressed: "device.addressed",
  ambiguous: "device.ambiguous",
} satisfies Record<Link, MessageKey>;
export function linkLabel(link?: Link) {
  return link ? labels[link] : "nbt.statusNoData";
}
