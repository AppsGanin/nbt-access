import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { join } from "node:path";

export function checkVersion(root, tag = "") {
  const read = (path) => readFileSync(join(root, path), "utf8");
  const json = (path) => JSON.parse(read(path));
  const { name, version } = json("package.json");
  if (
    typeof version !== "string" ||
    !/^\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/.test(version)
  )
    throw Error("Invalid package.json version");
  const npm = json("package-lock.json");
  const cargo = read("src-tauri/Cargo.toml")
    .split(/^\[package\]\s*$/m)[1]
    ?.split(/^\[/m)[0];
  const locked = read("src-tauri/Cargo.lock")
    .split(/^\[\[package\]\]\s*$/m)
    .filter((section) => section.match(/^name\s*=\s*"([^"]+)"/m)?.[1] === name);
  if (locked.length !== 1)
    throw Error("Expected one root package in Cargo.lock");
  const rustVersion = (section) =>
    section?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  const tauri = json("src-tauri/tauri.conf.json");
  const versions = {
    "package-lock.json": npm.version,
    "package-lock.json root": npm.packages?.[""]?.version,
    "Cargo.toml": rustVersion(cargo),
    "Cargo.lock": rustVersion(locked[0]),
    ".release-please-manifest.json": json(".release-please-manifest.json")["."],
  };
  if ("version" in tauri) versions["tauri.conf.json"] = tauri.version;
  for (const [file, value] of Object.entries(versions)) {
    if (value !== version)
      throw Error(file + " version " + value + " differs from " + version);
  }
  if (tag && tag !== "v" + version)
    throw Error("Release tag " + tag + " differs from v" + version);
  return version;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href)
  console.log(
    "Verified project version",
    checkVersion(process.cwd(), process.env.RELEASE_TAG),
  );
