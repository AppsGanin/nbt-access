import type { Volume } from "../src/useSnapshot";
export function drive(name: string): Volume {
  return {
    name,
    issue: null,
    path: "/Volumes/" + name,
    fs: "exFAT",
    scheme: "GPT",
    capacity: 8_000_000_000,
    free: 6_000_000_000,
    read_only: false,
    patch_ready: false,
    target: {
      device: "test-" + name,
      identity: "id-" + name,
      size: 8_000_000_000,
    },
  };
}
