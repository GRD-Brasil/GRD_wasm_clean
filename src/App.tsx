import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ActionIcon, BrandMark, CheckIcon, CloseIcon } from "./components/Icons";
import { UpdateModal } from "./components/UpdateModal";
import { detectDefaultLang, formatBytes, Lang, STRINGS } from "./i18n";
import { ClearReport, Snapshot, UpdateInfo, UpdateProgress } from "./types";

const appWindow = getCurrentWindow();

export function App() {
  const [lang, setLang] = useState<Lang>(detectDefaultLang);
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [scanning, setScanning] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [activeActionId, setActiveActionId] = useState<"wasm" | "shaders">("wasm");
  const [selectedIds, setSelectedIds] = useState<Record<string, string[]>>({});
  const [searchQuery, setSearchQuery] = useState("");
  const [simFilter, setSimFilter] = useState<"all" | "MSFS 2024" | "MSFS 2020">("all");

  const [confirmOpen, setConfirmOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [lastReport, setLastReport] = useState<ClearReport | null>(null);

  // Auto-updater state
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateNotice, setUpdateNotice] = useState<string | null>(null);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  const t = STRINGS[lang];

  async function refreshSnapshot() {
    setScanning(true);
    setLoadError(null);
    try {
      const next = await invoke<Snapshot>("get_snapshot");
      setSnapshot(next);

      // Default select all non-empty targets per action
      const defaults: Record<string, string[]> = {};
      for (const action of next.actions) {
        defaults[action.id] = action.targets
          .filter((item) => item.exists && item.bytes > 0)
          .map((item) => item.id);
      }
      setSelectedIds(defaults);
    } catch (err) {
      setLoadError(err instanceof Error ? err.message : String(err));
    } finally {
      setScanning(false);
    }
  }

  async function runUpdateCheck(manual: boolean) {
    if (manual) {
      setCheckingUpdate(true);
      setUpdateNotice(null);
    }
    try {
      const info = await invoke<UpdateInfo>("check_update");
      setUpdateInfo(info);
      if (info.update_available) {
        setUpdateError(null);
        setUpdateModalOpen(true);
      } else if (manual) {
        setUpdateNotice(t.upToDate);
      }
    } catch (err) {
      if (manual) {
        setUpdateNotice(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (manual) {
        setCheckingUpdate(false);
      }
    }
  }

  useEffect(() => {
    refreshSnapshot();
    // Silent background update check on startup
    runUpdateCheck(false);

    const unlistenPromise = listen<UpdateProgress>("update-progress", (event) => {
      setUpdateProgress(event.payload);
    });
    return () => {
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  const wasmAction = useMemo(
    () => snapshot?.actions.find((a) => a.id === "wasm") ?? null,
    [snapshot]
  );
  const shadersAction = useMemo(
    () => snapshot?.actions.find((a) => a.id === "shaders") ?? null,
    [snapshot]
  );
  const activeAction = activeActionId === "wasm" ? wasmAction : shadersAction;

  const hasBothSims = useMemo(() => {
    if (!wasmAction) return false;
    const sims = new Set(wasmAction.targets.map((x) => x.sim).filter(Boolean));
    return sims.has("MSFS 2024") && sims.has("MSFS 2020");
  }, [wasmAction]);

  const visibleTargets = useMemo(() => {
    if (!activeAction) return [];
    let list = activeAction.targets.filter((item) => item.exists);

    if (activeAction.id === "wasm") {
      if (simFilter !== "all") {
        list = list.filter((item) => item.sim === simFilter);
      }
      const q = searchQuery.trim().toLowerCase();
      if (q) {
        list = list.filter(
          (item) =>
            item.label.toLowerCase().includes(q) ||
            (item.folder_name ?? "").toLowerCase().includes(q) ||
            (item.vendor ?? "").toLowerCase().includes(q) ||
            item.path.toLowerCase().includes(q)
        );
      }
    }
    return list;
  }, [activeAction, simFilter, searchQuery]);

  const activeSelectedIds = selectedIds[activeActionId] ?? [];
  const visibleSelectedTargets = useMemo(
    () => visibleTargets.filter((item) => activeSelectedIds.includes(item.id)),
    [visibleTargets, activeSelectedIds]
  );
  const selectedBytes = useMemo(
    () => visibleSelectedTargets.reduce((acc, item) => acc + item.bytes, 0),
    [visibleSelectedTargets]
  );

  function toggleTarget(id: string) {
    setSelectedIds((prev) => {
      const current = prev[activeActionId] ?? [];
      const next = current.includes(id)
        ? current.filter((x) => x !== id)
        : [...current, id];
      return { ...prev, [activeActionId]: next };
    });
  }

  function toggleSelectAllVisible() {
    const visibleIds = visibleTargets.map((item) => item.id);
    const allSelected =
      visibleIds.length > 0 && visibleIds.every((id) => activeSelectedIds.includes(id));

    setSelectedIds((prev) => {
      const current = prev[activeActionId] ?? [];
      const next = allSelected
        ? current.filter((id) => !visibleIds.includes(id))
        : Array.from(new Set([...current, ...visibleIds]));
      return { ...prev, [activeActionId]: next };
    });
  }

  async function handleConfirmClear() {
    if (!activeAction || visibleSelectedTargets.length === 0) return;
    setBusy(true);
    setActionError(null);
    setLastReport(null);
    try {
      const report = await invoke<ClearReport>("clear_cache", {
        actionId: activeAction.id,
        targetIds: visibleSelectedTargets.map((item) => item.id),
      });
      setConfirmOpen(false);
      setLastReport(report);
      await refreshSnapshot();
    } catch (err) {
      setConfirmOpen(false);
      setActionError(err instanceof Error ? err.message : String(err));
      await refreshSnapshot();
    } finally {
      setBusy(false);
    }
  }

  async function handleInstallUpdate() {
    if (!updateInfo?.download_url) return;
    setInstallingUpdate(true);
    setUpdateError(null);
    setUpdateProgress({ stage: "downloading", downloaded: 0, total: updateInfo.asset_size, percent: 0 });
    try {
      await invoke("install_update", {
        downloadUrl: updateInfo.download_url,
        assetName: updateInfo.asset_name,
        checksumUrl: updateInfo.checksum_url,
      });
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
      setInstallingUpdate(false);
    }
  }

  const allVisibleSelected =
    visibleTargets.length > 0 &&
    visibleTargets.every((item) => activeSelectedIds.includes(item.id));

  return (
    <div className="app">
      <header className="titlebar" data-tauri-drag-region>
        <div className="titlebar-brand" data-tauri-drag-region>
          <BrandMark />
          <strong>{t.appTitle}</strong>
        </div>

        <div className="titlebar-right">
          {updateInfo?.update_available ? (
            <button
              type="button"
              className="update-pill"
              onClick={() => setUpdateModalOpen(true)}
            >
              <span className="update-dot" />
              {t.updatePill(updateInfo.latest_version)}
            </button>
          ) : null}

          <button
            type="button"
            className="lang-btn"
            onClick={() => setLang((prev) => (prev === "pt" ? "en" : "pt"))}
          >
            {lang === "pt" ? "PT" : "EN"}
          </button>

          <div className="titlebar-actions">
            <button
              type="button"
              className="window-btn"
              onClick={() => appWindow.minimize()}
              aria-label={t.minimize}
            >
              <svg viewBox="0 0 12 12" aria-hidden="true">
                <rect x="2" y="5.25" width="8" height="1.5" fill="currentColor" />
              </svg>
            </button>
            <button
              type="button"
              className="window-btn close"
              onClick={() => appWindow.close()}
              aria-label={t.close}
            >
              <svg viewBox="0 0 12 12" aria-hidden="true">
                <path
                  d="M3.2 3.2 8.8 8.8M8.8 3.2 3.2 8.8"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  fill="none"
                />
              </svg>
            </button>
          </div>
        </div>
      </header>

      <main className="page">
        {snapshot?.sim_running ? (
          <p className="banner danger">{t.simRunning(snapshot.running_sims)}</p>
        ) : null}

        {loadError ? <p className="banner warn">{loadError}</p> : null}

        {scanning && !snapshot ? (
          <p className="banner">{t.scanningBanner}</p>
        ) : null}

        {updateNotice ? <p className="banner ok">{updateNotice}</p> : null}

        <div className="home-split">
          {/* Left column: Categories (WASM + GPU Shader) + Detected Installations */}
          <section className="home-column">
            <div className="home-heading">
              <h1>{t.removeCache}</h1>
            </div>

            <div className="home-groups">
              <section className="home-group">
                <h2 className="home-group-title">{t.groupSim}</h2>
                <div className="home-list">
                  <button
                    type="button"
                    className={`home-row${activeActionId === "wasm" ? " active" : ""}`}
                    onClick={() => {
                      setActiveActionId("wasm");
                      setActionError(null);
                      setLastReport(null);
                    }}
                  >
                    <div className="home-row-inner">
                      <div className="home-row-icon">
                        <ActionIcon id="wasm" />
                      </div>
                      <div className="home-row-main">
                        <p className="home-row-name">{t.wasmTitle}</p>
                        <p className="home-row-sub">
                          {t.aircraftCount(wasmAction?.targets.length ?? 0)}
                        </p>
                      </div>
                      <div className="home-row-meta">
                        <span
                          className={`size-chip${(wasmAction?.bytes ?? 0) === 0 ? " muted" : ""}`}
                        >
                          {formatBytes(wasmAction?.bytes ?? 0)}
                        </span>
                      </div>
                    </div>
                  </button>
                </div>
              </section>

              <section className="home-group">
                <h2 className="home-group-title">{t.groupGeneral}</h2>
                <div className="home-list">
                  <button
                    type="button"
                    className={`home-row${activeActionId === "shaders" ? " active" : ""}`}
                    onClick={() => {
                      setActiveActionId("shaders");
                      setActionError(null);
                      setLastReport(null);
                    }}
                  >
                    <div className="home-row-inner">
                      <div className="home-row-icon">
                        <ActionIcon id="shaders" />
                      </div>
                      <div className="home-row-main">
                        <p className="home-row-name">{t.shadersTitle}</p>
                        <p className="home-row-sub">
                          {t.locationCount(shadersAction?.targets.length ?? 0)}
                        </p>
                      </div>
                      <div className="home-row-meta">
                        <span
                          className={`size-chip${(shadersAction?.bytes ?? 0) === 0 ? " muted" : ""}`}
                        >
                          {formatBytes(shadersAction?.bytes ?? 0)}
                        </span>
                      </div>
                    </div>
                  </button>
                </div>
              </section>

              <div className="install-box">
                <p className="install-box-title">{t.detectedInstalls}</p>
                {snapshot && snapshot.installations.length > 0 ? (
                  snapshot.installations.map((inst) => (
                    <div
                      key={`${inst.sim}-${inst.origin}`}
                      className="install-item"
                      title={inst.wasm_path}
                    >
                      <span>
                        <span className="install-item-dot" />
                        {inst.sim}
                      </span>
                      <span className="install-item-origin">{inst.origin}</span>
                    </div>
                  ))
                ) : (
                  <span className="install-item-origin">
                    {scanning ? t.scanning : t.noInstallsDetected}
                  </span>
                )}
              </div>
            </div>
          </section>

          {/* Right column: Selectable targets list for WASM or GPU Shaders */}
          <section className="home-column">
            <div className="action-pane">
              <div className="subpage-header">
                <div className="subpage-title-wrap">
                  <span className="subpage-icon">
                    <ActionIcon id={activeActionId} />
                  </span>
                  <h3>
                    {activeActionId === "wasm" ? t.wasmTitle : t.shadersTitle}
                  </h3>
                </div>
                <span className="size-chip">
                  {formatBytes(selectedBytes)}
                </span>
              </div>

              <p
                className={`subpage-note${activeActionId === "shaders" ? " warn" : ""}`}
              >
                {activeActionId === "wasm"
                  ? t.wasmWarning
                  : (shadersAction?.warning ?? t.shadersWarningFallback)}
              </p>

              {activeActionId === "wasm" && (wasmAction?.targets.length ?? 0) > 0 ? (
                <div className="filter-bar">
                  <input
                    type="text"
                    className="search-input"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t.searchPlaceholder}
                  />
                  {hasBothSims ? (
                    <div className="filter-pills">
                      {(["all", "MSFS 2024", "MSFS 2020"] as const).map((opt) => (
                        <button
                          key={opt}
                          type="button"
                          className={`filter-pill${simFilter === opt ? " active" : ""}`}
                          onClick={() => setSimFilter(opt)}
                        >
                          {opt === "all" ? t.filterAll : opt}
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
              ) : null}

              {actionError ? <p className="banner warn">{actionError}</p> : null}

              {lastReport && lastReport.action_id === activeActionId ? (
                <>
                  {lastReport.deleted_files > 0 && lastReport.errors.length === 0 ? (
                    <p className="banner ok">
                      {t.clearedSuccess(
                        lastReport.deleted_files,
                        formatBytes(lastReport.freed_bytes)
                      )}
                    </p>
                  ) : null}
                  {lastReport.nothing_to_clear ? (
                    <p className="banner">{t.nothingToClear}</p>
                  ) : null}
                  {lastReport.errors.length > 0 ? (
                    <div className="banner warn">
                      {lastReport.errors.map((errMsg, idx) => (
                        <div key={idx}>{errMsg}</div>
                      ))}
                    </div>
                  ) : null}
                </>
              ) : null}

              <div className="target-list">
                {visibleTargets.length > 0 ? (
                  visibleTargets.map((target) => {
                    const checked = activeSelectedIds.includes(target.id);
                    const isEmpty = target.bytes === 0;
                    return (
                      <button
                        key={target.id}
                        type="button"
                        className={`target-card${isEmpty ? " empty" : ""}`}
                        onClick={() => toggleTarget(target.id)}
                        title={target.path}
                      >
                        <span
                          className={`target-check${checked ? " on" : ""}`}
                          aria-hidden="true"
                        >
                          {checked ? <CheckIcon /> : null}
                        </span>
                        <div className="target-info">
                          <div className="target-label-row">
                            <p className="target-label">{target.label}</p>
                            {target.sim ? (
                              <span
                                className={`badge ${
                                  target.sim === "MSFS 2024" ? "sim-2024" : "sim-2020"
                                }`}
                              >
                                {target.sim}
                              </span>
                            ) : null}
                            {target.origin ? (
                              <span className="badge">{target.origin}</span>
                            ) : null}
                            {target.edition &&
                            target.edition !== "Packages" &&
                            target.sim === "MSFS 2024" ? (
                              <span className="badge">{target.edition}</span>
                            ) : null}
                          </div>
                          <p className="target-path">{target.path}</p>
                        </div>
                        <span className="size-chip">{formatBytes(target.bytes)}</span>
                      </button>
                    );
                  })
                ) : (
                  <p className="empty-copy">
                    {scanning
                      ? t.scanningBanner
                      : activeActionId === "wasm"
                        ? (wasmAction?.targets.length ?? 0) > 0
                          ? t.noSearchMatch
                          : t.noWasmFound
                        : t.noShadersFound}
                  </p>
                )}
              </div>

              <div className="action-footer">
                {visibleTargets.length > 0 ? (
                  <button
                    type="button"
                    className="ghost-btn"
                    onClick={toggleSelectAllVisible}
                    disabled={busy}
                  >
                    {allVisibleSelected ? t.deselectAll : t.selectAll}
                  </button>
                ) : null}
                {visibleSelectedTargets.length > 0 ? (
                  <span className="selected-summary">
                    {visibleSelectedTargets.length} / {visibleTargets.length}
                  </span>
                ) : null}
                <button
                  type="button"
                  className="accent-btn"
                  onClick={() => setConfirmOpen(true)}
                  disabled={
                    busy ||
                    visibleSelectedTargets.length === 0 ||
                    Boolean(snapshot?.sim_running)
                  }
                >
                  {busy ? t.working : t.clearBtn}
                </button>
              </div>
            </div>
          </section>
        </div>

        <footer className="home-footer">
          <button
            type="button"
            className="ghost-btn"
            onClick={() => {
              setLastReport(null);
              setUpdateNotice(null);
              refreshSnapshot();
            }}
            disabled={scanning || busy}
          >
            {scanning ? t.scanning : t.rescan}
          </button>

          <button
            type="button"
            className="ghost-btn"
            onClick={() => runUpdateCheck(true)}
            disabled={checkingUpdate}
          >
            {checkingUpdate ? t.checkingUpdates : t.checkUpdates}
          </button>

          <span className="version">
            {t.versionLabel} {snapshot?.version ?? "…"}
          </span>
        </footer>
      </main>

      {/* Confirmation modal */}
      {confirmOpen && activeAction ? (
        <div className="modal-backdrop">
          <div className="modal">
            <button
              type="button"
              className="modal-close"
              onClick={() => setConfirmOpen(false)}
              disabled={busy}
              aria-label={t.close}
            >
              <CloseIcon />
            </button>
            <h3>{t.confirmTitle}</h3>
            <p>
              {activeAction.id === "wasm"
                ? t.confirmWasm(
                    visibleSelectedTargets.length,
                    formatBytes(selectedBytes)
                  )
                : t.confirmShaders(
                    visibleSelectedTargets.length,
                    formatBytes(selectedBytes)
                  )}
            </p>
            <div className="modal-actions">
              <button
                type="button"
                className="ghost-btn"
                onClick={() => setConfirmOpen(false)}
                disabled={busy}
              >
                {t.cancel}
              </button>
              <button
                type="button"
                className="accent-btn"
                onClick={handleConfirmClear}
                disabled={busy || Boolean(snapshot?.sim_running)}
              >
                {busy ? t.working : t.confirm}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {/* Auto-update modal with changelog */}
      {updateModalOpen && updateInfo?.update_available ? (
        <UpdateModal
          update={updateInfo}
          lang={lang}
          installing={installingUpdate}
          progress={updateProgress}
          error={updateError}
          onDismiss={() => setUpdateModalOpen(false)}
          onInstall={handleInstallUpdate}
        />
      ) : null}
    </div>
  );
}

export default App;
