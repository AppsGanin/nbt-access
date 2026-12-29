import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { ProgressSteps } from "./useOperations";
type NbtProgressEvent = {
  operation: string;
  stage: string;
  detail?: string | null;
};

export function useProgress() {
  const [progress, setProgress] = useState<ProgressSteps>({});
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen<NbtProgressEvent>("nbt-progress", (event) => {
      if (disposed) return;
      const { operation, stage, detail } = event.payload;
      setProgress((old) => ({
        ...old,
        [operation]: [...(old[operation] ?? []), { stage, detail }],
      }));
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {
        // Прогресс не критичен: операция продолжает работать без него.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return [progress, setProgress] as const;
}
