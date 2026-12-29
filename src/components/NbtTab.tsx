import { linkLabel } from "../hooks/useNetwork";
import { Cable } from "lucide-react";
import type { Actions, Adapter } from "../useSnapshot";
import { useI18n } from "../i18n";
import { Button } from "./ui/button";
import { Feedback } from "./Feedback";
import { OperationProgress } from "./OperationProgress";
import { Status } from "./Status";

export function NbtTab({
  actions,
  adapter,
  onNext,
}: {
  actions: Actions;
  adapter?: Adapter;
  onNext: () => void;
}) {
  const { t } = useI18n();
  const local = Boolean(adapter?.local);
  const endpoint = actions.nbt;
  const gateway = local ? actions.gateway : undefined;
  const gatewayFailed = actions.results.nbt_gateway?.state === "error";
  const gatewayChecking = actions.results.nbt_gateway?.state === "pending";
  const enetStatus = t(linkLabel(actions.data?.link));
  const gatewayStatus = gateway
    ? t("nbt.gatewayAvailable")
    : !local
      ? t("nbt.gatewayUnavailable")
      : gatewayChecking
        ? t("nbt.gatewayChecking")
        : gatewayFailed
          ? t("nbt.gatewayUnreachable")
          : t("nbt.gatewayNotChecked");
  const rebooting = actions.results.nbt_reboot?.state === "pending";
  const scanning = actions.results.nbt_scan?.state === "pending";
  const line = rebooting
    ? t("nbt.infoRebooting")
    : scanning
      ? t("nbt.infoSearching")
      : "";
  const pending = rebooting;

  return (
    <div className="step-layout">
      <section className="panel compact-panel">
        <h3>
          <Cable size={20} />
          {t("nbt.title")}
        </h3>
        {actions.data ? (
          <div className="nbt-checks">
            <Status ok={local}>{enetStatus}</Status>
            <Status ok={Boolean(gateway)}>{gatewayStatus}</Status>
          </div>
        ) : (
          <Status ok={false}>{t("nbt.statusNoData")}</Status>
        )}
        <div className="info">
          {local && adapter ? (
            <>
              <strong title={adapter.name + " · " + adapter.address}>
                {adapter.name} · {adapter.address}
              </strong>
              {line && <p title={line}>{line}</p>}
            </>
          ) : (
            <p>
              {actions.data
                ? t("nbt.infoLinkLocalHint")
                : t("nbt.infoNoAdapter")}
            </p>
          )}
        </div>
        <div className="tool-row">
          <Button
            className="action"
            loading={rebooting}
            title={
              !local ? enetStatus : actions.busy ? t("access.busy") : undefined
            }
            disabled={actions.busy || !local}
            onClick={() => adapter && actions.rebootNbt(adapter)}
          >
            {t("nbt.reboot")}
          </Button>
          <Feedback
            title={t("nbt.rebootTitle")}
            result={actions.results.nbt_reboot}
            idle={!actions.data || !local ? "" : t("nbt.rebootIdle")}
          />
        </div>
      </section>
      {pending ? (
        <OperationProgress
          steps={actions.progress.nbt_reboot}
          onCancel={actions.cancelNbt}
        />
      ) : (
        <aside className="side-panel">
          <div className="side-kicker">{t("nbt.sideKicker")}</div>
          {endpoint ? (
            <>
              <h3 className="side-title">{t("nbt.foundTitle")}</h3>
              <code className="side-code">
                root@{endpoint.ip}:{endpoint.port}
              </code>
              <Button className="action side-action" onClick={onNext}>
                {t("nbt.goSsh")}
              </Button>
            </>
          ) : (
            <>
              <h3 className="side-title">{t("nbt.sideWaitingTitle")}</h3>
              <p>{t("nbt.sideWaitingBody")}</p>
            </>
          )}
        </aside>
      )}
    </div>
  );
}
