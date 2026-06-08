mod models;
mod providers;

pub use models::*;

use anyhow::{anyhow, Result};
use providers::{claude, codex, opencode};
use std::path::PathBuf;

pub fn default_config() -> ProviderRoots {
    ProviderRoots {
        claude: dirs::home_dir().map(|home| home.join(".claude")),
        opencode: dirs::data_local_dir()
            .map(|dir| dir.join("opencode"))
            .or_else(|| dirs::home_dir().map(|home| home.join(".local").join("share").join("opencode"))),
        codex: dirs::home_dir().map(|home| home.join(".codex")),
    }
}

pub fn env_config() -> ProviderRoots {
    let mut roots = default_config();
    if let Ok(value) = std::env::var("CLAUDE_ROOT") {
        roots.claude = Some(PathBuf::from(value));
    }
    if let Ok(value) = std::env::var("OPENCODE_ROOT") {
        roots.opencode = Some(PathBuf::from(value));
    }
    if let Ok(value) = std::env::var("CODEX_ROOT") {
        roots.codex = Some(PathBuf::from(value));
    }
    roots
}

pub fn detect_roots(config: &ProviderRoots) -> Vec<ProviderRootStatus> {
    [
        (Provider::Claude, config.claude.as_ref()),
        (Provider::OpenCode, config.opencode.as_ref()),
        (Provider::Codex, config.codex.as_ref()),
    ]
    .into_iter()
    .map(|(provider, path)| ProviderRootStatus {
        provider,
        path: path.map(display_path),
        exists: path.map(|p| p.exists()).unwrap_or(false),
    })
    .collect()
}

pub fn scan_sessions(config: &ProviderRoots, filter: &SessionFilter) -> ScanResponse {
    let mut errors = Vec::new();
    let mut sessions = Vec::new();

    scan_provider(Provider::Claude, filter, &mut sessions, &mut errors, || {
        config
            .claude
            .as_deref()
            .map(claude::scan)
            .transpose()
            .map(|items| items.unwrap_or_default())
    });
    scan_provider(Provider::OpenCode, filter, &mut sessions, &mut errors, || {
        config
            .opencode
            .as_deref()
            .map(opencode::scan)
            .transpose()
            .map(|items| items.unwrap_or_default())
    });
    scan_provider(Provider::Codex, filter, &mut sessions, &mut errors, || {
        config
            .codex
            .as_deref()
            .map(codex::scan)
            .transpose()
            .map(|items| items.unwrap_or_default())
    });

    sessions = apply_filter(sessions, filter);
    sort_sessions(&mut sessions, filter.sort.as_deref());

    let total = sessions.len();
    let page_size = filter.page_size.unwrap_or(30).clamp(1, 200);
    let page = filter.page.unwrap_or(1).max(1);
    let start = (page - 1).saturating_mul(page_size);
    let items = sessions.into_iter().skip(start).take(page_size).collect();

    ScanResponse {
        items,
        total,
        page,
        page_size,
        errors,
    }
}

pub fn get_session_detail(config: &ProviderRoots, provider: Provider, id: &str) -> Result<SessionDetail> {
    match provider {
        Provider::Claude => claude::detail(required_root(config.claude.as_ref(), "Claude")?, id),
        Provider::OpenCode => opencode::detail(required_root(config.opencode.as_ref(), "OpenCode")?, id),
        Provider::Codex => codex::detail(required_root(config.codex.as_ref(), "Codex")?, id),
    }
}

pub fn delete_sessions(config: &ProviderRoots, targets: &[DeleteTarget]) -> DeleteResponse {
    let mut results = Vec::with_capacity(targets.len());

    for target in targets {
        let result = match target.provider {
            Provider::Claude => claude::delete(required_root(config.claude.as_ref(), "Claude").ok(), &target.id),
            Provider::OpenCode => opencode::delete(required_root(config.opencode.as_ref(), "OpenCode").ok(), &target.id),
            Provider::Codex => codex::delete(required_root(config.codex.as_ref(), "Codex").ok(), &target.id),
        };

        results.push(DeleteItemResult {
            provider: target.provider.clone(),
            id: target.id.clone(),
            ok: result.is_ok(),
            message: result.err().map(|err| err.to_string()),
        });
    }

    DeleteResponse { results }
}

fn scan_provider<F>(
    provider: Provider,
    filter: &SessionFilter,
    sessions: &mut Vec<SessionSummary>,
    errors: &mut Vec<String>,
    scan: F,
) where
    F: FnOnce() -> Result<Vec<SessionSummary>>,
{
    if filter.provider.as_ref().is_some_and(|value| value != &provider) {
        return;
    }

    match scan() {
        Ok(items) => sessions.extend(items),
        Err(error) => errors.push(format!("{provider}: {error}")),
    }
}

fn apply_filter(items: Vec<SessionSummary>, filter: &SessionFilter) -> Vec<SessionSummary> {
    let query = filter.query.as_deref().map(str::trim).filter(|q| !q.is_empty());
    items
        .into_iter()
        .filter(|item| !filter.stale_only.unwrap_or(false) || item.stale)
        .filter(|item| {
            let Some(query) = query else {
                return true;
            };
            let haystack = format!(
                "{} {} {} {} {}",
                item.id,
                item.title,
                item.project_name.clone().unwrap_or_default(),
                item.project_path.clone().unwrap_or_default(),
                item.summary
            )
            .to_lowercase();
            haystack.contains(&query.to_lowercase())
        })
        .collect()
}

fn sort_sessions(items: &mut [SessionSummary], sort: Option<&str>) {
    match sort.unwrap_or("updatedDesc") {
        "titleAsc" => items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        "sizeDesc" => items.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes)),
        "providerAsc" => items.sort_by(|a, b| a.provider.cmp(&b.provider).then_with(|| b.updated_at.cmp(&a.updated_at))),
        _ => items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at)),
    }
}

fn required_root<'a>(root: Option<&'a PathBuf>, label: &str) -> Result<&'a std::path::Path> {
    root.map(PathBuf::as_path)
        .ok_or_else(|| anyhow!("{label} root is not configured"))
}

pub(crate) fn display_path(path: &std::path::Path) -> String {
    path.to_string_lossy().to_string()
}

