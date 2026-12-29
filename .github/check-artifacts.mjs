import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { glob, readdir, readFile, stat, writeFile } from "node:fs/promises";
import { join, extname, basename } from "node:path";
import { pathToFileURL } from "node:url";

const manifest = "SHA256SUMS.txt";
const formats = new Set([".exe", ".msi", ".deb", ".rpm", ".AppImage", ".dmg"]);

async function inventory(root) {
  const files = [];
  const names = new Set();
  const missing = new Set(formats);
  async function visit(relative) {
    for (const item of await readdir(join(root, relative), {
      withFileTypes: true,
    })) {
      const path = relative + item.name;
      if (/[\r\n\\]/.test(path) || item.isSymbolicLink())
        throw Error("Invalid path: " + path);
      if (item.isDirectory()) {
        await visit(path + "/");
        continue;
      }
      if (!item.isFile()) throw Error("Not a regular file: " + path);
      if (path === manifest) continue;
      const extension = extname(item.name);
      if (!formats.has(extension)) throw Error("Unexpected file: " + path);
      if (names.has(item.name.toLowerCase()))
        throw Error("Duplicate filename: " + item.name);
      if (!(await stat(join(root, path))).size)
        throw Error("Empty package: " + path);
      names.add(item.name.toLowerCase());
      missing.delete(extension);
      files.push(path);
    }
  }
  await visit("");
  if (missing.size) throw Error("Missing formats: " + [...missing].join(", "));
  return files.sort((a, b) =>
    Buffer.compare(Buffer.from(basename(a)), Buffer.from(basename(b))),
  );
}

async function checksums(root) {
  const lines = [];
  for (const file of await inventory(root)) {
    const hash = createHash("sha256");
    for await (const chunk of createReadStream(join(root, file)))
      hash.update(chunk);
    lines.push(hash.digest("hex") + "  " + basename(file) + "\n");
  }
  return lines.join("");
}

export async function verify(root) {
  const expected = await checksums(root);
  if ((await readFile(join(root, manifest), "utf8")) !== expected)
    throw Error("Incomplete or incorrect SHA256SUMS.txt");
}

export async function generate(root) {
  const content = await checksums(root);
  await writeFile(join(root, manifest), content, { flag: "wx" });
  await verify(root);
}

// Fail closed if the release selection omits a checksummed package.
export async function checkCoverage(root, pattern) {
  const required = new Set([manifest, ...(await inventory(root))]);
  for await (const file of glob(pattern, { cwd: root }))
    required.delete(file.replaceAll("\\", "/"));
  if (required.size)
    throw Error("Release selection misses: " + [...required].join(", "));
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  await generate(process.argv[2]);
  await checkCoverage(process.argv[2], process.env.ASSET_SELECTION);
}
