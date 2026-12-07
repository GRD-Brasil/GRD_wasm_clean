use serde::Serialize;
use std::collections::HashSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::updater;

const MSFS2024_STORE_PKG: &str = "Microsoft.Limitless_8wekyb3d8bbwe";
const MSFS2020_STORE_PKG: &str = "Microsoft.FlightSimulator_8wekyb3d8bbwe";
const MSFS2024_STEAM_APP_ID: &str = "2537590";
const MSFS2020_STEAM_APP_ID: &str = "1250410";

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub version: String,
    pub update_repo: String,
    pub sim_running: bool,
    pub running_sims: Vec<String>,
    pub installations: Vec<SimInstallation>,
    pub actions: Vec<CacheAction>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimInstallation {
    pub sim: String,
    pub origin: String,
    pub wasm_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheAction {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub warning: Option<String>,
    pub bytes: u64,
    pub present: bool,
    pub targets: Vec<CacheTarget>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CacheTarget {
    pub id: String,
    pub label: String,
    pub folder_name: Option<String>,
    pub sim: Option<String>,
    pub edition: Option<String>,
    pub origin: Option<String>,
    pub vendor: Option<String>,
    pub path: String,
    pub kind: String,
    pub bytes: u64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClearReport {
    pub action_id: String,
    pub cleared_targets: usize,
    pub deleted_files: usize,
    pub freed_bytes: u64,
    pub locked_files: usize,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub nothing_to_clear: bool,
}

#[derive(Debug, Clone)]
struct EnvPaths {
    local_app_data: Option<PathBuf>,
    app_data: Option<PathBuf>,
    local_low: Option<PathBuf>,
    steam_libraries: Vec<PathBuf>,
}

impl EnvPaths {
    fn detect() -> Self {
        let local_app_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let app_data = env::var_os("APPDATA").map(PathBuf::from);
        let local_low = env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join("AppData").join("LocalLow"));
        let steam_libraries = detect_steam_libraries();
        Self {
            local_app_data,
            app_data,
            local_low,
            steam_libraries,
        }
    }
}

pub fn build_snapshot() -> Snapshot {
    let env_paths = EnvPaths::detect();
    let running_sims = detect_running_sims();
    let sim_running = !running_sims.is_empty();

    let (installations, wasm_action) = scan_wasm_action(&env_paths);
    let shaders_action = scan_shader_action(&env_paths);

    Snapshot {
        version: env!("CARGO_PKG_VERSION").to_string(),
        update_repo: updater::update_repo().to_string(),
        sim_running,
        running_sims,
        installations,
        actions: vec![wasm_action, shaders_action],
    }
}

pub fn clear_cache_action(action_id: &str, target_ids: Option<Vec<String>>) -> Result<ClearReport, String> {
    let running = detect_running_sims();
    if !running.is_empty() {
        return Err(format!(
            "Feche o {} antes de limpar os arquivos de cache.",
            running.join(" / ")
        ));
    }

    let env_paths = EnvPaths::detect();
    let action = match action_id {
        "wasm" => scan_wasm_action(&env_paths).1,
        "shaders" => scan_shader_action(&env_paths),
        other => return Err(format!("Ação desconhecida: {other}")),
    };

    let selected_targets: Vec<CacheTarget> = match target_ids {
        Some(ids) => {
            if ids.is_empty() {
                return Err("Nenhum item selecionado.".to_string());
            }
            let wanted: HashSet<String> = ids.into_iter().collect();
            let filtered: Vec<CacheTarget> = action
                .targets
                .into_iter()
                .filter(|t| wanted.contains(&t.id))
                .collect();
            if filtered.is_empty() {
                return Err("Nenhum item correspondente encontrado.".to_string());
            }
            filtered
        }
        None => action.targets,
    };

    let preserve_wasm = action_id == "wasm";
    let mut cleared_targets = 0usize;
    let mut total_deleted_files = 0usize;
    let mut total_freed_bytes = 0u64;
    let mut total_locked_files = 0usize;
    let mut skipped = Vec::new();
    let mut errors = Vec::new();

    for target in selected_targets {
        let path = PathBuf::from(&target.path);
        if !path.exists() {
            skipped.push(format!("{} (não encontrado)", target.label));
            continue;
        }

        let outcome = if target.kind == "file" {
            delete_single_file(&path)
        } else {
            clear_directory_contents(&path, preserve_wasm)
        };

        total_deleted_files += outcome.deleted_files;
        total_freed_bytes += outcome.freed_bytes;
        total_locked_files += outcome.locked_files;

        if outcome.deleted_files > 0 && outcome.locked_files == 0 && outcome.other_errors.is_empty()
        {
            cleared_targets += 1;
        } else if outcome.locked_files > 0 {
            if outcome.deleted_files > 0 {
                cleared_targets += 1;
            }
            let (owner, tip) = classify_locked_owner(&target.path);
            let msg = if outcome.deleted_files == 0 {
                format!(
                    "{}: arquivos bloqueados por {}. {}.",
                    target.label, owner, tip
                )
            } else {
                format!(
                    "{}: {} arquivos removidos, mas {} continuam bloqueados por {}. {}.",
                    target.label, outcome.deleted_files, outcome.locked_files, owner, tip
                )
            };
            errors.push(msg);
        } else if !outcome.other_errors.is_empty() {
            errors.push(format!(
                "{}: {}",
                target.label,
                outcome.other_errors.join("; ")
            ));
        } else {
            skipped.push(target.label);
        }
    }

    let nothing_to_clear = total_deleted_files == 0 && total_locked_files == 0 && errors.is_empty();

    Ok(ClearReport {
        action_id: action_id.to_string(),
        cleared_targets,
        deleted_files: total_deleted_files,
        freed_bytes: total_freed_bytes,
        locked_files: total_locked_files,
        skipped,
        errors,
        nothing_to_clear,
    })
}

/// Detect running MSFS 2024 or MSFS 2020 processes using Win32 Toolhelp32 API
/// (no external process spawning such as tasklist/powershell).
fn detect_running_sims() -> Vec<String> {
    let mut found_2024 = false;
    let mut found_2020 = false;

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return Vec::new();
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .to_ascii_lowercase();

                if exe_name == "flightsimulator2024.exe" {
                    found_2024 = true;
                } else if exe_name == "flightsimulator.exe" {
                    found_2020 = true;
                }

                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snapshot);
    }

    let mut sims = Vec::new();
    if found_2024 {
        sims.push("MSFS 2024".to_string());
    }
    if found_2020 {
        sims.push("MSFS 2020".to_string());
    }
    sims
}

fn scan_wasm_action(env_paths: &EnvPaths) -> (Vec<SimInstallation>, CacheAction) {
    struct WasmRoot {
        sim: &'static str,
        origin: &'static str,
        base_dir: PathBuf,
        subfolders: &'static [&'static str],
    }

    let mut candidate_roots = Vec::new();

    // MSFS 2024 Store / Xbox
    if let Some(local) = &env_paths.local_app_data {
        let store_2024 = local
            .join("Packages")
            .join(MSFS2024_STORE_PKG)
            .join("LocalState")
            .join("WASM");
        candidate_roots.push(WasmRoot {
            sim: "MSFS 2024",
            origin: "Store",
            base_dir: store_2024,
            subfolders: &["MSFS2024", "MSFS2020"],
        });

        // MSFS 2020 Store / Xbox
        let store_2020 = local
            .join("Packages")
            .join(MSFS2020_STORE_PKG)
            .join("LocalState")
            .join("packages");
        candidate_roots.push(WasmRoot {
            sim: "MSFS 2020",
            origin: "Store",
            base_dir: store_2020,
            subfolders: &[""],
        });
    }

    // MSFS 2024 Steam & MSFS 2020 Steam
    if let Some(roaming) = &env_paths.app_data {
        let steam_2024 = roaming.join("Microsoft Flight Simulator 2024").join("WASM");
        candidate_roots.push(WasmRoot {
            sim: "MSFS 2024",
            origin: "Steam",
            base_dir: steam_2024,
            subfolders: &["MSFS2024", "MSFS2020"],
        });

        let steam_2020 = roaming.join("Microsoft Flight Simulator").join("Packages");
        candidate_roots.push(WasmRoot {
            sim: "MSFS 2020",
            origin: "Steam",
            base_dir: steam_2020,
            subfolders: &[""],
        });
    }

    let mut installations = Vec::new();
    let mut targets = Vec::new();
    let mut seen_paths = HashSet::new();

    for root in candidate_roots {
        if !root.base_dir.is_dir() {
            continue;
        }

        installations.push(SimInstallation {
            sim: root.sim.to_string(),
            origin: root.origin.to_string(),
            wasm_path: root.base_dir.to_string_lossy().to_string(),
        });

        for &sub in root.subfolders {
            let scan_dir = if sub.is_empty() {
                root.base_dir.clone()
            } else {
                root.base_dir.join(sub)
            };

            let Ok(entries) = fs::read_dir(&scan_dir) else {
                continue;
            };

            let edition = if sub.is_empty() {
                "Packages".to_string()
            } else {
                sub.to_string()
            };

            for entry in entries.flatten() {
                let pkg_path = entry.path();
                if is_reparse_point(&pkg_path) || !pkg_path.is_dir() {
                    continue;
                }

                let canonical_key = fs::canonicalize(&pkg_path)
                    .unwrap_or_else(|_| pkg_path.clone())
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if !seen_paths.insert(canonical_key) {
                    continue;
                }

                let folder_name = entry.file_name().to_string_lossy().to_string();
                let bytes = dir_cleanable_size(&pkg_path, true);
                if bytes == 0 {
                    continue;
                }

                let (vendor, label) = format_aircraft_name(&folder_name);
                let id = format!(
                    "wasm_{}_{}_{}_{}",
                    root.sim.to_ascii_lowercase().replace(' ', ""),
                    root.origin.to_ascii_lowercase(),
                    edition.to_ascii_lowercase(),
                    folder_name.to_ascii_lowercase()
                );

                targets.push(CacheTarget {
                    id,
                    label,
                    folder_name: Some(folder_name),
                    sim: Some(root.sim.to_string()),
                    edition: Some(edition.clone()),
                    origin: Some(root.origin.to_string()),
                    vendor,
                    path: pkg_path.to_string_lossy().to_string(),
                    kind: "folder".to_string(),
                    bytes,
                    exists: true,
                });
            }
        }
    }

    targets.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.label.cmp(&b.label)));
    let total_bytes: u64 = targets.iter().map(|t| t.bytes).sum();
    let present = !targets.is_empty();

    let action = CacheAction {
        id: "wasm".to_string(),
        title: "WASM".to_string(),
        summary: "Pacotes WASM de todas as aeronaves no MSFS 2024 e MSFS 2020.".to_string(),
        warning: Some(
            "Remove os arquivos compilados e dados WASM de cada aeronave selecionada, preservando license.key e MCDU.DataLinkAddr.cfg."
                .to_string(),
        ),
        bytes: total_bytes,
        present,
        targets,
    };

    (installations, action)
}

fn scan_shader_action(env_paths: &EnvPaths) -> CacheAction {
    let mut targets: Vec<CacheTarget> = Vec::new();
    let mut seen_paths = HashSet::new();

    let mut push_folder = |id: String, label: &str, vendor: &str, sim: Option<&str>, path: PathBuf| {
        if !path.is_dir() || is_reparse_point(&path) {
            return;
        }
        let key = fs::canonicalize(&path)
            .unwrap_or_else(|_| path.clone())
            .to_string_lossy()
            .to_ascii_lowercase();
        if !seen_paths.insert(key) {
            return;
        }

        let bytes = dir_cleanable_size(&path, false);
        targets.push(CacheTarget {
            id,
            label: label.to_string(),
            folder_name: None,
            sim: sim.map(str::to_string),
            edition: None,
            origin: None,
            vendor: Some(vendor.to_string()),
            path: path.to_string_lossy().to_string(),
            kind: "folder".to_string(),
            bytes,
            exists: true,
        });
    };

    // Exact shader cache targets from FSS Support App + Intel GPU shader caches
    if let Some(local) = &env_paths.local_app_data {
        let local_targets = [
            ("amd_dxcache", "AMD DxCache", "AMD", "AMD\\DxCache"),
            ("amd_dx9cache", "AMD DX9Cache", "AMD", "AMD\\DX9Cache"),
            ("amd_dxccache", "AMD DxcCache", "AMD", "AMD\\DxcCache"),
            ("amd_oglcache", "AMD OglCache", "AMD", "AMD\\OglCache"),
            ("d3dscache", "DirectX D3DSCache", "DirectX", "D3DSCache"),
            ("nvidia_glcache", "NVIDIA GLCache", "NVIDIA", "NVIDIA\\GLCache"),
            ("nvidia_dxcache", "NVIDIA DXCache", "NVIDIA", "NVIDIA\\DXCache"),
            (
                "nvidia_perdriver_gl",
                "NVIDIA PerDriver GLCache",
                "NVIDIA",
                "NVIDIA\\PerDriverVersion\\GLCache",
            ),
            ("intel_local_shader", "Intel Local ShaderCache", "Intel", "Intel\\ShaderCache"),
            ("intel_local_dx", "Intel DXCache", "Intel", "Intel\\DXCache"),
        ];

        for (id, label, vendor, rel) in local_targets {
            push_folder(id.to_string(), label, vendor, None, local.join(rel));
        }
    }

    if let Some(roaming) = &env_paths.app_data {
        push_folder(
            "nvidia_compute".to_string(),
            "NVIDIA ComputeCache",
            "NVIDIA",
            None,
            roaming.join("NVIDIA").join("ComputeCache"),
        );
    }

    if let Some(local_low) = &env_paths.local_low {
        let low_targets = [
            (
                "nvidia_low_dx",
                "NVIDIA LocalLow DXCache",
                "NVIDIA",
                "NVIDIA\\PerDriverVersion\\DXCache",
            ),
            (
                "nvidia_low_gl",
                "NVIDIA LocalLow GLCache",
                "NVIDIA",
                "NVIDIA\\PerDriverVersion\\GLCache",
            ),
            (
                "nvidia_low_dx2",
                "NVIDIA LocalLow DXCache (legacy)",
                "NVIDIA",
                "NVIDIA\\DXCache",
            ),
            (
                "intel_low_shader",
                "Intel ShaderCache",
                "Intel",
                "Intel\\ShaderCache",
            ),
        ];

        for (id, label, vendor, rel) in low_targets {
            push_folder(id.to_string(), label, vendor, None, local_low.join(rel));
        }
    }

    // Steam shader caches for MSFS 2024 (2537590) and MSFS 2020 (1250410)
    for (idx, lib) in env_paths.steam_libraries.iter().enumerate() {
        let shader_2024 = lib
            .join("steamapps")
            .join("shadercache")
            .join(MSFS2024_STEAM_APP_ID);
        push_folder(
            format!("steam_shader_2024_{idx}"),
            "MSFS 2024 Steam Shader Cache",
            "Steam",
            Some("MSFS 2024"),
            shader_2024,
        );

        let shader_2020 = lib
            .join("steamapps")
            .join("shadercache")
            .join(MSFS2020_STEAM_APP_ID);
        push_folder(
            format!("steam_shader_2020_{idx}"),
            "MSFS 2020 Steam Shader Cache",
            "Steam",
            Some("MSFS 2020"),
            shader_2020,
        );
    }

    targets.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.label.cmp(&b.label)));
    let total_bytes: u64 = targets.iter().map(|t| t.bytes).sum();
    let present = !targets.is_empty();

    let has_nvidia = targets.iter().any(|t| t.vendor.as_deref() == Some("NVIDIA"));
    let has_amd = targets.iter().any(|t| t.vendor.as_deref() == Some("AMD"));
    let lock_hint = match (has_nvidia, has_amd) {
        (true, true) => {
            "O NVIDIA App ou AMD Software podem manter arquivos bloqueados até serem fechados, reiniciar o PC ou usar Modo de Segurança."
        }
        (true, false) => {
            "O NVIDIA App pode manter arquivos bloqueados até ser fechado, reiniciar o PC ou usar Modo de Segurança."
        }
        (false, true) => {
            "O AMD Software pode manter arquivos bloqueados até ser fechado, reiniciar o PC ou usar Modo de Segurança."
        }
        (false, false) => {
            "O driver de vídeo pode manter arquivos bloqueados até reiniciar o PC ou usar Modo de Segurança."
        }
    };

    CacheAction {
        id: "shaders".to_string(),
        title: "GPU Shader".to_string(),
        summary: "Caches de shader NVIDIA, AMD, Intel, DirectX e Steam (MSFS 2024/2020)."
            .to_string(),
        warning: Some(format!(
            "Caches de shader do driver são compartilhados com outros jogos. {lock_hint}"
        )),
        bytes: total_bytes,
        present,
        targets,
    }
}

fn detect_steam_libraries() -> Vec<PathBuf> {
    let mut libs = Vec::new();
    let mut seen = HashSet::new();

    let Some(steam_root) = read_steam_path_from_registry() else {
        return libs;
    };

    let mut push_lib = |p: PathBuf| {
        let norm = p.to_string_lossy().to_ascii_lowercase();
        if p.is_dir() && seen.insert(norm) {
            libs.push(p);
        }
    };

    push_lib(steam_root.clone());

    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(&vdf_path) {
        for parsed in parse_steam_library_vdf(&content) {
            push_lib(PathBuf::from(parsed));
        }
    }

    libs
}

fn read_steam_path_from_registry() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey("Software\\Valve\\Steam").ok()?;
    let raw: String = key.get_value("SteamPath").ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(raw.replace('/', "\\")))
}

pub fn parse_steam_library_vdf(content: &str) -> Vec<String> {
    let mut results = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let parts: Vec<&str> = trimmed.split('"').collect();
        // Format: "path"    "D:\\SteamLibrary"
        if parts.len() >= 4 && parts[1].eq_ignore_ascii_case("path") {
            let unescaped = parts[3].replace("\\\\", "\\");
            if !unescaped.is_empty() {
                results.push(unescaped);
            }
        }
    }
    results
}

fn is_reparse_point(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
        .unwrap_or(false)
}

pub fn is_preserved_wasm_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.eq_ignore_ascii_case("license.key") || name.eq_ignore_ascii_case("MCDU.DataLinkAddr.cfg")
}

fn dir_cleanable_size(dir: &Path, preserve_wasm: bool) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if is_reparse_point(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            total = total.saturating_add(dir_cleanable_size(&path, preserve_wasm));
        } else if meta.is_file() {
            if preserve_wasm && is_preserved_wasm_file(&path) {
                continue;
            }
            total = total.saturating_add(meta.len());
        }
    }

    total
}

#[derive(Default)]
struct DeleteOutcome {
    deleted_files: usize,
    freed_bytes: u64,
    locked_files: usize,
    other_errors: Vec<String>,
}

fn clear_readonly(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn is_locked_io_error(err: &io::Error) -> bool {
    match err.raw_os_error() {
        // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33)
        Some(5 | 32 | 33) => true,
        _ => err.kind() == io::ErrorKind::PermissionDenied,
    }
}

fn delete_single_file(path: &Path) -> DeleteOutcome {
    let mut out = DeleteOutcome::default();
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    clear_readonly(path);
    match fs::remove_file(path) {
        Ok(()) => {
            out.deleted_files += 1;
            out.freed_bytes += size;
        }
        Err(err) if is_locked_io_error(&err) => {
            out.locked_files += 1;
        }
        Err(err) if err.kind() != io::ErrorKind::NotFound => {
            out.other_errors.push(err.to_string());
        }
        Err(_) => {}
    }
    out
}

fn clear_directory_contents(root: &Path, preserve_wasm: bool) -> DeleteOutcome {
    let mut out = DeleteOutcome::default();
    clear_dir_recursive(root, true, preserve_wasm, &mut out);
    out
}

fn clear_dir_recursive(
    dir: &Path,
    is_root: bool,
    preserve_wasm: bool,
    out: &mut DeleteOutcome,
) -> bool {
    let mut kept_anything = false;
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if is_reparse_point(&path) {
            kept_anything = true;
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };

        if meta.is_dir() {
            let sub_kept = clear_dir_recursive(&path, false, preserve_wasm, out);
            if sub_kept {
                kept_anything = true;
            }
        } else if meta.is_file() {
            if preserve_wasm && is_preserved_wasm_file(&path) {
                kept_anything = true;
                continue;
            }
            let size = meta.len();
            clear_readonly(&path);
            match fs::remove_file(&path) {
                Ok(()) => {
                    out.deleted_files += 1;
                    out.freed_bytes = out.freed_bytes.saturating_add(size);
                }
                Err(err) if is_locked_io_error(&err) => {
                    out.locked_files += 1;
                    kept_anything = true;
                }
                Err(err) if err.kind() != io::ErrorKind::NotFound => {
                    if out.other_errors.len() < 3 {
                        out.other_errors.push(err.to_string());
                    }
                    kept_anything = true;
                }
                Err(_) => {}
            }
        }
    }

    if !is_root && !kept_anything {
        clear_readonly(dir);
        let _ = fs::remove_dir(dir);
    }

    kept_anything
}

fn classify_locked_owner(path: &str) -> (&'static str, &'static str) {
    let lower = path.replace('/', "\\").to_ascii_lowercase();
    if lower.contains("\\nvidia\\") {
        (
            "driver da NVIDIA",
            "Feche o MSFS e o NVIDIA App e tente novamente",
        )
    } else if lower.contains("\\amd\\") {
        (
            "driver da AMD",
            "Feche o MSFS e o AMD Software e tente novamente",
        )
    } else if lower.contains("\\intel\\") {
        (
            "driver da Intel",
            "Feche o MSFS e tente novamente",
        )
    } else if lower.contains("d3dscache") {
        (
            "driver de vídeo",
            "Feche o MSFS e o software da GPU e tente novamente",
        )
    } else if lower.contains("\\shadercache\\") {
        (
            "Steam ou MSFS",
            "Feche o MSFS e o Steam e tente novamente",
        )
    } else {
        ("outro processo", "Feche o MSFS e tente novamente")
    }
}

/// Converts raw MSFS WASM package directory names (e.g. `pmdg-aircraft-77w`,
/// `fss-aircraft-e195`, `inibuilds-aircraft-a350`, `fnx-aircraft-320`) into
/// clean, human-readable aircraft names + vendor tags.
pub fn format_aircraft_name(folder: &str) -> (Option<String>, String) {
    let lower = folder.to_ascii_lowercase();

    let vendor_prefixes: &[(&str, &str)] = &[
        ("pmdg-aircraft-", "PMDG"),
        ("pmdg-", "PMDG"),
        ("fnx-aircraft-", "Fenix"),
        ("fenix-aircraft-", "Fenix"),
        ("fss-aircraft-", "FSS"),
        ("fss-", "FSS"),
        ("inibuilds-aircraft-", "iniBuilds"),
        ("inibuilds-", "iniBuilds"),
        ("flybywire-aircraft-", "FlyByWire"),
        ("flybywire-", "FlyByWire"),
        ("ifly-aircraft-", "iFly"),
        ("ifly-", "iFly"),
        ("leonardo-aircraft-", "Leonardo"),
        ("flythemaddogx", "Leonardo"),
        ("tfdi-aircraft-", "TFDi"),
        ("tfdidesign-aircraft-", "TFDi"),
        ("justflight-aircraft-", "JustFlight"),
        ("asobo-aircraft-", "Asobo"),
        ("microsoft-aircraft-", "Microsoft"),
        ("blacksquare-aircraft-", "Black Square"),
        ("bksq-aircraft-", "Black Square"),
        ("headwindsim-aircraft-", "Headwind"),
        ("horizon-aircraft-", "Horizon"),
        ("kuro-aircraft-", "Kuro"),
        ("a2a-aircraft-", "A2A"),
        ("carenado-aircraft-", "Carenado"),
        ("fsw-aircraft-", "Flysimware"),
        ("blackbird-aircraft-", "Blackbird"),
        ("milviz-aircraft-", "Milviz"),
        ("azurpoly-aircraft-", "AzurPoly"),
        ("gotfriends-aircraft-", "Got Friends"),
        ("indiafoxtecho-aircraft-", "IndiaFoxtEcho"),
        ("cows-aircraft-", "COWS"),
        ("bluebird-aircraft-", "BlueBird"),
        ("cockspur-aircraft-", "Cockspur"),
        ("srg-aircraft-", "SimWorks"),
        ("sws-aircraft-", "SimWorks"),
        ("lvt-aircraft-", "LVFR"),
        ("lvfr-aircraft-", "LVFR"),
        ("fslabs-aircraft-", "FSLabs"),
        ("fslabs-", "FSLabs"),
        ("aerosoft-aircraft-", "Aerosoft"),
        ("aerosoft-", "Aerosoft"),
        ("flightfx-aircraft-", "FlightFX"),
        ("hpg-aircraft-", "HPG"),
        ("taog-aircraft-", "Taog's Hangar"),
        ("miltech-aircraft-", "Miltech"),
        ("heatblur-aircraft-", "Heatblur"),
    ];

    let mut matched_vendor: Option<&str> = None;
    let mut remainder = folder;

    for &(prefix, vendor) in vendor_prefixes {
        if lower.starts_with(prefix) {
            matched_vendor = Some(vendor);
            remainder = folder.get(prefix.len()..).unwrap_or("");
            break;
        }
    }

    // Special readable formatting for well-known aircraft codes
    let pretty_model = prettify_model_tokens(remainder);

    match (matched_vendor, pretty_model.is_empty()) {
        (Some(vendor), false) => (Some(vendor.to_string()), format!("{vendor} {pretty_model}")),
        (Some(vendor), true) => (Some(vendor.to_string()), vendor.to_string()),
        (None, false) => (None, pretty_model),
        (None, true) => (None, folder.to_string()),
    }
}

fn prettify_model_tokens(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(['-', '_', ' '])
        .filter(|t| !t.is_empty())
        .map(|tok| {
            let lower = tok.to_ascii_lowercase();
            match lower.as_str() {
                "ejets" => "E-Jets".to_string(),
                "freighter" => "Freighter".to_string(),
                "neo" => "NEO".to_string(),
                "max" => "MAX".to_string(),
                "max8" => "MAX 8".to_string(),
                "crj" => "CRJ".to_string(),
                "md11" => "MD-11".to_string(),
                "md82" => "MD-82".to_string(),
                "md83" => "MD-83".to_string(),
                "md88" => "MD-88".to_string(),
                "b727" => "Boeing 727".to_string(),
                "b737" => "Boeing 737".to_string(),
                "b738" => "Boeing 737-800".to_string(),
                "b777" => "Boeing 777".to_string(),
                "77w" => "777-300ER".to_string(),
                "77f" => "777F".to_string(),
                "77l" => "777-200LR".to_string(),
                "77er" => "777-200ER".to_string(),
                "736" => "737-600".to_string(),
                "737" => "737-700".to_string(),
                "738" => "737-800".to_string(),
                "739" => "737-900".to_string(),
                "727" => "727".to_string(),
                "a319" => "A319".to_string(),
                "a320" => "A320".to_string(),
                "a321" => "A321".to_string(),
                "a330" => "A330".to_string(),
                "a340" => "A340".to_string(),
                "a350" => "A350".to_string(),
                "a380" => "A380".to_string(),
                "a300" => "A300".to_string(),
                "a310" => "A310".to_string(),
                "319" => "A319".to_string(),
                "320" => "A320".to_string(),
                "321" => "A321".to_string(),
                "e170" => "E170".to_string(),
                "e175" => "E175".to_string(),
                "e190" => "E190".to_string(),
                "e195" => "E195".to_string(),
                "v2" => "v2".to_string(),
                "msfs2024" | "2024" => "2024".to_string(),
                _ => {
                    // Uppercase alphanumeric aircraft designations like b787, cj4, c172, tbm930, atr72, pa28, e195
                    let has_digit = tok.chars().any(|c| c.is_ascii_digit());
                    if has_digit && tok.len() <= 7 {
                        tok.to_ascii_uppercase()
                    } else {
                        let mut chars = tok.chars();
                        match chars.next() {
                            Some(first) => {
                                let mut s = first.to_uppercase().to_string();
                                s.push_str(&chars.as_str().to_ascii_lowercase());
                                s
                            }
                            None => String::new(),
                        }
                    }
                }
            }
        })
        .collect();

    tokens.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("grd_wasm_clean_{prefix}_{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_steam_vdf_libraries() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path"      "D:\\Games\\SteamLibrary"
    }
}
"#;
        let libs = parse_steam_library_vdf(sample);
        assert_eq!(
            libs,
            vec![
                r"C:\Program Files (x86)\Steam".to_string(),
                r"D:\Games\SteamLibrary".to_string()
            ]
        );
    }

    #[test]
    fn formats_all_aircraft_names_cleanly() {
        assert_eq!(
            format_aircraft_name("fss-aircraft-e195"),
            (Some("FSS".to_string()), "FSS E195".to_string())
        );
        assert_eq!(
            format_aircraft_name("pmdg-aircraft-77w"),
            (Some("PMDG".to_string()), "PMDG 777-300ER".to_string())
        );
        assert_eq!(
            format_aircraft_name("inibuilds-aircraft-a350"),
            (Some("iniBuilds".to_string()), "iniBuilds A350".to_string())
        );
        assert_eq!(
            format_aircraft_name("fnx-aircraft-320"),
            (Some("Fenix".to_string()), "Fenix A320".to_string())
        );
        assert_eq!(
            format_aircraft_name("flybywire-aircraft-a320-neo"),
            (Some("FlyByWire".to_string()), "FlyByWire A320 NEO".to_string())
        );
    }

    #[test]
    fn preserves_license_and_mcdu_cfg_when_clearing_wasm() {
        let root = make_temp_dir("wasm_clear");
        let work = root.join("work");
        fs::create_dir_all(&work).unwrap();

        fs::write(root.join("gauge.dll"), vec![1u8; 4096]).unwrap();
        fs::write(work.join("navdata.vfs"), vec![2u8; 2048]).unwrap();
        fs::write(work.join("license.key"), b"KEEP-ME").unwrap();
        fs::write(work.join("mcdu.datalinkaddr.cfg"), b"KEEP-TOO").unwrap();

        assert_eq!(dir_cleanable_size(&root, true), 4096 + 2048);

        let out = clear_directory_contents(&root, true);
        assert_eq!(out.deleted_files, 2);
        assert_eq!(out.freed_bytes, 4096 + 2048);
        assert_eq!(out.locked_files, 0);
        assert!(!root.join("gauge.dll").exists());
        assert!(!work.join("navdata.vfs").exists());
        assert!(work.join("license.key").exists());
        assert!(work.join("mcdu.datalinkaddr.cfg").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clears_shader_contents_while_keeping_root_folder() {
        let root = make_temp_dir("shader_clear");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(root.join("cache1.bin"), vec![0u8; 1024]).unwrap();
        fs::write(sub.join("cache2.bin"), vec![0u8; 512]).unwrap();

        let out = clear_directory_contents(&root, false);
        assert_eq!(out.deleted_files, 2);
        assert_eq!(out.freed_bytes, 1536);
        assert!(root.exists());
        assert!(!sub.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
