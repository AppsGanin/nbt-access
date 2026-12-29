import { useRef } from "react";
import {
  CircleAlert,
  CircleCheck,
  CircleMinus,
  LoaderCircle,
} from "lucide-react";
import type { Result } from "../useSnapshot";
import { Button } from "./ui/button";
import { useI18n } from "../i18n";

export function Feedback({
  result,
  idle = "",
  title,
  onClick,
  action,
}: {
  result?: Result;
  idle?: string;
  title: string;
  onClick?: () => void;
  action?: { label: string; onClick: () => void; disabled?: boolean };
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const { t } = useI18n();
  const label = result ? t(result.labelKey) : idle;
  const detail = result?.detailKey ? t(result.detailKey) : result?.detail;
  const Icon =
    result?.state === "pending"
      ? LoaderCircle
      : result?.state === "error"
        ? CircleAlert
        : result?.state === "cancel"
          ? CircleMinus
          : CircleCheck;
  return (
    <div className="feedback">
      <div
        role="status"
        aria-atomic="true"
        className="indicator"
        data-state={result?.state}
      >
        {result && (
          <Icon
            aria-hidden
            size={15}
            className={
              result.state === "pending" ? "motion-safe:animate-spin" : ""
            }
          />
        )}
        {detail || onClick ? (
          <button
            title={detail ?? label}
            aria-label={
              onClick ? label : t("feedback.details", { title, label })
            }
            onClick={() => {
              if (onClick) onClick();
              else ref.current?.showModal();
            }}
          >
            {label}
          </button>
        ) : (
          <span title={label}>{label}</span>
        )}
      </div>
      {detail && (
        <dialog ref={ref} aria-label={title}>
          <h3>{title}</h3>
          <p>{detail}</p>
          <div className="dialog-actions">
            {action && (
              <Button
                type="button"
                className="action"
                disabled={action.disabled}
                onClick={() => {
                  ref.current?.close();
                  action.onClick();
                }}
              >
                {action.label}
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
      )}
    </div>
  );
}
