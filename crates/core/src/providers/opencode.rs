use super::{clean_line, content_to_text, jsonl_files, read_jsonl_messages, summarize_file, truncate};
use crate::{display_path, MessageItem, Provider, SessionDetail, SessionSummary};
use anyhow::{anyhow, Context, Result};
use rusqlite::{params, Connection};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub fn scan(root: &Path) -> Result<Vec<SessionSummary>> {
    let dbs = sqlite_files(root);
    if !dbs.is_empty() {
        let mut items = Vec::new();
        for db in dbs {
            if let Ok(mut found) = scan_sqlite(root, &db) {
                items.append(&mut found);
            }
        }
        if !items.is_empty() {
            return Ok(items);
        }
    }

    Ok(jsonl_files(root)
        .into_iter()
        .filter_map(|path| summarize_file(Provider::OpenCode, root, &path).ok())
        .collect())
}

pub fn detail(root: &Path, id: &str) -> Result<SessionDetail> {
    for db in sqlite_files(root) {
        if let Ok(detail) = detail_sqlite(root, &db, id) {
            return Ok(detail);
        }
    }

    let path = find_jsonl_file(root, id)?;
    let summary = summarize_file(Provider::OpenCode, root, &path)?;
    let messages = read_jsonl_messages(&path)?;
    Ok(SessionDetail {
        summary,
        messages,
        raw_path: display_path(&path),
    })
}

pub fn delete(root: Option<&Path>, id: &str) -> Result<()> {
    let root = root.ok_or_else(|| anyhow!("OpenCode root is not configured"))?;

    for db in sqlite_files(root) {
        if delete_sqlite(&db, id).is_ok() {
            return Ok(());
        }
    }

    let path = find_jsonl_file(root, id)?;
    fs::remove_file(path)?;
    Ok(())
}

fn scan_sqlite(root: &Path, db: &Path) -> Result<Vec<SessionSummary>> {
    let connection = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = connection.prepare(
        "SELECT id, title, message_count, prompt_tokens, completion_tokens, cost, created_at, updated_at FROM sessions",
    )?;
    let rows = statement.query_map([], |row| {
        let id: String = row.get(0)?;
        let title: String = row.get(1)?;
        let message_count: i64 = row.get(2)?;
        let created_at: i64 = row.get(6)?;
        let updated_at: i64 = row.get(7)?;
        Ok((id, title, message_count, created_at, updated_at))
    })?;

    let mut items = Vec::new();
    let size = fs::metadata(db).map(|m| m.len()).unwrap_or_default();
    for row in rows.flatten() {
        let (id, title, message_count, created_at, updated_at) = row;
        let summary = first_message_text(&connection, &id).unwrap_or_else(|| title.clone());
        items.push(SessionSummary {
            provider: Provider::OpenCode,
            id: id.clone(),
            title: if title.trim().is_empty() { id.clone() } else { title },
            project_name: db
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                .map(str::to_owned),
            project_path: db.strip_prefix(root).ok().and_then(|path| path.parent()).map(display_path),
            created_at: Some(normalize_epoch(created_at)),
            updated_at: Some(normalize_epoch(updated_at)),
            message_count: message_count.max(0) as usize,
            size_bytes: size,
            summary: truncate(clean_line(&summary), 160),
            source_path: format!("{}::{id}", display_path(db)),
            deletable: true,
            stale: false,
        });
    }
    Ok(items)
}

fn detail_sqlite(root: &Path, db: &Path, id: &str) -> Result<SessionDetail> {
    let connection = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = connection.prepare(
        "SELECT id, title, message_count, created_at, updated_at FROM sessions WHERE id = ?1",
    )?;
    let mut rows = statement.query(params![id])?;
    let row = rows.next()?.ok_or_else(|| anyhow!("OpenCode session not found in sqlite"))?;
    let session_id: String = row.get(0)?;
    let title: String = row.get(1)?;
    let message_count: i64 = row.get(2)?;
    let created_at: i64 = row.get(3)?;
    let updated_at: i64 = row.get(4)?;
    let messages = sqlite_messages(&connection, &session_id)?;
    let summary_text = messages
        .iter()
        .find(|message| message.role == "user")
        .map(|message| message.content.clone())
        .unwrap_or_else(|| title.clone());
    let summary = SessionSummary {
        provider: Provider::OpenCode,
        id: session_id.clone(),
        title: if title.trim().is_empty() { session_id.clone() } else { title },
        project_name: db
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            .map(str::to_owned),
        project_path: db.strip_prefix(root).ok().and_then(|path| path.parent()).map(display_path),
        created_at: Some(normalize_epoch(created_at)),
        updated_at: Some(normalize_epoch(updated_at)),
        message_count: message_count.max(0) as usize,
        size_bytes: fs::metadata(db).map(|m| m.len()).unwrap_or_default(),
        summary: truncate(clean_line(&summary_text), 160),
        source_path: format!("{}::{session_id}", display_path(db)),
        deletable: true,
        stale: false,
    };
    Ok(SessionDetail {
        summary,
        messages,
        raw_path: display_path(db),
    })
}

fn sqlite_messages(connection: &Connection, session_id: &str) -> Result<Vec<MessageItem>> {
    let mut statement = connection.prepare(
        "SELECT role, parts, model, created_at, updated_at FROM messages WHERE session_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = statement.query_map(params![session_id], |row| {
        let role: String = row.get(0)?;
        let parts: String = row.get(1)?;
        let model: Option<String> = row.get(2)?;
        let created_at: i64 = row.get(3)?;
        let content = opencode_parts_to_text(&parts);
        Ok(MessageItem {
            role,
            content,
            timestamp: Some(normalize_epoch(created_at)),
            model,
            tool_name: None,
            metadata: serde_json::from_str::<Value>(&parts).ok(),
        })
    })?;
    Ok(rows.flatten().collect())
}

fn first_message_text(connection: &Connection, session_id: &str) -> Option<String> {
    let mut statement = connection
        .prepare("SELECT parts FROM messages WHERE session_id = ?1 ORDER BY created_at ASC LIMIT 1")
        .ok()?;
    let parts: String = statement.query_row(params![session_id], |row| row.get(0)).ok()?;
    Some(opencode_parts_to_text(&parts))
}

fn opencode_parts_to_text(parts: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(parts) else {
        return parts.to_string();
    };
    match value {
        Value::Array(items) => items
            .iter()
            .map(|item| item.get("data").map(content_to_text).unwrap_or_else(|| content_to_text(item)))
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        other => content_to_text(&other),
    }
}

fn delete_sqlite(db: &Path, id: &str) -> Result<()> {
    backup_sqlite(db)?;
    let mut connection = Connection::open(db)?;
    let transaction = connection.transaction()?;
    let affected = transaction.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
    if affected == 0 {
        transaction.rollback()?;
        return Err(anyhow!("OpenCode session not found in sqlite"));
    }
    transaction.commit()?;
    Ok(())
}

fn backup_sqlite(db: &Path) -> Result<()> {
    let timestamp = chrono::Utc::now().format("%Y%m%d%H%M%S");
    let backup = db.with_extension(format!("backup-{timestamp}.sqlite"));
    fs::copy(db, backup).with_context(|| format!("backup {}", display_path(db)))?;
    Ok(())
}

fn find_jsonl_file(root: &Path, id: &str) -> Result<PathBuf> {
    jsonl_files(root)
        .into_iter()
        .find(|path| path.file_stem().and_then(|name| name.to_str()) == Some(id))
        .ok_or_else(|| anyhow!("OpenCode session not found: {id}"))
}

fn sqlite_files(root: &Path) -> Vec<PathBuf> {
    if !root.exists() {
        return Vec::new();
    }
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "db" | "sqlite" | "sqlite3"))
                .unwrap_or(false)
        })
        .collect()
}

fn normalize_epoch(value: i64) -> i64 {
    if value < 10_000_000_000 {
        value * 1000
    } else {
        value
    }
}
