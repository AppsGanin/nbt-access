import { describe, it, expect } from "vitest";
import { drive } from "../volumes";
import {
  consentKey,
  unchangedDrive,
  sameMedia,
  selectedVolume,
  verifiedLayout,
  volumeKey,
} from "../../src/hooks/volumes";
const a = drive("A"),
  b = drive("B");
describe("USB selection", () => {
  it("requires a choice for multiple drives", () =>
    expect(selectedVolume([a, b], undefined)).toBeUndefined());
  it("ignores changes to OS enumeration order", () =>
    expect(sameMedia([a, b], [b, a])).toBe(true));
  it("preserves selection across list reordering", () =>
    expect(selectedVolume([b, a], volumeKey(a))).toBe(a));
  it("does not pick a different drive after disconnect", () =>
    expect(selectedVolume([b], volumeKey(a))).toBeUndefined());
  it("rejects a replacement on a reused mount", () => {
    const replacement = { ...b, path: a.path };
    expect(sameMedia([a], [replacement])).toBe(false);
    expect(selectedVolume([replacement], volumeKey(a))).toBeUndefined();
  });
  it("keeps a drive selected if only free space changes", () =>
    expect(sameMedia([a], [{ ...a, free: 0 }])).toBe(true));
  it("invalidates selection if write protection changes", () =>
    expect(sameMedia([a], [{ ...a, read_only: true }])).toBe(false));
  it.each([
    ["GPT", "FAT32"],
    ["MBR", "exFAT"],
    ["MBR", "FAT16"],
    [null, "FAT32"],
    ["MBR", "vfat"],
  ])("rejects unverified %s %s", (scheme, fs) =>
    expect(verifiedLayout({ ...a, scheme, fs: fs! })).toBe(false),
  );
  it("accepts an explicit FAT32 designation with MBR", () =>
    expect(verifiedLayout({ ...a, fs: "MS-DOS FAT32", scheme: "MBR" })).toBe(
      true,
    ));
});
it("distinguishes consent changes from updates to free space", () => {
  for (const delta of [
    { name: "B" },
    { scheme: "MBR" },
    { fs: "FAT32" },
    { capacity: 1 },
    { read_only: true },
  ])
    expect(consentKey({ ...a, ...delta })).not.toBe(consentKey(a));
  expect(unchangedDrive(a, [b, { ...a, free: 1 }])).toBe(true);
  expect(unchangedDrive(a, [b])).toBe(false);
});
