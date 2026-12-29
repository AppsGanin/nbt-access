import { useEffect, useRef, useState } from "react";
import type { Volume } from "../useSnapshot";
import { Button } from "./ui/button";
import { formatGb, useI18n } from "../i18n";

export function FormatVolume({
  volume,
  busy,
  loading = false,
  hint,
  onFormat,
}: {
  volume?: Volume;
  busy: boolean;
  loading?: boolean;
  hint?: string;
  onFormat: (v: Volume) => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const { t, lang } = useI18n();
  const [confirmed, setConfirmed] = useState(false);
  useEffect(() => {
    const reset = () => {
      ref.current?.close();
      setConfirmed(false);
    };
    const hide = () => {
      if (document.hidden) reset();
    };
    document.addEventListener("visibilitychange", hide);
    window.addEventListener("pagehide", reset);
    window.addEventListener("inventory-resumed", reset);
    return () => {
      document.removeEventListener("visibilitychange", hide);
      window.removeEventListener("pagehide", reset);
      window.removeEventListener("inventory-resumed", reset);
    };
  }, []);
  const target = volume?.target;
  const allowed = target && !volume.read_only;
  return (
    <>
      <Button
        className="action"
        loading={loading}
        title={
          busy
            ? t("access.busy")
            : !allowed
              ? hint || t("usb.choose")
              : undefined
        }
        disabled={busy || !allowed}
        onClick={() => {
          setConfirmed(false);
          ref.current?.showModal();
        }}
      >
        {t("usb.action")}
      </Button>
      {allowed && (
        <dialog
          ref={ref}
          aria-labelledby="format-title"
          aria-describedby="format-warning"
          onClose={() => setConfirmed(false)}
          onKeyDown={(e) => {
            if (
              e.key === "Enter" &&
              (e.target as HTMLElement).tagName !== "BUTTON"
            )
              e.preventDefault();
          }}
        >
          <h3 id="format-title">{t("usb.formatTitle")}</h3>
          <p id="format-warning">{t("usb.formatWarning")}</p>
          <p>
            <strong>
              <bdi>{volume.name || volume.path}</bdi>
            </strong>{" "}
            · <bdi>{volume.path}</bdi>
            <br />
            {t("usb.device")} <bdi>{target.device}</bdi> ·{" "}
            {formatGb(target.size, t, lang)}
            <br />
            {volume.fs || t("usb.fsUnknown")} ·{" "}
            {volume.scheme ?? t("usb.schemeUnknown")}
          </p>
          <p>{t("usb.formatPatch")}</p>
          <p>{t("usb.formatNewVolume")}</p>
          <label className="erase-confirm">
            <input
              type="checkbox"
              checked={confirmed}
              disabled={busy}
              onChange={(event) => setConfirmed(event.currentTarget.checked)}
            />
            {t("usb.eraseConfirm")}
          </label>
          <div className="dialog-actions">
            <Button className="action" onClick={() => ref.current?.close()}>
              {t("common.cancel")}
            </Button>
            <Button
              className="action"
              title={!confirmed ? t("access.confirm") : undefined}
              disabled={busy || !confirmed}
              onClick={() => {
                if (!confirmed || busy || document.hidden || !ref.current?.open)
                  return;
                ref.current?.close();
                onFormat(volume);
              }}
            >
              {t("usb.formatAction")}
            </Button>
          </div>
        </dialog>
      )}
    </>
  );
}
