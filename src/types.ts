export interface SimInstallation {
  sim: string;
  origin: string;
  wasm_path: string;
}

export interface CacheTarget {
  id: string;
  label: string;
  folder_name: string | null;
  sim: string | null;
  edition: string | null;
  origin: string | null;
  vendor: string | null;
  path: string;
  kind: "folder" | "file" | string;
  bytes: number;
  exists: boolean;
}

export interface CacheAction {
  id: "wasm" | "shaders" | string;
  title: string;
  summary: string;
  warning: string | null;
  bytes: number;
  present: boolean;
  targets: CacheTarget[];
}

export interface Snapshot {
  version: string;
  update_repo: string;
  sim_running: boolean;
  running_sims: string[];
  installations: SimInstallation[];
  actions: CacheAction[];
}

export interface ClearReport {
  action_id: string;
  cleared_targets: number;
  deleted_files: number;
  freed_bytes: number;
  locked_files: number;
  skipped: string[];
  errors: string[];
  nothing_to_clear: boolean;
}

export interface UpdateInfo {
  update_available: boolean;
  current_version: string;
  latest_version: string;
  release_name: string;
  changelog: string;
  published_at: string | null;
  release_url: string;
  download_url: string | null;
  asset_name: string | null;
  asset_size: number | null;
  checksum_url: string | null;
}

export interface UpdateProgress {
  stage: "downloading" | "verifying" | "applying" | string;
  downloaded: number;
  total: number | null;
  percent: number | null;
}
