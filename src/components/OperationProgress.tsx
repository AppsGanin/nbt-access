import { Check, LoaderCircle } from "lucide-react";
import { useEffect, useRef } from "react";
import type { ProgressStep } from "../useSnapshot";
import { useI18n, type MessageKey } from "../i18n";
import { Button } from "./ui/button";

export function OperationProgress({
  steps,
  onCancel,
}: {
  steps?: ProgressStep[];
  onCancel?: () => void;
}) {
  const { t } = useI18n();
  const boxRef = useRef<HTMLDivElement>(null);
  const count = steps?.length ?? 0;
  useEffect(() => {
    if (count === 0) return;
    boxRef.current
      ?.querySelector<HTMLElement>("li.current")
      ?.scrollIntoView({ block: "nearest" });
  }, [count]);
  if (!steps || steps.length === 0) return null;
  const currentStage = steps[steps.length - 1]?.stage;
  const canCancel =
    Boolean(onCancel) &&
    (currentStage === "waiting_nbt" ||
      currentStage === "waiting_port22" ||
      currentStage === "waiting_ssh_close");
  return (
    <div ref={boxRef} className="progress-box" role="status" aria-live="polite">
      <div className="progress-title">{t("progress.title")}</div>
      <ol className="progress-steps">
        {steps.map((step, index) => {
          const current = index === steps.length - 1;
          const label = t(`progress.${step.stage}` as MessageKey);
          return (
            <li
              key={step.stage + "-" + index}
              className={current ? "current" : "done"}
            >
              {current ? (
                <LoaderCircle
                  size={14}
                  className="motion-safe:animate-spin"
                  aria-hidden
                />
              ) : (
                <Check size={14} aria-hidden />
              )}
              <span>
                {label}
                {step.detail ? (
                  <span className="progress-detail"> · {step.detail}</span>
                ) : null}
              </span>
            </li>
          );
        })}
      </ol>
      {canCancel && (
        <Button className="action progress-cancel" onClick={() => onCancel?.()}>
          {t("progress.cancel")}
        </Button>
      )}
    </div>
  );
}
