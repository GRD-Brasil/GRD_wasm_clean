use reqwest::blocking::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const DEFAULT_UPDATE_REPO: &str = "GRD-Brasil/GRD_wasm_clean";

pub fn update_repo() -> &'static str {
    match option_env!("GRD_UPDATE_REPO") {
        Some(repo) if !repo.is_empty() => repo,
        _ => DEFAULT_UPDATE_REPO,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub changelog: String,
    pub published_at: Option<String>,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgress {
    pub stage: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    draft: Option<bool>,
    prerelease: Option<bool>,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// Cleans up any leftover `<exe>.old` binary from a prior self-update.
/// Pure Rust std::fs cleanup — no cmd.exe, no powershell.exe, no temp batch scripts.
pub fn cleanup_old_binary_on_startup() {
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let old_exe = sibling_with_suffix(&current_exe, ".old");
    let new_exe = sibling_with_suffix(&current_exe, ".new");

    if !old_exe.exists() && !new_exe.exists() {
        return;
    }

    thread::spawn(move || {
        for _ in 0..12 {
            let mut done = true;
            if old_exe.exists() && fs::remove_file(&old_exe).is_err() {
                done = false;
            }
            if new_exe.exists() && fs::remove_file(&new_exe).is_err() {
                done = false;
            }
            if done {
                break;
            }
            thread::sleep(Duration::from_millis(300));
        }
    });
}

fn build_http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent(format!("GRD-WASM-Clean/{}", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("Falha ao inicializar cliente HTTP: {e}"))
}

pub fn check_for_update() -> Result<UpdateInfo, String> {
    let repo = update_repo();
    let current_str = env!("CARGO_PKG_VERSION").to_string();
    let current_ver = parse_semver(&current_str)?;

    let client = build_http_client(10)?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|e| format!("Não foi possível verificar atualizações: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(UpdateInfo {
            update_available: false,
            current_version: current_str.clone(),
            latest_version: current_str,
            release_name: String::new(),
            changelog: String::new(),
            published_at: None,
            release_url: format!("https://github.com/{repo}/releases"),
            download_url: None,
            asset_name: None,
            asset_size: None,
            checksum_url: None,
        });
    }

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub retornou status {} ao consultar releases.",
            resp.status()
        ));
    }

    let release: GitHubRelease = resp
        .json()
        .map_err(|e| format!("Resposta inválida da API do GitHub: {e}"))?;

    if release.draft.unwrap_or(false) || release.prerelease.unwrap_or(false) {
        return Ok(UpdateInfo {
            update_available: false,
            current_version: current_str.clone(),
            latest_version: current_str,
            release_name: String::new(),
            changelog: String::new(),
            published_at: None,
            release_url: release.html_url,
            download_url: None,
            asset_name: None,
            asset_size: None,
            checksum_url: None,
        });
    }

    let latest_clean = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let latest_ver = parse_semver(&latest_clean)?;
    let update_available = latest_ver > current_ver;

    let exe_asset = release.assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n.ends_with(".exe") && !n.contains("setup") && !n.contains("installer")
    }).or_else(|| {
        release
            .assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
    });

    let checksum_asset = release.assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n == "sha256sums.txt" || n.ends_with(".sha256")
    });

    let release_name = release
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("v{latest_clean}"));

    let changelog = release
        .body
        .unwrap_or_default()
        .trim()
        .to_string();

    Ok(UpdateInfo {
        update_available,
        current_version: current_str,
        latest_version: latest_clean,
        release_name,
        changelog,
        published_at: release.published_at,
        release_url: release.html_url,
        download_url: exe_asset.map(|a| a.browser_download_url.clone()),
        asset_name: exe_asset.map(|a| a.name.clone()),
        asset_size: exe_asset.map(|a| a.size),
        checksum_url: checksum_asset.map(|a| a.browser_download_url.clone()),
    })
}

/// Downloads the new standalone `.exe`, verifies its PE header and SHA-256 checksum
/// (when `SHA256SUMS.txt` is published on the release), swaps the running executable
/// atomically via NTFS rename (`current -> .old`, `.new -> current`), spawns the
/// updated executable directly, and exits the current process.
pub fn download_and_install_update(
    app: &AppHandle,
    download_url: &str,
    asset_name: Option<&str>,
    checksum_url: Option<&str>,
) -> Result<(), String> {
    validate_github_download_url(download_url)?;
    if let Some(cs_url) = checksum_url {
        validate_github_download_url(cs_url)?;
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável atual: {e}"))?;
    let new_exe = sibling_with_suffix(&current_exe, ".new");
    let old_exe = sibling_with_suffix(&current_exe, ".old");

    let emit_progress = |stage: &str, downloaded: u64, total: Option<u64>| {
        let percent = total
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8);
        let _ = app.emit(
            "update-progress",
            UpdateProgress {
                stage: stage.to_string(),
                downloaded,
                total,
                percent,
            },
        );
    };

    emit_progress("downloading", 0, None);

    let client = build_http_client(180)?;
    let mut response = client
        .get(download_url)
        .send()
        .map_err(|e| format!("Falha ao baixar a atualização: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "Falha no download (HTTP {}).",
            response.status()
        ));
    }

    let total = response.content_length();
    let mut file = File::create(&new_exe).map_err(|e| {
        format!(
            "Sem permissão para gravar a atualização na pasta do executável ({e}). Mova o .exe para uma pasta com permissão de escrita ou baixe manualmente no GitHub."
        )
    })?;

    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65_536];
    let mut downloaded = 0u64;
    let mut first_two = [0u8; 2];
    let mut first_filled = 0usize;
    let mut last_emitted_percent: Option<u8> = None;

    loop {
        let n = response.read(&mut buffer).map_err(|e| {
            let _ = fs::remove_file(&new_exe);
            format!("Erro durante o download: {e}")
        })?;
        if n == 0 {
            break;
        }
        if first_filled < 2 {
            let take = (2 - first_filled).min(n);
            first_two[first_filled..first_filled + take].copy_from_slice(&buffer[..take]);
            first_filled += take;
        }
        file.write_all(&buffer[..n]).map_err(|e| {
            let _ = fs::remove_file(&new_exe);
            format!("Erro ao salvar atualização: {e}")
        })?;
        hasher.update(&buffer[..n]);
        downloaded = downloaded.saturating_add(n as u64);

        let cur_pct = total
            .filter(|&t| t > 0)
            .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8);
        if cur_pct != last_emitted_percent || total.is_none() {
            last_emitted_percent = cur_pct;
            emit_progress("downloading", downloaded, total);
        }
    }

    file.flush().map_err(|e| {
        let _ = fs::remove_file(&new_exe);
        format!("Erro ao finalizar arquivo baixado: {e}")
    })?;
    drop(file);

    // Sanity check: must be a valid Windows PE executable ('MZ') and non-trivial size
    if first_two != *b"MZ" || downloaded < 100_000 {
        let _ = fs::remove_file(&new_exe);
        return Err("O arquivo baixado não é um executável Windows válido.".to_string());
    }

    // Optional SHA-256 verification against SHA256SUMS.txt
    if let Some(cs_url) = checksum_url {
        emit_progress("verifying", downloaded, total);
        let actual_hash = format!("{:x}", hasher.finalize());
        if let Ok(cs_resp) = client.get(cs_url).send() {
            if cs_resp.status().is_success() {
                if let Ok(cs_text) = cs_resp.text() {
                    if let Some(expected) = parse_sha256sums(&cs_text, asset_name) {
                        if !actual_hash.eq_ignore_ascii_case(&expected) {
                            let _ = fs::remove_file(&new_exe);
                            return Err(
                                "Falha na verificação de integridade (SHA-256 divergente). Atualização cancelada."
                                    .to_string(),
                            );
                        }
                    }
                }
            }
        }
    }

    emit_progress("applying", downloaded, total);

    // Clean stale .old if present
    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }

    // Native Windows atomic swap: Windows permits renaming a running .exe on NTFS
    fs::rename(&current_exe, &old_exe).map_err(|e| {
        let _ = fs::remove_file(&new_exe);
        format!("Não foi possível substituir o executável atual ({e}).")
    })?;

    if let Err(e) = fs::rename(&new_exe, &current_exe) {
        // Roll back immediately if final rename fails
        let _ = fs::rename(&old_exe, &current_exe);
        let _ = fs::remove_file(&new_exe);
        return Err(format!("Falha ao aplicar nova versão ({e})."));
    }

    // Relaunch the updated executable directly (zero shell/cmd/powershell)
    Command::new(&current_exe)
        .spawn()
        .map_err(|e| format!("Atualização aplicada, mas falhou ao reabrir o aplicativo ({e}). Abra o .exe manualmente."))?;

    app.exit(0);
    Ok(())
}

fn sibling_with_suffix(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

pub fn parse_semver(raw: &str) -> Result<Version, String> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    Version::parse(clean).map_err(|e| format!("Versão inválida '{raw}': {e}"))
}

pub fn validate_github_download_url(url: &str) -> Result<(), String> {
    let allowed = [
        "https://github.com/",
        "https://objects.githubusercontent.com/",
        "https://release-assets.githubusercontent.com/",
    ];
    if allowed.iter().any(|p| url.starts_with(p)) {
        Ok(())
    } else {
        Err("URL de download fora dos domínios oficiais do GitHub.".to_string())
    }
}

pub fn parse_sha256sums(text: &str, asset_name: Option<&str>) -> Option<String> {
    let wanted = asset_name.map(|s| s.to_ascii_lowercase());
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next().map(|f| f.trim_start_matches('*'));
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            match (&wanted, file) {
                (Some(w), Some(f)) if f.to_ascii_lowercase() == *w => return Some(hash.to_string()),
                (None, _) => return Some(hash.to_string()),
                _ => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semver_versions_with_or_without_v() {
        let v1 = parse_semver("1.0.0").unwrap();
        let v2 = parse_semver("v1.0.1").unwrap();
        assert!(v2 > v1);
    }

    #[test]
    fn validates_only_official_github_urls() {
        assert!(validate_github_download_url(
            "https://github.com/GRD-Brasil/GRD_wasm_clean/releases/download/v1.0.1/GRD-WASM-Clean.exe"
        )
        .is_ok());
        assert!(validate_github_download_url("http://evil.example/foo.exe").is_err());
        assert!(validate_github_download_url("https://evil.example/foo.exe").is_err());
    }

    #[test]
    fn parses_sha256sums_correctly() {
        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  GRD-WASM-Clean.exe\n";
        assert_eq!(
            parse_sha256sums(sums, Some("GRD-WASM-Clean.exe")),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string())
        );
        assert_eq!(parse_sha256sums(sums, Some("other.exe")), None);
    }
}
