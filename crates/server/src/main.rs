use ai_conversation_core::{
    delete_sessions, detect_roots, env_config, get_session_detail, scan_sessions, DeleteResponse, DeleteTarget,
    Provider, ProviderRoots, ScanResponse, SessionFilter,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    roots: ProviderRoots,
    password: Arc<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginRequest {
    password: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginResponse {
    token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteRequest {
    targets: Vec<DeleteTarget>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let roots = env_config();
    let password = std::env::var("APP_PASSWORD").unwrap_or_else(|_| "change-me".to_string());
    let bind = std::env::var("APP_BIND").unwrap_or_else(|_| "127.0.0.1:8787".to_string());
    let static_dir = std::env::var("APP_STATIC_DIR").unwrap_or_else(|_| "apps/frontend/dist".to_string());
    let state = AppState {
        roots,
        password: Arc::new(password),
    };

    let api = Router::new()
        .route("/health", get(health))
        .route("/auth/login", post(login))
        .route("/providers", get(providers))
        .route("/sessions", get(sessions))
        .route("/sessions/detail/:provider/:id", get(detail))
        .route("/sessions/delete", post(delete_items))
        .layer(middleware::from_fn_with_state(state.clone(), require_auth))
        .with_state(state.clone());

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(ServeDir::new(static_dir).append_index_html_on_directories(true))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let address: SocketAddr = bind.parse()?;
    tracing::info!("listening on http://{address}");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn require_auth(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if path.ends_with("/health") || path.ends_with("/auth/login") {
        return next.run(request).await;
    }

    let expected = token_for(&state.password);
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));

    if token == Some(expected.as_str()) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, "unauthorized").into_response()
    }
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

async fn login(State(state): State<AppState>, Json(body): Json<LoginRequest>) -> impl IntoResponse {
    if body.password == *state.password {
        Json(LoginResponse {
            token: token_for(&state.password),
        })
        .into_response()
    } else {
        (StatusCode::UNAUTHORIZED, "invalid password").into_response()
    }
}

async fn providers(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "items": detect_roots(&state.roots) }))
}

async fn sessions(
    State(state): State<AppState>,
    axum::extract::Query(filter): axum::extract::Query<SessionFilter>,
) -> Json<ScanResponse> {
    Json(scan_sessions(&state.roots, &filter))
}

async fn detail(
    State(state): State<AppState>,
    Path((provider, id)): Path<(String, String)>,
) -> impl IntoResponse {
    let provider = match parse_provider(&provider) {
        Some(value) => value,
        None => return (StatusCode::BAD_REQUEST, "invalid provider").into_response(),
    };

    match get_session_detail(&state.roots, provider, &id) {
        Ok(value) => Json(value).into_response(),
        Err(error) => (StatusCode::NOT_FOUND, error.to_string()).into_response(),
    }
}

async fn delete_items(State(state): State<AppState>, Json(body): Json<DeleteRequest>) -> Json<DeleteResponse> {
    Json(delete_sessions(&state.roots, &body.targets))
}

fn parse_provider(value: &str) -> Option<Provider> {
    match value.to_ascii_lowercase().as_str() {
        "claude" => Some(Provider::Claude),
        "opencode" | "open-code" => Some(Provider::OpenCode),
        "codex" => Some(Provider::Codex),
        _ => None,
    }
}

fn token_for(password: &str) -> String {
    let namespace = Uuid::new_v5(&Uuid::NAMESPACE_OID, b"ai-conversation-manager");
    Uuid::new_v5(&namespace, password.as_bytes()).to_string()
}
