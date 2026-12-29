import { useEffect, useRef } from "react";
import { Button } from "./ui/button";
import { useI18n, type MessageKey } from "../i18n";
import type { Result } from "../useSnapshot";

export function UsbGuide({
  openRequest = 0,
  onEject,
  ejectDisabled = false,
  ejectResult,
}: {
  openRequest?: number;
  onEject?: () => void;
  ejectDisabled?: boolean;
  ejectResult?: Result;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const { t } = useI18n();
  useEffect(() => {
    if (openRequest > 0 && !ref.current?.open) {
      ref.current?.showModal();
    }
  }, [openRequest]);
  useEffect(() => {
    if (ejectResult?.state === "success" && ref.current?.open) {
      ref.current.close();
    }
  }, [ejectResult?.state]);
  const steps = [1, 2, 3, 4, 5].map((number) =>
    t(`usb.guideStep${number}` as MessageKey),
  );

  return (
    <>
      <button
        title={
          ejectResult?.state === "error" ? t(ejectResult.labelKey) : undefined
        }
        type="button"
        className="guide-link"
        onClick={() => ref.current?.showModal()}
      >
        {t("usb.guideButton")}
      </button>
      <dialog
        ref={ref}
        className="guide-dialog"
        aria-labelledby="usb-guide-title"
      >
        <h3 id="usb-guide-title">{t("usb.guideTitle")}</h3>
        <p>{t("usb.guideIntro")}</p>
        <ol className="guide-steps">
          {steps.map((step, index) => (
            <li key={step}>
              <span className="guide-num" aria-hidden>
                {index + 1}
              </span>
              <span>{step}</span>
            </li>
          ))}
        </ol>
        <p className="guide-warning">{t("usb.guideWarning")}</p>
        {ejectResult?.state === "error" && (
          <p role="alert" className="guide-warning">
            {t(ejectResult.labelKey)}
            {ejectResult.detail && " · " + ejectResult.detail}
          </p>
        )}
        <div className="dialog-actions">
          {onEject && (
            <Button
              type="button"
              className="action"
              loading={ejectResult?.state === "pending"}
              disabled={ejectDisabled}
              onClick={onEject}
            >
              {t("usb.eject")}
            </Button>
          )}
          <Button
            type="button"
            className="action"
            onClick={() => ref.current?.close()}
          >
            {t("common.close")}
          </Button>
        </div>
      </dialog>
    </>
  );
}
