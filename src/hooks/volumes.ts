import type { Volume } from "../useSnapshot";

// A mount point alone may be reused by an unrelated physical device.
export function volumeKey(v: Volume) {
  return JSON.stringify([
    v.path,
    v.target?.device,
    v.target?.identity,
    v.target?.size,
    v.capacity,
    v.read_only,
  ]);
}
export function selectedVolume(volumes: Volume[], key: string | undefined) {
  if (key === undefined && volumes.length === 1) return volumes[0];
  return volumes.find((v) => volumeKey(v) === key);
}
export function verifiedLayout(v: Volume) {
  return v.scheme?.toUpperCase() === "MBR" && /\bFAT32\b/i.test(v.fs);
}
export function sameMedia(before: Volume[] = [], after: Volume[] = []) {
  if (before.length !== after.length) return false;
  const keys = new Set(after.map(volumeKey));
  return before.every((v) => keys.delete(volumeKey(v)));
}
// Consent covers every field the user checked. Free space can change independently.
export const consentKey = (v: Volume) =>
  JSON.stringify([volumeKey(v), v.name, v.fs, v.scheme]);
export function unchangedDrive(before: Volume, after: Volume[]) {
  return after.some((v) => consentKey(v) === consentKey(before));
}
