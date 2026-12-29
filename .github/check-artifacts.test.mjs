import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mkdtemp, mkdir, writeFile, readFile, rm } from "node:fs/promises";
import { checkCoverage, generate, verify } from "./check-artifacts.mjs";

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
  assert.match(manifest, /  Example app\.dmg/);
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
  // The Windows EXE alone must not mask a missing MSI.
  await assert.rejects(generate(root), /Missing/);
});

test("every declared format is required independently", async (t) => {
  const root = await fixture(t);
  for (const ext of ["msi", "exe", "dmg", "AppImage", "deb", "rpm"]) {
    const file = join(root, ext, "Example app." + ext);
    await rm(file);
    await assert.rejects(generate(root), {
      message: "Missing formats: ." + ext,
    });
    await writeFile(file, ext);
  }
});

test("manifest lists exactly the six download names and their SHA-256 sums", async (t) => {
  const root = await fixture(t);
  await generate(root);
  const lines = (await readFile(join(root, "SHA256SUMS.txt"), "utf8"))
    .trimEnd()
    .split("\n");
  assert.deepEqual(
    lines.map((line) => line.slice(66)),
    ["AppImage", "deb", "dmg", "exe", "msi", "rpm"].map(
      (ext) => "Example app." + ext,
    ),
  );
  for (const line of lines) assert.match(line, /^[a-f0-9]{64}  [^/]+$/);
});

test("a manifest-only release selection fails even with valid hashes", async (t) => {
  const root = await fixture(t);
  await generate(root);
  await assert.rejects(
    checkCoverage(root, "*"),
    /Release selection misses: .*Example app/,
  );
});

test("a flat set can be independently checked by a SHA-256 utility", async (t) => {
  const root = await mkdtemp(join(tmpdir(), "flat-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  for (const ext of ["msi", "exe", "dmg", "AppImage", "deb", "rpm"])
    await writeFile(join(root, "Sample file." + ext), ext);
  await generate(root);
  await checkCoverage(root, "*");
  const check =
    process.platform === "darwin" ? ["shasum", "-a", "256"] : ["sha256sum"];
  if (process.platform !== "win32")
    execFileSync(check[0], [...check.slice(1), "-c", "SHA256SUMS.txt"], {
      cwd: root,
    });
});
