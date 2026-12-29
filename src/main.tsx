import { Toast } from "./components/Toast";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter";
import "./style.css";
import { Feedback } from "./components/Feedback";
import { Workspace } from "./components/Workspace";
import { I18nProvider, useI18n } from "./i18n";
import { useSnapshot } from "./useSnapshot";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { Github } from "lucide-react";

const GITHUB_URL = "https://github.com/AppsGanin/nbt-access";

function LanguageSwitch() {
  const { lang, setLang, t } = useI18n();
  return (
    <div
      className="language-switch"
      role="group"
      aria-label={t("app.languageLabel")}
    >
      {(["ru", "en"] as const).map((item) => (
        <button
          key={item}
          type="button"
          aria-pressed={lang === item}
          className={lang === item ? "active" : ""}
          onClick={() => setLang(item)}
        >
          {item.toUpperCase()}
        </button>
      ))}
    </div>
  );
}

function App() {
  const { t } = useI18n();
  const actions = useSnapshot();
  return (
    <div className="app">
      <header>
        <div className="wrap toolbar">
          <div className="brand">
            <span className="stripe" aria-hidden>
              <i />
              <i />
              <i />
            </span>
            NBT Access
          </div>
          <div className="toolbar-spacer" />
          <LanguageSwitch />
          <a
            className="github-link"
            href={GITHUB_URL}
            target="_blank"
            rel="noopener noreferrer"
            aria-label="GitHub — AppsGanin/nbt-access"
            title="github.com/AppsGanin/nbt-access"
            onClick={(event) => {
              if (isTauri()) {
                event.preventDefault();
                void invoke("open_github").catch(actions.linkError);
              }
            }}
          >
            <Github size={17} aria-hidden />
          </a>
        </div>
      </header>
      <main>
        <section className="mast">
          <div className="wrap">
            <h1>BMW NBT NEXT</h1>
            <p>{t("app.subtitle")}</p>
          </div>
        </section>
        <div className="wrap workspace">
          <div className="heading">
            <h2>{t("app.heading")}</h2>
            {actions.results.snapshot && (
              <Feedback
                title={t("snapshot.error")}
                result={actions.results.snapshot}
              />
            )}
          </div>
          <Workspace actions={actions} />
        </div>
      </main>
      <Toast notice={actions.notice} />
    </div>
  );
}
createRoot(document.getElementById("root")!).render(
  <I18nProvider>
    <App />
  </I18nProvider>,
);
