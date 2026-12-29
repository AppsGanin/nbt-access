import { it, expect } from "vitest";
import { ru } from "../../src/i18n/ru";
import { en } from "../../src/i18n/en";
import { mergeDelta } from "../../src/services/tauri";
import { drive } from "../volumes";
it("matches translations and named parameters", () => {
  expect(Object.keys(en).sort()).toEqual(Object.keys(ru).sort());
  for (const key of Object.keys(ru) as (keyof typeof ru)[]) {
    expect(en[key].trim()).not.toBe("");
    expect(ru[key].trim()).not.toBe("");
    const params = (s: string) => s.match(/\{\w+\}/g)?.sort() ?? [];
    expect(params(en[key]), key).toEqual(params(ru[key]));
  }
});
it("handles an empty adapter set without overwriting connected volumes", () => {
  const old = {
    link: "local" as const,
    os: "test",
    adapters: [{ name: "A", address: "169.254.1.1/16", local: true }],
    volumes: [drive("A")],
  };
  const delta = {
    link: null,
    revision: "2",
    os: null,
    adapters: [],
    volumes: null,
  };
  const next = mergeDelta(old, delta);
  expect(next.adapters).toEqual([]);
  expect(next.volumes).toBe(old.volumes);
  expect(mergeDelta(next, { ...delta, adapters: null })).toBe(next);
  expect(() => mergeDelta(undefined, delta)).toThrow();
});
