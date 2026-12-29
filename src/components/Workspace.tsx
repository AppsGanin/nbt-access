import { useNetwork } from "../hooks/useNetwork";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { adapterKey, type Actions } from "../useSnapshot";
import { useI18n, type MessageKey } from "../i18n";
import { NbtTab } from "./NbtTab";
import { SshTab } from "./SshTab";
import { AppsTab } from "./AppsTab";
import { UsbTab } from "./UsbTab";

const TAB_IDS = ["usb", "nbt", "ssh", "apps"] as const;
type TabId = (typeof TAB_IDS)[number];

function initialTab(): TabId {
  try {
    const saved = window.localStorage.getItem("nbt-access.tab");
    return TAB_IDS.find((id) => id === saved) ?? "usb";
  } catch {
    // localStorage может быть недоступен.
  }
  return "usb";
}

export function Workspace({ actions }: { actions: Actions }) {
  const { t } = useI18n();
  const [activeTab, setActiveTab] = useState<TabId>(initialTab);
  const tabRefs = useRef<Partial<Record<TabId, HTMLButtonElement | null>>>({});
  const [visible, setVisible] = useState(() => !document.hidden);
  useEffect(() => {
    const change = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", change);
    return () => document.removeEventListener("visibilitychange", change);
  }, []);
  const scanAttempted = useRef<string | null>(null);
  const adapter = useNetwork(
    actions.data?.adapters ?? [],
    actions.data?.link,
    actions.clearNbt,
  );
  useEffect(() => {
    try {
      window.localStorage.setItem("nbt-access.tab", activeTab);
    } catch {
      // Выбранная вкладка всё равно останется до перезапуска.
    }
  }, [activeTab]);
  const hasEndpoint = Boolean(actions.nbt);
  useEffect(() => {
    if (activeTab === "ssh" && !hasEndpoint) {
      scanAttempted.current = null;
    }
  }, [activeTab, hasEndpoint]);

  // Пока открыта вкладка «Перезагрузка NBT», автоматически следим за шлюзом.
  const actionsRef = useRef(actions);
  actionsRef.current = actions;
  const localAdapterKey = adapter?.local ? adapterKey(adapter) : null;
  useEffect(() => {
    if (!visible || !localAdapterKey || activeTab !== "nbt") return;
    const tick = () => {
      if (document.hidden) return;
      const current = actionsRef.current;
      const adapterNow = (current.data?.adapters ?? []).find(
        (item) => item.local,
      );
      if (!adapterNow || current.busy) return;
      void current.checkGateway(adapterNow);
    };
    tick();
    const timer = window.setInterval(tick, 5000);
    return () => window.clearInterval(timer);
  }, [activeTab, localAdapterKey, visible]);

  // macOS показывает запрос доступа к локальной сети только при первом
  // сетевом обращении. Запускаем его сразу при появлении ENET, до проверок.
  const networkWarmup = useRef<string | null>(null);
  useEffect(() => {
    if (document.hidden || !adapter || !adapter.local) return;
    const key = adapterKey(adapter);
    if (networkWarmup.current === key) return;
    networkWarmup.current = key;
    void actionsRef.current.warmupLocalNetwork(adapter).catch(() => {});
  }, [adapter]);

  // Пока открыта вкладка «Проверка SSH», периодически проверяем SSH.
  useEffect(() => {
    if (!visible || !localAdapterKey || activeTab !== "ssh") return;
    const timer = window.setInterval(() => {
      if (document.hidden) return;
      const current = actionsRef.current;
      if (!current.data || current.busy) return;
      const adapterNow = (current.data.adapters ?? []).find(
        (item) => item.local,
      );
      if (!adapterNow) return;
      void current.scanSsh(adapterNow);
    }, 10000);
    return () => window.clearInterval(timer);
  }, [activeTab, localAdapterKey, visible]);

  // Проверяем состояние SSH при запуске, появлении адаптера и открытии вкладки.
  useEffect(() => {
    if (document.hidden || !adapter || !adapter.local || actions.busy) return;
    const key = adapterKey(adapter);
    if (scanAttempted.current === key) return;
    scanAttempted.current = key;
    void actionsRef.current.scanSsh(adapter);
  }, [activeTab, adapter, actions.busy]);

  // И повторяем проверку при возврате фокуса в окно.
  useEffect(() => {
    const check = () => {
      if (
        document.hidden ||
        !adapter ||
        !adapter.local ||
        actions.busy ||
        actions.nbt
      )
        return;
      scanAttempted.current = adapterKey(adapter);
      void actionsRef.current.scanSsh(adapter);
    };
    const onVisibility = () => {
      if (!document.hidden) check();
    };
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [adapter, actions.busy, actions.nbt]);

  const tabs: {
    id: TabId;
    step?: string;
    labelKey: MessageKey;
  }[] = [
    {
      id: "usb",
      step: "01",
      labelKey: "tabs.usb",
    },
    {
      id: "nbt",
      step: "02",
      labelKey: "tabs.nbt",
    },
    {
      id: "ssh",
      step: "03",
      labelKey: "tabs.ssh",
    },
    { id: "apps", step: "04", labelKey: "tabs.apps" },
  ];

  const onTabKeyDown = (
    event: KeyboardEvent<HTMLButtonElement>,
    index: number,
  ) => {
    let next: number | undefined;
    if (event.key === "ArrowRight") {
      next = (index + 1) % TAB_IDS.length;
    } else if (event.key === "ArrowLeft") {
      next = (index - 1 + TAB_IDS.length) % TAB_IDS.length;
    } else if (event.key === "Home") {
      next = 0;
    } else if (event.key === "End") {
      next = TAB_IDS.length - 1;
    }
    if (next === undefined) return;
    event.preventDefault();
    const id = TAB_IDS[next];
    setActiveTab(id);
    tabRefs.current[id]?.focus();
  };

  return (
    <div className="workspace-body">
      <div className="tabs" role="tablist" aria-label={t("tabs.label")}>
        {tabs.map((tab, index) => {
          const selectedTab = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              id={`tab-${tab.id}`}
              ref={(node) => {
                tabRefs.current[tab.id] = node;
              }}
              role="tab"
              type="button"
              aria-selected={selectedTab}
              aria-controls={`panel-${tab.id}`}
              tabIndex={selectedTab ? 0 : -1}
              className="tab"
              onClick={() => setActiveTab(tab.id)}
              onKeyDown={(event) => onTabKeyDown(event, index)}
            >
              {tab.step && <span className="tab-number">{tab.step}</span>}
              <span className="tab-label">{t(tab.labelKey)}</span>
            </button>
          );
        })}
      </div>
      <div
        id={`panel-${activeTab}`}
        className="tab-panel"
        role="tabpanel"
        aria-labelledby={`tab-${activeTab}`}
      >
        {activeTab === "apps" && <AppsTab onLinkError={actions.linkError} />}
        {activeTab === "usb" && (
          <UsbTab actions={actions} onNext={() => setActiveTab("nbt")} />
        )}
        {activeTab === "nbt" && (
          <NbtTab
            actions={actions}
            adapter={adapter}
            onNext={() => setActiveTab("ssh")}
          />
        )}
        {activeTab === "ssh" && <SshTab actions={actions} adapter={adapter} />}
      </div>
    </div>
  );
}
