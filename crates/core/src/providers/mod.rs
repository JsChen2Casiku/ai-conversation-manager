pub mod claude;
pub mod codex;
pub mod opencode;

use crate::{display_path, MessageItem, Provider, SessionSummary};
use anyhow::{Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn jsonl_files(root: &Path) -> Vec<PathBuf> {
    if !root.exists() {
        return Vec::new();
    }

    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl")))
        .collect()
}

pub fn read_jsonl_messages(path: &Path) -> Result<Vec<MessageItem>> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", display_path(path)))?;
    let mut messages = Vec::new();

    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(message) = normalize_json_message(&value) {
            messages.push(message);
        }
    }

    Ok(messages)
}

pub fn summarize_file(provider: Provider, root: &Path, path: &Path) -> Result<SessionSummary> {
    let messages = read_jsonl_messages(path)?;
    let metadata = fs::metadata(path)?;
    let id = path
        .file_stem()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| stable_id(path));
    let project_name = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    let first_user = messages
        .iter()
        .find(|message| message.role.eq_ignore_ascii_case("user"))
        .or_else(|| messages.first());
    let title = first_user
        .map(|message| truncate(clean_line(&message.content), 80))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| id.clone());
    let summary = first_user
        .map(|message| truncate(clean_line(&message.content), 160))
        .unwrap_or_else(|| "No readable messages found".to_string());
    let updated_at = messages
        .iter()
        .filter_map(|message| message.timestamp)
        .max()
        .or_else(|| metadata.modified().ok().and_then(system_time_ms));
    let created_at = messages
        .iter()
        .filter_map(|message| message.timestamp)
        .min()
        .or_else(|| metadata.created().ok().and_then(system_time_ms));

    Ok(SessionSummary {
        provider,
        id,
        title,
        project_name,
        project_path: path
            .strip_prefix(root)
            .ok()
            .and_then(|relative| relative.parent())
            .map(display_path),
        created_at,
        updated_at,
        message_count: messages.len(),
        size_bytes: metadata.len(),
        summary,
        source_path: display_path(path),
        deletable: true,
        stale: false,
    })
}

pub fn normalize_json_message(value: &Value) -> Option<MessageItem> {
    let role = get_string(value, &["message.role", "role", "type", "author.role"])
        .unwrap_or_else(|| "event".to_string());
    let content = extract_content(value)?;
    let timestamp = get_timestamp(value, &["timestamp", "created_at", "createdAt", "message.created_at"]);
    let model = get_string(value, &["message.model", "model"]);
    let tool_name = get_string(value, &["tool_name", "toolName", "name", "message.tool_name"]);

    Some(MessageItem {
        role,
        content,
        timestamp,
        model,
        tool_name,
        metadata: Some(value.clone()),
    })
}

pub fn extract_content(value: &Value) -> Option<String> {
    for path in ["message.content", "content", "text", "message.text", "summary"] {
        if let Some(found) = value_at(value, path) {
            let content = content_to_text(found);
            if !content.trim().is_empty() {
                return Some(content);
            }
        }
    }
    None
}

pub fn content_to_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    return Some(text.to_string());
                }
                if let Some(data) = item.get("data") {
                    return Some(content_to_text(data));
                }
                if let Some(content) = item.get("content") {
                    return Some(content_to_text(content));
                }
                None
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(_) => value
            .get("text")
            .or_else(|| value.get("content"))
            .or_else(|| value.get("data"))
            .map(content_to_text)
            .unwrap_or_default(),
        other => other.to_string(),
    }
}

pub fn get_string(value: &Value, paths: &[&str]) -> Option<String> {
    paths
        .iter()
        .filter_map(|path| value_at(value, path))
        .find_map(|value| value.as_str().map(str::to_owned))
}

pub fn get_timestamp(value: &Value, paths: &[&str]) -> Option<i64> {
    paths.iter().filter_map(|path| value_at(value, path)).find_map(|value| {
        if let Some(number) = value.as_i64() {
            return Some(if number < 10_000_000_000 { number * 1000 } else { number });
        }
        let text = value.as_str()?;
        chrono::DateTime::parse_from_rfc3339(text)
            .ok()
            .map(|date| date.timestamp_millis())
    })
}

pub fn value_at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(value, |current, segment| current.get(segment))
}

pub fn stable_id(path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(display_path(path));
    format!("{:x}", hasher.finalize())[..16].to_string()
}

pub fn truncate(value: String, limit: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_string();
    }
    format!("{}...", trimmed.chars().take(limit).collect::<String>())
}

pub fn clean_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn system_time_ms(value: std::time::SystemTime) -> Option<i64> {
    value
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
}
