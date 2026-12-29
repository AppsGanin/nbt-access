import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { useI18n } from "../i18n";
import type { Result } from "../useSnapshot";
export function Toast({ notice }: { notice?: Result }) {
  const { t } = useI18n();
  const [dismissed, setDismissed] = useState<Result>();
  useEffect(() => {
    if (
      !notice ||
      (notice.state === "error" &&
        ["usb.cannotClose", "usb.changed"].includes(notice.labelKey))
    )
      return;
    const timer = window.setTimeout(
      () => setDismissed(notice),
      notice.state === "error" ? 7500 : 3500,
    );
    return () => window.clearTimeout(timer);
  }, [notice]);
  if (!notice || notice === dismissed) return null;
  return (
    <div
      className="toast"
      data-state={notice.state}
      role={notice.state === "error" ? "alert" : "status"}
    >
      <span>{t(notice.labelKey)}</span>
      <button
        aria-label={t("access.close")}
        onClick={() => setDismissed(notice)}
      >
        <X size={15} />
      </button>
    </div>
  );
}
