mod cache;
mod updater;

use cache::{ClearReport, Snapshot};
use updater::UpdateInfo;

#[tauri::command]
async fn get_snapshot() -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(cache::build_snapshot)
        .await
        .map_err(|e| format!("Falha ao escanear diretórios: {e}"))
}

#[tauri::command]
async fn clear_cache(
    action_id: String,
    target_ids: Option<Vec<String>>,
) -> Result<ClearReport, String> {
    tauri::async_runtime::spawn_blocking(move || cache::clear_cache_action(&action_id, target_ids))
        .await
        .map_err(|e| format!("Falha ao executar limpeza: {e}"))?
}

#[tauri::command]
async fn check_update() -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(updater::check_for_update)
        .await
        .map_err(|e| format!("Falha ao verificar atualizações: {e}"))?
}

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    download_url: String,
    asset_name: Option<String>,
    checksum_url: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_install_update(
            &app,
            &download_url,
            asset_name.as_deref(),
            checksum_url.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Falha ao instalar atualização: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    updater::cleanup_old_binary_on_startup();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            clear_cache,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running GRD WASM Clean");
}
