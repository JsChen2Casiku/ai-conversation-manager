use super::{jsonl_files, read_jsonl_messages, summarize_file};
use crate::{display_path, Provider, SessionDetail, SessionSummary};
use anyhow::{anyhow, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub fn scan(root: &Path) -> Result<Vec<SessionSummary>> {
    let sessions = root.join("sessions");
    let scan_root = if sessions.exists() { sessions } else { root.to_path_buf() };
    Ok(jsonl_files(&scan_root)
        .into_iter()
        .filter_map(|path| summarize_file(Provider::Codex, &scan_root, &path).ok())
        .collect())
}

pub fn detail(root: &Path, id: &str) -> Result<SessionDetail> {
    let path = find_file(root, id)?;
    let sessions = root.join("sessions");
    let scan_root = if sessions.exists() { sessions } else { root.to_path_buf() };
    let summary = summarize_file(Provider::Codex, &scan_root, &path)?;
    let messages = read_jsonl_messages(&path)?;
    Ok(SessionDetail {
        summary,
        messages,
        raw_path: display_path(&path),
    })
}

pub fn delete(root: Option<&Path>, id: &str) -> Result<()> {
    let root = root.ok_or_else(|| anyhow!("Codex root is not configured"))?;
    let path = find_file(root, id)?;
    fs::remove_file(path)?;
    cleanup_index(root, id);
    Ok(())
}

fn find_file(root: &Path, id: &str) -> Result<PathBuf> {
    let sessions = root.join("sessions");
    let scan_root = if sessions.exists() { sessions } else { root.to_path_buf() };
    jsonl_files(&scan_root)
        .into_iter()
        .find(|path| path.file_stem().and_then(|name| name.to_str()).is_some_and(|stem| stem.contains(id)))
        .ok_or_else(|| anyhow!("Codex session not found: {id}"))
}

fn cleanup_index(root: &Path, id: &str) {
    for file_name in ["session_index.jsonl", "history.jsonl"] {
        let path = root.join(file_name);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let kept = text
            .lines()
            .filter(|line| !line.contains(id))
            .collect::<Vec<_>>()
            .join("\n");
        let _ = fs::write(path, if kept.is_empty() { kept } else { format!("{kept}\n") });
    }
}

