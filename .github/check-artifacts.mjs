import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { readdir, readFile, stat, writeFile } from "node:fs/promises";
import { join, extname } from "node:path";
import { pathToFileURL } from "node:url";

const manifest = "SHA256SUMS.txt";
const platforms = new Map([
  [".exe", "windows"],
  [".msi", "windows"],
  [".deb", "linux"],
  [".rpm", "linux"],
  [".AppImage", "linux"],
  [".dmg", "macos"],
]);

async function inventory(root) {
  const files = [];
  const names = new Set();
  const missing = new Set(platforms.values());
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
      if (!platforms.has(extension)) throw Error("Unexpected file: " + path);
      if (names.has(item.name.toLowerCase()))
        throw Error("Duplicate filename: " + item.name);
      if (!(await stat(join(root, path))).size)
        throw Error("Empty package: " + path);
      names.add(item.name.toLowerCase());
      missing.delete(platforms.get(extension));
      files.push(path);
    }
  }
  await visit("");
  if (missing.size)
    throw Error("Missing platforms: " + [...missing].join(", "));
  return files.sort();
}

async function checksums(root) {
  const lines = [];
  for (const file of await inventory(root)) {
    const hash = createHash("sha256");
    for await (const chunk of createReadStream(join(root, file)))
      hash.update(chunk);
    lines.push(hash.digest("hex") + "  " + file + "\n");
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

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href)
  await generate(process.argv[2]);
