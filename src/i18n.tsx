import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";

export type Lang = "ru" | "en";

import { ru } from "./i18n/ru";
import { en } from "./i18n/en";
export type MessageKey = keyof typeof ru;

const dictionaries: Record<Lang, Record<MessageKey, string>> = { ru, en };

type Vars = Record<string, string | number>;

function interpolate(template: string, vars?: Vars) {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name)
      ? String(vars[name])
      : match,
  );
}

type I18nContextValue = {
  lang: Lang;
  setLang: (lang: Lang) => void;
  t: (key: MessageKey, vars?: Vars) => string;
};

const I18nContext = createContext<I18nContextValue | null>(null);

function initialLanguage(): Lang {
  try {
    const saved = window.localStorage.getItem("nbt-access.language");
    if (saved === "ru" || saved === "en") return saved;
  } catch {
    // localStorage может быть недоступен в WebView без профиля.
  }
  return (navigator.language || "en").toLowerCase().startsWith("ru")
    ? "ru"
    : "en";
}

export function I18nProvider({ children }: { children: React.ReactNode }) {
  const [lang, setLang] = useState<Lang>(initialLanguage);
  const t = useCallback(
    (key: MessageKey, vars?: Vars) =>
      interpolate(dictionaries[lang][key] ?? key, vars),
    [lang],
  );
  useEffect(() => {
    document.documentElement.lang = lang;
    try {
      window.localStorage.setItem("nbt-access.language", lang);
    } catch {
      // Не критично: язык всё равно применяется до конца сессии.
    }
  }, [lang]);
  const value = useMemo(() => ({ lang, setLang, t }), [lang, t]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const context = useContext(I18nContext);
  if (!context) throw new Error("useI18n must be used inside I18nProvider");
  return context;
}

export function formatGb(
  bytes: number,
  t: (key: MessageKey, vars?: Vars) => string,
  lang: Lang,
) {
  const number = new Intl.NumberFormat(lang === "ru" ? "ru-RU" : "en-US", {
    maximumFractionDigits: 1,
  }).format(bytes / 1e9);
  return `${number} ${t("common.gb")}`;
}
