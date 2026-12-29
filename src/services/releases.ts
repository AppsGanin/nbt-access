export const projects = [
  "Kammelleon/myNBT-iD4-Apps",
  "valinet/nbt-aacp",
  "JayJay3071/nbt-android-auto",
  "hu-craft1/NBTmonitor",
] as const;
export type Project = (typeof projects)[number];
export type Release = { tag: string; preview: boolean; published: string };
type Source = "latest" | "list";
export type Entry = {
  release: Release | null;
  checked: number;
  source?: Source;
  etag?: string;
};
const prefix = "nbt-access.release.";
const lifetime = 60 * 60 * 1000;

const retention = 7 * 24 * lifetime;

function validTag(value: unknown): string | undefined {
  return typeof value === "string" && /^(?:W\/)?"[!#-~]+"$/.test(value)
    ? value
    : undefined;
}

function parseRelease(value: unknown): Release {
  const item = value as Record<string, unknown>;
  if (
    typeof item?.tag_name !== "string" ||
    !item.tag_name.trim() ||
    typeof item.prerelease !== "boolean" ||
    item.draft !== false ||
    typeof item.published_at !== "string" ||
    !Number.isFinite(Date.parse(item.published_at))
  )
    throw new Error("Invalid release");
  return {
    tag: item.tag_name,
    preview: item.prerelease,
    published: item.published_at,
  };
}

function cacheKey(project: Project) {
  return prefix + project;
}

function forget(key: string) {
  try {
    localStorage.removeItem(key);
  } catch {
    /* Storage is optional. */
  }
}

function readEntry(project: Project): Entry | undefined {
  const key = cacheKey(project);
  try {
    const raw = localStorage.getItem(key);
    if (raw === null) return;
    const entry = JSON.parse(raw);
    const age = Date.now() - entry?.checked;
    if (!Number.isSafeInteger(entry?.checked) || age < 0 || age >= retention) {
      forget(key);
      return;
    }
    const release = entry.item === null ? null : parseRelease(entry.item);
    const source =
      entry.source === "list" ||
      (entry.source === "latest" && release && !release.preview)
        ? entry.source
        : undefined;
    return {
      checked: entry.checked,
      release,
      source,
      etag: validTag(entry.etag),
    };
  } catch {
    forget(key);
    return;
  }
}

function saveEntry(project: Project, entry: Entry) {
  const { release, checked, source, etag } = entry;
  try {
    localStorage.setItem(
      cacheKey(project),
      JSON.stringify({
        checked,
        source,
        etag,
        item: release && {
          tag_name: release.tag,
          prerelease: release.preview,
          published_at: release.published,
          draft: false,
        },
      }),
    );
  } catch {
    /* Use the memory cache if storage is unavailable. */
  }
}

async function fetchEntry(
  project: Project,
  signal: AbortSignal,
  previous?: Entry,
): Promise<Entry> {
  const base = "https://api.github.com/repos/" + project + "/releases";
  // A list validator is not valid for /latest, even for the same repository.
  for (const source of ["latest", "list"] as const) {
    if (blockedUntil > Date.now()) throw new Error("GitHub rate limit");
    const etag = previous?.source === source ? previous.etag : undefined;
    const response = await fetch(
      base + (source === "latest" ? "/latest" : "?per_page=1"),
      {
        signal,
        credentials: "omit",
        cache: "no-store",
        referrerPolicy: "no-referrer",
        headers: etag ? { "If-None-Match": etag } : undefined,
      },
    );
    await observeLimit(response);
    if (source === "latest" && response.status === 404) continue;
    const validator = validTag(response.headers.get("etag"));
    if (response.status === 304 && previous && etag)
      return { ...previous, checked: Date.now(), etag: validator ?? etag };
    if (!response.ok) throw new Error("GitHub " + response.status);
    const data: unknown = await response.json();
    if (source === "list" && !Array.isArray(data))
      throw new Error("Invalid releases");
    const release =
      source === "latest"
        ? parseRelease(data)
        : Array.isArray(data) && data.length
          ? parseRelease(data[0])
          : null;
    return { checked: Date.now(), source, etag: validator, release };
  }
  throw new Error("Missing GitHub response");
}

// GitHub applies the quota across repositories. Keep the deadline across reloads.
const limitKey = "nbt-access.github.retryAt";
let blockedUntil = 0;
try {
  const saved = Number(localStorage.getItem(limitKey));
  if (
    Number.isSafeInteger(saved) &&
    saved > Date.now() &&
    saved <= Date.now() + 24 * lifetime
  )
    blockedUntil = saved;
  else forget(limitKey);
  const known = new Set(projects.map(cacheKey));
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(prefix) && !known.has(key)) forget(key);
  }
} catch {
  // The in-memory deadline also works without webview storage.
}

export function rateDeadline(
  response: Response,
  now: number,
  secondary = false,
): number {
  const exhausted = response.headers.get("x-ratelimit-remaining") === "0";
  const retry = response.headers.get("retry-after");
  if (
    !exhausted &&
    response.status !== 429 &&
    !(response.status === 403 && (retry || secondary))
  )
    return 0;
  const reset = Number(response.headers.get("x-ratelimit-reset")) * 1000;
  const after = !retry
    ? 0
    : /^\d+$/.test(retry)
      ? now + Number(retry) * 1000
      : Date.parse(retry);
  const deadline = Math.max(
    Number.isSafeInteger(after) ? after : 0,
    (exhausted || (!retry && !secondary)) && Number.isSafeInteger(reset)
      ? reset
      : 0,
  );
  return deadline > now ? deadline : now + 5 * 60_000;
}

async function observeLimit(response: Response) {
  let secondary = false;
  if (response.status === 403) {
    const body = await response.text().catch(() => "");
    secondary =
      /secondary rate limit|abuse detection mechanism|secondary-rate-limits/i.test(
        body,
      );
  }
  const deadline = rateDeadline(response, Date.now(), secondary);
  if (deadline <= blockedUntil) return;
  blockedUntil = deadline;
  try {
    localStorage.setItem(limitKey, String(deadline));
  } catch {
    // Retain the deadline in memory.
  }
  for (const refresh of watchers) refresh();
}

const entries = new Map<Project, Entry>();
for (const project of projects) {
  const stored = readEntry(project);
  if (stored) entries.set(project, stored);
}
const failures = new Map<Project, number>();
const watchers = new Set<() => void>();
type CatalogState = {
  entry?: Entry;
  status: "fresh" | "limited" | "checking" | "failed";
  until: number;
};

export function catalogState(project: Project): CatalogState {
  let entry = entries.get(project) ?? readEntry(project);
  const now = Date.now();
  if (entry && (entry.checked > now || now - entry.checked >= retention)) {
    entries.delete(project);
    forget(cacheKey(project));
    entry = undefined;
  }
  if (blockedUntil && blockedUntil <= now) {
    blockedUntil = 0;
    forget(limitKey);
  }
  if (entry && entry.checked + lifetime > now)
    return { entry, status: "fresh", until: entry.checked + lifetime };
  if (blockedUntil > now)
    return { entry, status: "limited", until: blockedUntil };
  const retry = failures.get(project) ?? 0;
  if (retry > now) return { entry, status: "failed", until: retry };
  return { entry, status: "checking", until: 0 };
}

export function watchProject(
  project: Project,
  update: (state: CatalogState) => void,
) {
  let timer: number | undefined;
  let controller: AbortController | undefined;
  let disposed = false;
  async function check() {
    if (disposed || document.hidden || controller) return;
    window.clearTimeout(timer);
    const state = catalogState(project);
    if (state.entry) entries.set(project, state.entry);
    update(state);
    if (state.status !== "checking") {
      timer = window.setTimeout(
        check,
        Math.max(
          0,
          Math.min(
            Date.now() + 24 * lifetime,
            state.until,
            state.entry ? state.entry.checked + retention : Infinity,
          ) - Date.now(),
        ),
      );
      return;
    }
    controller = new AbortController();
    const timeout = window.setTimeout(() => controller?.abort(), 12000);
    try {
      const result = await fetchEntry(project, controller.signal, state.entry);
      if (!disposed) {
        entries.set(project, result);
        saveEntry(project, result);
        failures.delete(project);
      }
    } catch {
      if (!disposed && blockedUntil <= Date.now())
        failures.set(project, Date.now() + 5 * 60_000);
    } finally {
      window.clearTimeout(timeout);
      controller = undefined;
    }
    if (!disposed) void check();
  }
  function online() {
    failures.delete(project);
    void check();
  }
  watchers.add(check);
  document.addEventListener("visibilitychange", check);
  window.addEventListener("online", online);
  void check();
  return () => {
    disposed = true;
    controller?.abort();
    window.clearTimeout(timer);
    watchers.delete(check);
    document.removeEventListener("visibilitychange", check);
    window.removeEventListener("online", online);
  };
}
