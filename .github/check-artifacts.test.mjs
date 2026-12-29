import { test } from "node:test";
import assert from "node:assert/strict";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mkdtemp, mkdir, writeFile, readFile, rm } from "node:fs/promises";
import { generate, verify } from "./check-artifacts.mjs";

async function fixture(t) {
  const root = await mkdtemp(join(tmpdir(), "artifact-test-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  for (const ext of ["msi", "exe", "dmg", "AppImage", "deb", "rpm"]) {
    await mkdir(join(root, ext));
    await writeFile(join(root, ext, "Example app." + ext), ext);
  }
  return root;
}

test("all nested packages are covered and changed bytes are rejected", async (t) => {
  const root = await fixture(t);
  await generate(root);
  const manifest = await readFile(join(root, "SHA256SUMS.txt"), "utf8");
  assert.equal(manifest.trim().split("\n").length, 6);
  assert.match(manifest, /  dmg\/Example app\.dmg/);
  await writeFile(join(root, "dmg", "Example app.dmg"), "changed");
  await assert.rejects(verify(root), /incorrect/);
});
test("reject missing checksum", async (t) => {
  const root = await fixture(t);
  await generate(root);
  const file = join(root, "SHA256SUMS.txt");
  await writeFile(
    file,
    (await readFile(file, "utf8")).split("\n").slice(1).join("\n"),
  );
  await assert.rejects(verify(root), /Incomplete/);
});
test("reject duplicate, empty and missing packages", async (t) => {
  const root = await fixture(t);
  const file = join(root, "Example app.exe");
  await writeFile(file, "duplicate");
  await assert.rejects(generate(root), /Duplicate/);
  await rm(file);
  const msi = join(root, "msi", "Example app.msi");
  await writeFile(msi, "");
  await assert.rejects(generate(root), /Empty/);
  await rm(msi);
  await rm(join(root, "exe", "Example app.exe"));
  await assert.rejects(generate(root), /Missing/);
});
