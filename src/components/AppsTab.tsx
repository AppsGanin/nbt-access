import { useEffect, useState, type MouseEvent } from "react";
import { useI18n } from "../i18n";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  catalogState,
  projects,
  watchProject,
  type Project,
} from "../services/releases";

type LinkProps = { onLinkError: () => void };
function AppCard({ project, onLinkError }: LinkProps & { project: Project }) {
  const { t, lang } = useI18n();
  const [owner, name] = project.split("/");
  const repositoryUrl = `https://github.com/${project}`;
  const [{ entry, status, until }, setState] = useState(() =>
    catalogState(project),
  );
  useEffect(() => watchProject(project, setState), [project]);
  const release = entry?.release;
  const releaseUrl = release
    ? `${repositoryUrl}/releases/tag/${encodeURIComponent(release.tag)}`
    : undefined;
  function openExternal(event: MouseEvent<HTMLAnchorElement>, url: string) {
    if (!isTauri()) return;
    event.preventDefault();
    void invoke("open_url", { url }).catch(onLinkError);
  }
  const label =
    status === "checking"
      ? t("apps.loading")
      : status === "limited"
        ? t("apps.limit", {
            time: new Date(until).toLocaleTimeString(lang, {
              hour: "2-digit",
              minute: "2-digit",
              second: "2-digit",
              hour12: false,
            }),
          })
        : status === "failed"
          ? t(entry ? "apps.offline" : "apps.error")
          : !release
            ? t("apps.empty")
            : t(release.preview ? "apps.preview" : "apps.latest");
  return (
    <article className="app-card">
      <div className="app-meta">
        <span>{owner}</span>
        <span className="app-meta-links">
          {status !== "fresh" && entry && <span>{t("apps.cached")}</span>}
          <a
            className="app-link"
            href={repositoryUrl}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={`${t("apps.github")} — ${project}`}
            onClick={(event) => openExternal(event, repositoryUrl)}
          >
            {t("apps.github")} ↗
          </a>
        </span>
      </div>
      <h3>{name}</h3>
      <div className="app-meta" aria-live="polite">
        <span>{label}</span>
        {release && (
          <time dateTime={release.published}>
            {new Date(release.published).toLocaleDateString(lang)}
          </time>
        )}
      </div>
      <div className="app-meta app-release">
        <strong title={release?.tag}>{release?.tag ?? "—"}</strong>
        {releaseUrl && (
          <a
            className="app-link"
            href={releaseUrl}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={`${t("apps.download")} — ${project}`}
            onClick={(event) => openExternal(event, releaseUrl)}
          >
            {t("apps.download")} ↓
          </a>
        )}
      </div>
    </article>
  );
}

export function AppsTab({ onLinkError }: LinkProps) {
  return (
    <div className="app-catalog">
      {projects.map((project) => (
        <AppCard onLinkError={onLinkError} key={project} project={project} />
      ))}
    </div>
  );
}
