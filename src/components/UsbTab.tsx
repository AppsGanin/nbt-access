import { volumeMessages } from "../services/tauri";
import { useEffect, useState } from "react";
import { Usb } from "lucide-react";
import type { Actions } from "../useSnapshot";
import { formatGb, useI18n } from "../i18n";
import { Button } from "./ui/button";
import { Feedback } from "./Feedback";
import { FormatVolume } from "./FormatVolume";
import { Status } from "./Status";
import { UsbGuide } from "./UsbGuide";

import {
  selectedVolume,
  volumeKey,
  verifiedLayout,
  consentKey,
} from "../hooks/volumes";

export function UsbTab({
  actions,
  onNext,
}: {
  actions: Actions;
  onNext: () => void;
}) {
  const { t, lang } = useI18n();
  const volumes = actions.data?.volumes ?? actions.lastVolumes ?? [];
  const { selected, setSelected } = actions;
  const [guideRequest, setGuideRequest] = useState(0);
  const volume = selectedVolume(volumes, selected);
  const stale = actions.results.snapshot?.state === "error";
  const prepared =
    !stale && volume?.patch_ready && verifiedLayout(volume)
      ? volume
      : undefined;
  const formatResult = actions.results.format_volume;
  const result =
    formatResult?.state === "success" && !prepared ? undefined : formatResult;
  const { lastAutoGuideAt } = actions;
  useEffect(() => {
    if (
      result?.state === "success" &&
      result.at !== undefined &&
      result.at !== lastAutoGuideAt.current
    ) {
      lastAutoGuideAt.current = result.at;
      setGuideRequest((value) => value + 1);
    }
  }, [result, lastAutoGuideAt]);

  const path =
    volume &&
    (volume.name && volume.name !== volume.path
      ? volume.name + " · " + volume.path
      : volume.path);
  const unavailable =
    stale || !actions.data
      ? t("usb.statusNoData")
      : !volume
        ? t("usb.noDrive")
        : volume.read_only
          ? t("usb.readOnly")
          : !volume.target
            ? t(volumeMessages[volume.issue ?? "unsupported"])
            : "";

  return (
    <div className="step-layout">
      <section className="panel compact-panel">
        <h3>
          <Usb size={20} />
          {t("usb.title")}
        </h3>
        <Status
          ok={
            Boolean(volume) &&
            !stale &&
            (!volume?.patch_ready || Boolean(prepared))
          }
        >
          {stale || !actions.data
            ? t("usb.statusNoData")
            : volume
              ? prepared
                ? t("usb.statusReady")
                : volume.patch_ready
                  ? t("usb.unknownLayout")
                  : t("usb.statusFound")
              : volumes.length
                ? t("usb.choose")
                : t("usb.statusNotFound")}
        </Status>
        <div className="info">
          {volumes.length > 1 || (!volume && volumes.length > 0) ? (
            <select
              aria-label={t("usb.selectLabel")}
              title={path}
              disabled={actions.busy || stale}
              value={volume ? volumeKey(volume) : ""}
              onChange={(e) => {
                actions.clearFormat();
                setSelected(e.target.value);
              }}
            >
              {!volume && (
                <option value="" disabled>
                  {t("usb.choose")}
                </option>
              )}
              {volumes.map((item) => (
                <option
                  title={item.name + " · " + item.path}
                  key={volumeKey(item)}
                  value={volumeKey(item)}
                >
                  {item.name} · {item.path}
                </option>
              ))}
            </select>
          ) : (
            volume && <strong title={path}>{path}</strong>
          )}
          {volume ? (
            <>
              <div className="capacity">
                <span title={volume.fs}>
                  {volume.fs || t("usb.fsUnknown")} ·{" "}
                  {volume.scheme ?? t("usb.schemeUnknown")}
                </span>
                <span>
                  {t("usb.free", {
                    free: formatGb(volume.free, t, lang),
                    total: formatGb(volume.capacity, t, lang),
                  })}
                </span>
              </div>
              {volume.capacity > 0 && (
                <progress
                  aria-label={t("usb.used")}
                  max={volume.capacity}
                  value={volume.capacity - volume.free}
                />
              )}
            </>
          ) : (
            volumes.length === 0 && (
              <p>{actions.data ? unavailable : t("usb.noData")}</p>
            )
          )}
        </div>
        <div className="tool-row">
          <FormatVolume
            key={stale ? "stale" : volume ? consentKey(volume) : "none"}
            volume={volume}
            busy={actions.busy || actions.results.snapshot?.state === "error"}
            hint={volumes.length && !volume ? t("usb.choose") : unavailable}
            loading={result?.state === "pending"}
            onFormat={actions.format}
          />
          <Feedback
            title={t("usb.feedbackTitle")}
            result={result}
            idle={!volume ? "" : unavailable || t("usb.idleFormat")}
            action={
              prepared && result?.state === "success"
                ? {
                    label: t("usb.eject"),
                    onClick: () => actions.eject(prepared),
                    disabled: actions.busy || !prepared.target,
                  }
                : undefined
            }
          />
        </div>
      </section>
      <aside className="side-panel">
        <div className="side-kicker">{t("usb.sideKicker")}</div>
        <h3 className="side-title">
          {prepared ? t("usb.successTitle") : t("usb.sideNotReadyTitle")}
        </h3>
        <p>{prepared ? t("usb.successBody") : t("usb.sideNotReadyBody")}</p>
        {prepared && (
          <Button className="action side-action" onClick={onNext}>
            {t("usb.next")}
          </Button>
        )}
        <UsbGuide
          key={volume ? volumeKey(volume) : "none"}
          openRequest={result?.state === "success" ? guideRequest : 0}
          onEject={prepared ? () => actions.eject(prepared) : undefined}
          ejectDisabled={actions.busy || !prepared?.target}
          ejectResult={actions.results.eject_volume}
        />
      </aside>
    </div>
  );
}
