use super::{jsonl_files, read_jsonl_messages, summarize_file};
use crate::{display_path, Provider, SessionDetail, SessionSummary};
use anyhow::{anyhow, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub fn scan(root: &Path) -> Result<Vec<SessionSummary>> {
    let projects = root.join("projects");
    let scan_root = if projects.exists() { projects } else { root.to_path_buf() };
    Ok(jsonl_files(&scan_root)
        .into_iter()
        .filter_map(|path| summarize_file(Provider::Claude, &scan_root, &path).ok())
        .collect())
}

pub fn detail(root: &Path, id: &str) -> Result<SessionDetail> {
    let path = find_file(root, id)?;
    let scan_root = root.join("projects");
    let scan_root = if scan_root.exists() { scan_root } else { root.to_path_buf() };
    let summary = summarize_file(Provider::Claude, &scan_root, &path)?;
    let messages = read_jsonl_messages(&path)?;
    Ok(SessionDetail {
        summary,
        messages,
        raw_path: display_path(&path),
    })
}

pub fn delete(root: Option<&Path>, id: &str) -> Result<()> {
    let root = root.ok_or_else(|| anyhow!("Claude root is not configured"))?;
    let path = find_file(root, id)?;
    fs::remove_file(path)?;
    Ok(())
}

fn find_file(root: &Path, id: &str) -> Result<PathBuf> {
    let projects = root.join("projects");
    let scan_root = if projects.exists() { projects } else { root.to_path_buf() };
    jsonl_files(&scan_root)
        .into_iter()
        .find(|path| path.file_stem().and_then(|name| name.to_str()) == Some(id))
        .ok_or_else(|| anyhow!("Claude session not found: {id}"))
}

