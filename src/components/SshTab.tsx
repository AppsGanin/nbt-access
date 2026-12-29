import { linkLabel } from "../hooks/useNetwork";
import { Copy, KeyRound } from "lucide-react";
import { useRef, useState } from "react";
import type { Actions, Adapter, Result } from "../useSnapshot";
import { useI18n } from "../i18n";
import { Button } from "./ui/button";
import { Feedback } from "./Feedback";
import { OperationProgress } from "./OperationProgress";
import { Status } from "./Status";

function CredentialField({
  label,
  value,
  copyLabel,
}: {
  label: string;
  value: string;
  copyLabel: string;
}) {
  const { t } = useI18n();
  const [copied, setCopied] = useState<"idle" | "ok" | "error">("idle");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied("ok");
    } catch {
      setCopied("error");
    }
    window.setTimeout(() => setCopied("idle"), 1600);
  };
  const actionLabel =
    copied === "ok"
      ? t("ssh.copied")
      : copied === "error"
        ? t("ssh.copyFailed")
        : copyLabel;
  return (
    <div className="credential-row">
      <span className="credential-label">{label}</span>
      <code className="credential-value">{value}</code>
      <button
        type="button"
        className="credential-copy"
        aria-label={actionLabel}
        title={actionLabel}
        onClick={() => void copy()}
      >
        {copied === "ok" ? (
          <span aria-hidden>✓</span>
        ) : (
          <Copy size={14} aria-hidden />
        )}
      </button>
    </div>
  );
}

function SshCredentials({ address }: { address?: string }) {
  const { t } = useI18n();
  return (
    <div className="credentials-block">
      <span className="side-kicker">{t("ssh.credentialsTitle")}</span>
      {address && (
        <CredentialField
          label={t("ssh.address")}
          value={address}
          copyLabel={t("ssh.copyAddress")}
        />
      )}
      <CredentialField
        label={t("ssh.login")}
        value="root"
        copyLabel={t("ssh.copyLogin")}
      />
      <CredentialField
        label={t("ssh.password")}
        value="ts&SK412"
        copyLabel={t("ssh.copyPassword")}
      />
    </div>
  );
}

export function SshTab({
  actions,
  adapter,
}: {
  actions: Actions;
  adapter?: Adapter;
}) {
  const { t } = useI18n();
  const confirmRef = useRef<HTMLDialogElement>(null);
  const manualRef = useRef<HTMLDialogElement>(null);
  const [manualIp, setManualIp] = useState(() => {
    try {
      return window.localStorage.getItem("nbt-access.manualIp") ?? "";
    } catch {
      return "";
    }
  });
  const endpoint = actions.nbt;
  const local = Boolean(adapter?.local);
  const enetStatus = t(linkLabel(actions.data?.link));
  const gateway = actions.gateway;

  if (!endpoint) {
    return (
      <>
        <div className="step-layout">
          <section className="panel compact-panel">
            <h3>
              <KeyRound size={20} />
              {t("ssh.title")}
            </h3>
            <div className="nbt-checks">
              <Status ok={local}>{enetStatus}</Status>
              <Status ok={false}>{t("ssh.statusNoEndpoint")}</Status>
            </div>
            <div className="info">
              <p>{local ? t("ssh.emptyBody") : t("nbt.infoLinkLocalHint")}</p>
            </div>
            <div className="tool-row">
              <Button
                className="action"
                loading={actions.results.nbt_scan?.state === "pending"}
                title={
                  !local
                    ? enetStatus
                    : actions.busy
                      ? t("access.busy")
                      : undefined
                }
                disabled={actions.busy || !local}
                onClick={() => adapter && actions.scanSsh(adapter)}
              >
                {t("ssh.scan")}
              </Button>
              <Feedback
                title={t("ssh.scanTitle")}
                result={actions.results.nbt_scan}
                idle={local ? t("ssh.scanIdle") : ""}
                onClick={
                  actions.results.nbt_scan?.state === "cancel"
                    ? () => manualRef.current?.showModal()
                    : undefined
                }
              />
            </div>
          </section>
          <aside className="side-panel">
            <div className="side-kicker">{t("ssh.sideKicker")}</div>
            <h3 className="side-title">{t("ssh.sideWaitingTitle")}</h3>
            <p>{t("ssh.sideWaitingBody")}</p>
            <SshCredentials />
            {actions.results.nbt_unpin && (
              <Feedback
                title={t("ssh.unlockResultTitle")}
                result={actions.results.nbt_unpin}
                idle=""
              />
            )}
          </aside>
        </div>
        <dialog
          key="manual-ip-dialog"
          ref={manualRef}
          className="manual-ip-dialog"
          aria-labelledby="manual-ssh-title"
        >
          <h3 id="manual-ssh-title">{t("ssh.manualTitle")}</h3>
          <form
            onSubmit={(event) => {
              event.preventDefault();
              if (!adapter || !manualIp.trim()) return;
              try {
                window.localStorage.setItem(
                  "nbt-access.manualIp",
                  manualIp.trim(),
                );
              } catch {
                // Ввод всё равно останется в состоянии формы.
              }
              void actions.connectIp(adapter, manualIp.trim());
            }}
          >
            <label htmlFor="manual-ssh-ip">{t("ssh.manualLabel")}</label>
            <input
              id="manual-ssh-ip"
              type="text"
              inputMode="decimal"
              placeholder={t("ssh.manualPlaceholder")}
              value={manualIp}
              onChange={(event) => setManualIp(event.target.value)}
              autoComplete="off"
              spellCheck={false}
              disabled={actions.busy || !local}
              autoFocus
            />
            <div className="dialog-actions">
              <Button
                type="button"
                className="action"
                onClick={() => manualRef.current?.close()}
              >
                {t("common.cancel")}
              </Button>
              <Button
                type="submit"
                className="action"
                disabled={
                  actions.busy || !local || manualIp.trim().length === 0
                }
              >
                {t("ssh.manualSubmit")}
              </Button>
            </div>
            {actions.results.nbt_connect_ip && (
              <Feedback
                title={t("ssh.manualTitle")}
                result={actions.results.nbt_connect_ip}
                idle=""
              />
            )}
          </form>
        </dialog>
      </>
    );
  }

  const persistent = endpoint.port === 22;
  const gatewayText = gateway
    ? t("nbt.infoGateway", {
        ip: gateway.ip,
        vin: gateway.vin ? " · VIN " + gateway.vin : "",
      })
    : "";
  const pending = actions.results.nbt_persist?.state === "pending";
  const unpinning = actions.results.nbt_unpin?.state === "pending";
  const steps = unpinning
    ? actions.progress.nbt_unpin
    : pending
      ? actions.progress.nbt_persist
      : undefined;
  const debugValue =
    actions.debug === undefined
      ? ""
      : `0x${actions.debug.toString(16).padStart(2, "0").toUpperCase()}`;
  const persistResult = [actions.results.nbt_persist, actions.results.nbt_unpin]
    .filter((item): item is Result => Boolean(item))
    .sort((a, b) => (b.at ?? 0) - (a.at ?? 0))[0];
  const unpinned = persistent && actions.debug === 0;

  return (
    <>
      <div className="step-layout">
        <section className="panel compact-panel">
          <h3>
            <KeyRound size={20} />
            {t("ssh.title")}
          </h3>
          <div className="nbt-checks">
            <Status ok={local}>{enetStatus}</Status>
            <Status ok={!unpinned}>
              {persistent
                ? unpinned
                  ? t("ssh.statusWillClose")
                  : t("ssh.statusPersistent")
                : t("ssh.statusTemporary")}
            </Status>
          </div>
          <div className="info">
            <strong>
              root@{endpoint.ip}:{endpoint.port}
            </strong>
            {gatewayText && <p title={gatewayText}>{gatewayText}</p>}
          </div>
          <div className="tool-row">
            <Button
              className="action"
              loading={pending || unpinning}
              disabled={
                actions.busy ||
                !local ||
                (persistent ? actions.debug === 0 : false)
              }
              onClick={() => {
                if (persistent) confirmRef.current?.showModal();
                else if (adapter) actions.persistSsh(adapter);
              }}
            >
              {persistent ? t("ssh.unlock") : t("ssh.persist")}
            </Button>
            <Feedback
              title={
                persistent ? t("ssh.unlockConfirmTitle") : t("ssh.persistTitle")
              }
              result={persistResult}
              idle={
                unpinned
                  ? t("ssh.statusWillClose")
                  : persistent
                    ? t("ssh.idleAlready")
                    : t("ssh.idleAfterReboot")
              }
            />
          </div>
        </section>
        {steps ? (
          <OperationProgress steps={steps} onCancel={actions.cancelNbt} />
        ) : (
          <aside className="side-panel">
            <div className="side-kicker">{t("ssh.sideKicker")}</div>
            {persistent && unpinned ? (
              <>
                <h3 className="side-title">{t("ssh.sideUnpinnedTitle")}</h3>
                <p>{t("ssh.sideUnpinnedBody")}</p>
              </>
            ) : persistent ? (
              <>
                <h3 className="side-title">{t("ssh.sidePersistentTitle")}</h3>
                <p>{t("ssh.successBody")}</p>
              </>
            ) : (
              <>
                <h3 className="side-title">{t("ssh.sideTemporaryTitle")}</h3>
                <p>{t("ssh.sideTempBody")}</p>
              </>
            )}
            <SshCredentials address={`${endpoint.ip}:${endpoint.port}`} />
            {actions.debug !== undefined && (
              <div className="debug-block">
                <div className="debug-head">
                  <span className="side-kicker">{t("ssh.debugTitle")}</span>
                  <strong>{debugValue}</strong>
                </div>
              </div>
            )}
          </aside>
        )}
      </div>
      <dialog
        key="unpin-ssh-dialog"
        ref={confirmRef}
        aria-labelledby="unpin-ssh-title"
      >
        <h3 id="unpin-ssh-title">{t("ssh.unlockConfirmTitle")}</h3>
        <p>{t("ssh.unlockConfirmBody")}</p>
        <div className="dialog-actions">
          <Button
            className="action"
            onClick={() => confirmRef.current?.close()}
          >
            {t("common.cancel")}
          </Button>
          <Button
            className="action"
            onClick={() => {
              confirmRef.current?.close();
              if (adapter) actions.unpinSsh(adapter);
            }}
          >
            {t("ssh.unlock")}
          </Button>
        </div>
      </dialog>
    </>
  );
}
