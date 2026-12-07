export type Lang = "pt" | "en";

export function detectDefaultLang(): Lang {
  const nav = (navigator.language || "pt-BR").toLowerCase();
  return nav.startsWith("pt") ? "pt" : "en";
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / 1024 ** idx;
  return `${val >= 10 || idx === 0 ? val.toFixed(0) : val.toFixed(1)}\u00a0${units[idx]}`;
}

export const STRINGS = {
  pt: {
    appTitle: "GRD WASM Clean",
    removeCache: "Limpar cache",
    groupSim: "Flight Simulator",
    groupGeneral: "Geral",
    wasmTitle: "WASM",
    shadersTitle: "GPU Shader",
    wasmWarning:
      "Remove os arquivos compilados e work de cada aeronave selecionada, preservando license.key e MCDU.DataLinkAddr.cfg.",
    shadersWarningFallback:
      "Caches de shader do driver são compartilhados com outros jogos. O driver de vídeo pode manter alguns arquivos bloqueados enquanto estiver em uso.",
    simRunning: (sims: string[]) =>
      `${sims.join(" / ")} está em execução. Feche o simulador antes de limpar o cache.`,
    scanningBanner: "Escaneando pastas WASM e caches de GPU Shader…",
    searchPlaceholder: "Buscar avião, fabricante ou pasta…",
    filterAll: "Todos",
    aircraftCount: (n: number) => (n === 1 ? "1 aeronave" : `${n} aeronaves`),
    locationCount: (n: number) => (n === 1 ? "1 pasta" : `${n} pastas`),
    noWasmFound: "Nenhum pacote WASM encontrado nas pastas do MSFS 2024 ou MSFS 2020.",
    noShadersFound: "Nenhuma pasta de cache de shader encontrada.",
    noSearchMatch: "Nenhuma aeronave encontrada com esse filtro.",
    detectedInstalls: "Instalações detectadas",
    noInstallsDetected: "Nenhuma pasta WASM do MSFS detectada.",
    selectAll: "Selecionar todos",
    deselectAll: "Desmarcar todos",
    clearBtn: "Limpar",
    working: "Limpando…",
    rescan: "Reescanear",
    scanning: "Escaneando…",
    checkUpdates: "Atualizações",
    checkingUpdates: "Verificando…",
    upToDate: "Você já está na versão mais recente.",
    versionLabel: "Versão",
    confirmTitle: "Limpar selecionados?",
    confirmWasm: (count: number, size: string) =>
      `${count} pacote${count === 1 ? "" : "s"} WASM será${count === 1 ? "" : "ão"} limpo${count === 1 ? "" : "s"} (${size}). license.key e MCDU.DataLinkAddr.cfg serão preservados. O simulador recompilará o WASM no próximo voo.`,
    confirmShaders: (count: number, size: string) =>
      `${count} pasta${count === 1 ? "" : "s"} de GPU Shader será${count === 1 ? "" : "ão"} limpa${count === 1 ? "" : "s"} (${size}). O driver e o MSFS recriarão os shaders automaticamente.`,
    cancel: "Cancelar",
    confirm: "Confirmar",
    clearedSuccess: (files: number, size: string) =>
      `Limpeza concluída: ${files} arquivo${files === 1 ? "" : "s"} removido${files === 1 ? "" : "s"} (${size} liberados).`,
    nothingToClear: "Nenhum arquivo precisava ser removido.",
    updatePill: (v: string) => `Atualização v${v}`,
    updateModalTitle: "Nova atualização disponível",
    updateChangelogLabel: "O que mudou",
    updateNoChangelog: "Melhorias gerais e correções de estabilidade.",
    updateLater: "Agora não",
    updateNow: "Atualizar agora",
    updateOpenGithub: "Abrir no GitHub",
    updateDownloading: (pct: number | null, dl: string, total: string | null) =>
      pct !== null
        ? `Baixando atualização… ${pct}% (${dl}${total ? ` / ${total}` : ""})`
        : `Baixando atualização… (${dl})`,
    updateVerifying: "Verificando integridade SHA-256…",
    updateApplying: "Aplicando atualização e reiniciando…",
    updateNoExeAsset:
      "Esta release ainda não possui um arquivo .exe anexado. Abra o GitHub para acompanhar.",
    minimize: "Minimizar",
    close: "Fechar",
  },
  en: {
    appTitle: "GRD WASM Clean",
    removeCache: "Remove cache",
    groupSim: "Flight Simulator",
    groupGeneral: "General",
    wasmTitle: "WASM",
    shadersTitle: "GPU Shader",
    wasmWarning:
      "Deletes compiled WASM and work files for selected aircraft while preserving license.key and MCDU.DataLinkAddr.cfg.",
    shadersWarningFallback:
      "Driver shader caches are shared with other games. Your GPU driver may keep active files locked until closed or rebooted.",
    simRunning: (sims: string[]) =>
      `${sims.join(" / ")} is still running. Close the simulator before clearing caches.`,
    scanningBanner: "Scanning MSFS WASM packages and GPU shader caches…",
    searchPlaceholder: "Filter aircraft, publisher or folder…",
    filterAll: "All",
    aircraftCount: (n: number) => (n === 1 ? "1 aircraft" : `${n} aircraft`),
    locationCount: (n: number) => (n === 1 ? "1 location" : `${n} locations`),
    noWasmFound: "No WASM aircraft packages found in MSFS 2024 or MSFS 2020.",
    noShadersFound: "No GPU shader cache folders detected.",
    noSearchMatch: "No aircraft match your current filter.",
    detectedInstalls: "Detected installations",
    noInstallsDetected: "No MSFS WASM folders detected.",
    selectAll: "Select all",
    deselectAll: "Deselect all",
    clearBtn: "Clear",
    working: "Working…",
    rescan: "Rescan",
    scanning: "Scanning…",
    checkUpdates: "Check updates",
    checkingUpdates: "Checking…",
    upToDate: "You are already on the latest version.",
    versionLabel: "Version",
    confirmTitle: "Clear selected?",
    confirmWasm: (count: number, size: string) =>
      `${count} WASM package${count === 1 ? "" : "s"} will be cleared (${size}). license.key and MCDU.DataLinkAddr.cfg will be preserved. MSFS will recompile WASM on next load.`,
    confirmShaders: (count: number, size: string) =>
      `${count} GPU shader location${count === 1 ? "" : "s"} will be cleared (${size}). Your GPU driver and MSFS will rebuild them as needed.`,
    cancel: "Cancel",
    confirm: "Confirm",
    clearedSuccess: (files: number, size: string) =>
      `Done: ${files} file${files === 1 ? "" : "s"} removed (${size} freed).`,
    nothingToClear: "Nothing needed to be cleared.",
    updatePill: (v: string) => `Update v${v}`,
    updateModalTitle: "Update available",
    updateChangelogLabel: "What's new",
    updateNoChangelog: "General improvements and bug fixes.",
    updateLater: "Not now",
    updateNow: "Update now",
    updateOpenGithub: "Open on GitHub",
    updateDownloading: (pct: number | null, dl: string, total: string | null) =>
      pct !== null
        ? `Downloading update… ${pct}% (${dl}${total ? ` / ${total}` : ""})`
        : `Downloading update… (${dl})`,
    updateVerifying: "Verifying SHA-256 checksum…",
    updateApplying: "Applying update and restarting…",
    updateNoExeAsset:
      "This release does not include a standalone .exe asset yet. Open GitHub to inspect.",
    minimize: "Minimize",
    close: "Close",
  },
} as const;
