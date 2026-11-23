//! Bundled SQLite persistence for PacketCraft (`rusqlite` 0.40).

use crate::error::PacketError;
use crate::model::{ApiRequestSpec, HttpMethod};
use crate::PacketEngine;
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn default_db_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("packetcraft").join("packetcraft.db")
}

pub fn save_to_db(engine: &PacketEngine, path: &Path) -> Result<(), PacketError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| PacketError::Storage(format!("create_dir_all failed: {e}")))?;
        }
    }
    let mut conn =
        Connection::open(path).map_err(|e| PacketError::Storage(format!("open db failed: {e}")))?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS api_requests (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            method TEXT NOT NULL,
            url_template TEXT NOT NULL,
            headers_json TEXT NOT NULL,
            body_json TEXT NOT NULL,
            expected_status INTEGER NOT NULL,
            required_pointers_json TEXT NOT NULL,
            mock_response_json TEXT NOT NULL,
            sample_latencies_json TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS env_vars (
            key TEXT PRIMARY KEY,
            val TEXT NOT NULL
        );",
    )
    .map_err(|e| PacketError::Storage(format!("schema init failed: {e}")))?;

    let tx = conn
        .transaction()
        .map_err(|e| PacketError::Storage(format!("tx start failed: {e}")))?;

    tx.execute("DELETE FROM api_requests", [])
        .map_err(|e| PacketError::Storage(format!("clear api_requests: {e}")))?;
    tx.execute("DELETE FROM env_vars", [])
        .map_err(|e| PacketError::Storage(format!("clear env_vars: {e}")))?;

    for r in &engine.requests {
        let hdr = serde_json::to_string(&r.headers)
            .map_err(|e| PacketError::Serialization(e.to_string()))?;
        let ptrs = serde_json::to_string(&r.required_pointers)
            .map_err(|e| PacketError::Serialization(e.to_string()))?;
        let lats = serde_json::to_string(&r.sample_latencies_ms)
            .map_err(|e| PacketError::Serialization(e.to_string()))?;
        tx.execute(
            "INSERT INTO api_requests (id, name, method, url_template, headers_json, body_json, expected_status, required_pointers_json, mock_response_json, sample_latencies_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                r.id,
                r.name,
                r.method.as_str(),
                r.url_template,
                hdr,
                r.body_json,
                i32::from(r.expected_status),
                ptrs,
                r.mock_response_json,
                lats
            ],
        )
        .map_err(|e| PacketError::Storage(format!("insert request {}: {e}", r.id)))?;
    }

    for (k, v) in &engine.env_vars {
        tx.execute(
            "INSERT INTO env_vars (key, val) VALUES (?1, ?2)",
            params![k, v],
        )
        .map_err(|e| PacketError::Storage(format!("insert env_var {k}: {e}")))?;
    }

    tx.commit()
        .map_err(|e| PacketError::Storage(format!("tx commit: {e}")))?;
    Ok(())
}

pub fn load_from_db(path: &Path) -> Result<Option<PacketEngine>, PacketError> {
    if !path.exists() {
        return Ok(None);
    }
    let conn =
        Connection::open(path).map_err(|e| PacketError::Storage(format!("open db failed: {e}")))?;

    let has_table: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='api_requests')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| PacketError::Storage(format!("table check failed: {e}")))?;
    if !has_table {
        return Ok(None);
    }

    let mut stmt = conn
        .prepare("SELECT id, name, method, url_template, headers_json, body_json, expected_status, required_pointers_json, mock_response_json, sample_latencies_json FROM api_requests ORDER BY rowid ASC")
        .map_err(|e| PacketError::Storage(format!("prepare requests: {e}")))?;
    let rows = stmt
        .query_map([], |row| {
            let m_str: String = row.get(2)?;
            let hdr_str: String = row.get(4)?;
            let status_i: i32 = row.get(6)?;
            let ptrs_str: String = row.get(7)?;
            let lats_str: String = row.get(9)?;
            Ok(ApiRequestSpec {
                id: row.get(0)?,
                name: row.get(1)?,
                method: HttpMethod::parse(&m_str).unwrap_or(HttpMethod::Get),
                url_template: row.get(3)?,
                headers: serde_json::from_str(&hdr_str).unwrap_or_default(),
                body_json: row.get(5)?,
                expected_status: status_i.clamp(100, 599) as u16,
                required_pointers: serde_json::from_str(&ptrs_str).unwrap_or_default(),
                mock_response_json: row.get(8)?,
                sample_latencies_ms: serde_json::from_str(&lats_str).unwrap_or_default(),
            })
        })
        .map_err(|e| PacketError::Storage(format!("query requests: {e}")))?;

    let mut requests = Vec::new();
    for r in rows {
        requests.push(r.map_err(|e| PacketError::Storage(format!("request row: {e}")))?);
    }
    if requests.is_empty() {
        return Ok(None);
    }

    let mut env_stmt = conn
        .prepare("SELECT key, val FROM env_vars ORDER BY key ASC")
        .map_err(|e| PacketError::Storage(format!("prepare env_vars: {e}")))?;
    let env_rows = env_stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| PacketError::Storage(format!("query env_vars: {e}")))?;

    let mut env_vars = BTreeMap::new();
    for er in env_rows {
        let (k, v) = er.map_err(|e| PacketError::Storage(format!("env row: {e}")))?;
        env_vars.insert(k, v);
    }

    Ok(Some(PacketEngine { requests, env_vars }))
}
