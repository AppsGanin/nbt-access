import { useState, useCallback } from "react";
import type { Volume } from "../types/devices";
import { volumeKey } from "./volumes";
export function useUsb() {
  const [selected, setSelected] = useState<string>();
  const reconcile = useCallback(
    (volumes: Volume[]) =>
      setSelected((key) => {
        if (key === undefined && volumes.length < 2)
          return volumes.length ? volumeKey(volumes[0]) : undefined;
        return key && volumes.some((v) => volumeKey(v) === key) ? key : "";
      }),
    [],
  );
  return { selected, setSelected, reconcile };
}
