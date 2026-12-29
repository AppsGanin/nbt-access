import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync, mkdtempSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { checkVersion } from "./check-version.mjs";

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), "versions-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, "src-tauri"));
  const version = "1.2.3";
  const set = (file, value) =>
    writeFileSync(
      join(root, file),
      typeof value === "string" ? value : JSON.stringify(value),
    );
  set("package.json", { name: "example", version });
  set("package-lock.json", { version, packages: { "": { version } } });
  set(".release-please-manifest.json", { ".": version });
  set("src-tauri/tauri.conf.json", {});
  set(
    "src-tauri/Cargo.toml",
    '[package]\r\nname = "example"\r\nversion = "1.2.3"\r\n[dependencies]\r\n',
  );
  set(
    "src-tauri/Cargo.lock",
    'version = 4\n[[package]]\nname = "dep"\nversion = "9.0.0"\n[[package]]\nname = "example"\nversion = "1.2.3"\n',
  );
  return { root, set };
}

test("all versions must match the release tag", (t) => {
  const { root } = fixture(t);
  assert.equal(checkVersion(root), "1.2.3");
  assert.equal(checkVersion(root, "v1.2.3"), "1.2.3");
  assert.throws(() => checkVersion(root, "v1.2.4"), /Release tag/);
});
for (const [file, data] of [
  [
    "package-lock.json",
    { version: "1.2.3", packages: { "": { version: "1.2.2" } } },
  ],
  [".release-please-manifest.json", { ".": "1.0.0" }],
  ["src-tauri/tauri.conf.json", { version: "1.0.0" }],
  ["src-tauri/Cargo.toml", '[package]\nversion = "1.0.0"'],
  ["src-tauri/Cargo.lock", '[[package]]\nname = "example"\nversion = "1.0.0"'],
])
  test("reject inconsistent " + file, (t) => {
    const { root, set } = fixture(t);
    set(file, data);
    assert.throws(() => checkVersion(root), /differs/);
  });
