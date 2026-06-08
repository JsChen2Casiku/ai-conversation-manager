use ai_conversation_core::{
    default_config, delete_sessions, detect_roots, get_session_detail, scan_sessions, DeleteTarget, Provider,
    ProviderRoots, ScanResponse, SessionDetail, SessionFilter,
};
use std::sync::Mutex;
use tauri::State;

struct AppState {
    roots: Mutex<ProviderRoots>,
}

#[tauri::command]
fn detect_provider_roots(state: State<'_, AppState>) -> Vec<ai_conversation_core::ProviderRootStatus> {
    detect_roots(&state.roots.lock().expect("roots mutex poisoned"))
}

#[tauri::command]
fn scan_provider_sessions(state: State<'_, AppState>, filter: SessionFilter) -> ScanResponse {
    scan_sessions(&state.roots.lock().expect("roots mutex poisoned"), &filter)
}

#[tauri::command]
fn get_provider_session_detail(
    state: State<'_, AppState>,
    provider: Provider,
    id: String,
) -> Result<SessionDetail, String> {
    get_session_detail(&state.roots.lock().expect("roots mutex poisoned"), provider, &id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn delete_provider_sessions(state: State<'_, AppState>, targets: Vec<DeleteTarget>) -> ai_conversation_core::DeleteResponse {
    delete_sessions(&state.roots.lock().expect("roots mutex poisoned"), &targets)
}

#[tauri::command]
fn set_provider_root(state: State<'_, AppState>, provider: Provider, path: String) {
    let mut roots = state.roots.lock().expect("roots mutex poisoned");
    match provider {
        Provider::Claude => roots.claude = Some(path.into()),
        Provider::OpenCode => roots.opencode = Some(path.into()),
        Provider::Codex => roots.codex = Some(path.into()),
    }
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            roots: Mutex::new(default_config()),
        })
        .invoke_handler(tauri::generate_handler![
            detect_provider_roots,
            scan_provider_sessions,
            get_provider_session_detail,
            delete_provider_sessions,
            set_provider_root
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

