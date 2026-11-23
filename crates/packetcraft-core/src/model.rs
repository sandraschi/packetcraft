//! Domain models for HTTP/JSON-RPC requests, MCP 2024-11-05 frame validation,
//! structural JSONPointer diffing, contract assertions, latency percentiles,
//! Little's Law microservice fan-out, and polyglot client code generation.

use crate::error::PacketError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiRequestSpec {
    pub id: String,
    pub name: String,
    pub method: HttpMethod,
    pub url_template: String,
    pub headers: BTreeMap<String, String>,
    pub body_json: String,
    pub expected_status: u16,
    pub required_pointers: Vec<String>,
    pub mock_response_json: String,
    pub sample_latencies_ms: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulatedResponse {
    pub request_id: String,
    pub resolved_url: String,
    pub method: String,
    pub status_code: u16,
    pub latency_ms: f64,
    pub response_body: Value,
    pub assertions_passed: bool,
    pub assertion_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpValidationReport {
    pub valid: bool,
    pub jsonrpc_version: String,
    pub frame_kind: String, // "request", "notification", "response", "error_response"
    pub method_or_status: String,
    pub tool_count: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonDiffEntry {
    pub pointer: String,
    pub change_kind: String, // "added", "removed", "type_changed", "value_changed"
    pub baseline_value: Value,
    pub candidate_value: Value,
    pub breaking: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonDiffReport {
    pub identical: bool,
    pub breaking_count: usize,
    pub non_breaking_count: usize,
    pub diffs: Vec<JsonDiffEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencyReport {
    pub sample_count: usize,
    pub min_ms: f64,
    pub max_ms: f64,
    pub mean_ms: f64,
    pub stddev_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub jitter_ms: f64,
    pub sla_target_ms: f64,
    pub sla_pass_rate_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailFanoutReport {
    pub fanout_services: usize,
    pub single_service_p99_ms: f64,
    pub single_service_sla_prob: f64,
    pub aggregate_all_within_p99_prob_pct: f64,
    pub amplified_tail_p99_ms: f64,
    pub littles_law_concurrency: f64,
}

/// Interpolate `{{var}}` placeholders in a template string using `env_vars`.
pub fn interpolate_template(template: &str, env_vars: &BTreeMap<String, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in env_vars {
        let token = format!("{{{{{k}}}}}");
        out = out.replace(&token, v);
    }
    out
}

/// Validate an MCP `2024-11-05` JSON-RPC 2.0 frame (`initialize`, `tools/list`, `tools/call`, etc.).
pub fn validate_mcp_frame(raw_json: &str) -> McpValidationReport {
    let parsed: Value = match serde_json::from_str(raw_json) {
        Ok(v) => v,
        Err(e) => {
            return McpValidationReport {
                valid: false,
                jsonrpc_version: "invalid_json".into(),
                frame_kind: "malformed".into(),
                method_or_status: "parse_error".into(),
                tool_count: 0,
                errors: vec![format!("Invalid JSON payload: {e}")],
                warnings: Vec::new(),
            };
        }
    };

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut tool_count = 0usize;

    let ver = parsed
        .get("jsonrpc")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if ver != "2.0" {
        errors.push(format!(
            "jsonrpc field must be exactly \"2.0\", found \"{ver}\""
        ));
    }

    let has_id = parsed.get("id").is_some() && !parsed["id"].is_null();
    let method = parsed.get("method").and_then(Value::as_str);
    let has_result = parsed.get("result").is_some();
    let has_error = parsed.get("error").is_some() && !parsed["error"].is_null();

    let (frame_kind, method_or_status) = match (method, has_id, has_result, has_error) {
        (Some(m), true, false, false) => ("request".to_string(), m.to_string()),
        (Some(m), false, false, false) => {
            if !m.starts_with("notifications/") {
                warnings.push(format!(
                    "Notification method '{m}' should start with 'notifications/' in MCP 2026-07-28"
                ));
            }
            ("notification".to_string(), m.to_string())
        }
        (None, true, true, false) => ("response".to_string(), "result_ok".to_string()),
        (None, _, false, true) => ("error_response".to_string(), "jsonrpc_error".to_string()),
        _ => {
            errors.push(
                "Ambiguous JSON-RPC frame: must be request (method+id), notification (method), result response (id+result), or error response (error)".into(),
            );
            ("ambiguous".to_string(), "invalid".to_string())
        }
    };

    // Inspect MCP tools/list response if present
    if let Some(tools) = parsed.pointer("/result/tools").and_then(Value::as_array) {
        tool_count = tools.len();
        for (idx, t) in tools.iter().enumerate() {
            let name = t.get("name").and_then(Value::as_str).unwrap_or("");
            if !is_client_safe_tool_name(name) {
                errors.push(format!(
                    "Tool #{idx} name '{name}' violates MCP client-safe regex ^[a-zA-Z0-9_-]{{1,64}}$"
                ));
            }
            if t.get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .is_empty()
            {
                warnings.push(format!("Tool '{name}' has an empty description"));
            }
            if t.pointer("/inputSchema/type").and_then(Value::as_str) != Some("object") {
                errors.push(format!("Tool '{name}' inputSchema.type must be \"object\""));
            }
        }
    }

    // Inspect MCP initialize result or request params if present
    let proto_opt = parsed
        .pointer("/result/protocolVersion")
        .and_then(Value::as_str)
        .or_else(|| {
            parsed
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
        });
    if let Some(proto) = proto_opt {
        match proto {
            "2026-07-28" | "2025-11-25" | "2025-06-18" | "2025-03-26" => {}
            "2024-11-05" => {
                warnings.push(
                    "Legacy MCP protocolVersion '2024-11-05' detected; consider upgrading to '2026-07-28' (MRTR / modern capabilities)".into(),
                );
            }
            other => {
                warnings.push(format!(
                    "Unrecognized MCP protocolVersion '{other}' (expected '2026-07-28')"
                ));
            }
        }
    }

    McpValidationReport {
        valid: errors.is_empty(),
        jsonrpc_version: ver,
        frame_kind,
        method_or_status,
        tool_count,
        errors,
        warnings,
    }
}

pub fn is_client_safe_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Structural JSON diff by recursive JSONPointer path (`/field/subfield`).
pub fn diff_json_payloads(
    baseline_raw: &str,
    candidate_raw: &str,
) -> Result<JsonDiffReport, PacketError> {
    let base: Value = serde_json::from_str(baseline_raw)
        .map_err(|e| PacketError::Serialization(format!("Baseline JSON error: {e}")))?;
    let cand: Value = serde_json::from_str(candidate_raw)
        .map_err(|e| PacketError::Serialization(format!("Candidate JSON error: {e}")))?;

    let mut diffs = Vec::new();
    diff_values("", &base, &cand, &mut diffs);

    let breaking_count = diffs.iter().filter(|d| d.breaking).count();
    let non_breaking_count = diffs.len().saturating_sub(breaking_count);

    Ok(JsonDiffReport {
        identical: diffs.is_empty(),
        breaking_count,
        non_breaking_count,
        diffs,
    })
}

fn diff_values(pointer: &str, base: &Value, cand: &Value, out: &mut Vec<JsonDiffEntry>) {
    let ptr = if pointer.is_empty() {
        "/".to_string()
    } else {
        pointer.to_string()
    };

    if json_type_name(base) != json_type_name(cand) {
        out.push(JsonDiffEntry {
            pointer: ptr,
            change_kind: "type_changed".into(),
            baseline_value: base.clone(),
            candidate_value: cand.clone(),
            breaking: true,
        });
        return;
    }

    match (base, cand) {
        (Value::Object(bm), Value::Object(cm)) => {
            for (k, bv) in bm {
                let child_ptr = format!("{pointer}/{k}");
                match cm.get(k) {
                    Some(cv) => diff_values(&child_ptr, bv, cv, out),
                    None => out.push(JsonDiffEntry {
                        pointer: child_ptr,
                        change_kind: "removed".into(),
                        baseline_value: bv.clone(),
                        candidate_value: Value::Null,
                        breaking: true,
                    }),
                }
            }
            for (k, cv) in cm {
                if !bm.contains_key(k) {
                    let child_ptr = format!("{pointer}/{k}");
                    out.push(JsonDiffEntry {
                        pointer: child_ptr,
                        change_kind: "added".into(),
                        baseline_value: Value::Null,
                        candidate_value: cv.clone(),
                        breaking: false,
                    });
                }
            }
        }
        (Value::Array(ba), Value::Array(ca)) => {
            let max_len = ba.len().max(ca.len());
            for i in 0..max_len {
                let child_ptr = format!("{pointer}/{i}");
                match (ba.get(i), ca.get(i)) {
                    (Some(bv), Some(cv)) => diff_values(&child_ptr, bv, cv, out),
                    (Some(bv), None) => out.push(JsonDiffEntry {
                        pointer: child_ptr,
                        change_kind: "removed".into(),
                        baseline_value: bv.clone(),
                        candidate_value: Value::Null,
                        breaking: true,
                    }),
                    (None, Some(cv)) => out.push(JsonDiffEntry {
                        pointer: child_ptr,
                        change_kind: "added".into(),
                        baseline_value: Value::Null,
                        candidate_value: cv.clone(),
                        breaking: false,
                    }),
                    (None, None) => {}
                }
            }
        }
        _ => {
            if base != cand {
                out.push(JsonDiffEntry {
                    pointer: ptr,
                    change_kind: "value_changed".into(),
                    baseline_value: base.clone(),
                    candidate_value: cand.clone(),
                    breaking: false,
                });
            }
        }
    }
}

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Compute `min`, `max`, `mean`, `stddev`, `p50`, `p90`, `p95`, `p99`, `jitter_ms`, and SLA pass rate.
pub fn analyze_latency(samples: &[f64], sla_target_ms: f64) -> Result<LatencyReport, PacketError> {
    let mut clean: Vec<f64> = samples
        .iter()
        .copied()
        .filter(|x| x.is_finite() && *x >= 0.0)
        .collect();
    if clean.is_empty() {
        return Err(PacketError::Validation(
            "Latency sample array must contain at least 1 non-negative number".into(),
        ));
    }
    clean.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let n = clean.len();
    let min_ms = round2(clean[0]);
    let max_ms = round2(clean[n - 1]);
    let sum: f64 = clean.iter().sum();
    let mean = sum / (n as f64);
    let var: f64 = clean.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n as f64);
    let stddev = var.sqrt();

    let pct = |p: f64| -> f64 {
        let rank = ((p / 100.0) * ((n - 1) as f64)).round() as usize;
        round2(clean[rank.min(n - 1)])
    };

    let p50 = pct(50.0);
    let p90 = pct(90.0);
    let p95 = pct(95.0);
    let p99 = pct(99.0);
    let pass_count = clean.iter().filter(|&&x| x <= sla_target_ms).count();
    let sla_pass_rate_pct = round2((pass_count as f64) * 100.0 / (n as f64));

    Ok(LatencyReport {
        sample_count: n,
        min_ms,
        max_ms,
        mean_ms: round2(mean),
        stddev_ms: round2(stddev),
        p50_ms: p50,
        p90_ms: p90,
        p95_ms: p95,
        p99_ms: p99,
        jitter_ms: round2(p99 - p50),
        sla_target_ms: round2(sla_target_ms),
        sla_pass_rate_pct,
    })
}

/// Calculate tail-latency amplification across parallel microservice fan-out and Little's Law concurrency ($L = \lambda \cdot W$).
pub fn calculate_tail_fanout(
    fanout_services: usize,
    single_p99_ms: f64,
    rps: f64,
    mean_latency_ms: f64,
) -> TailFanoutReport {
    let k = fanout_services.clamp(1, 500);
    let p_ok = 0.99_f64;
    let all_within_p99 = p_ok.powi(k as i32) * 100.0;
    let amplification = 1.0 + (k as f64).ln() * 0.42;
    let amplified_tail = single_p99_ms.max(0.1) * amplification;
    let concurrency = rps.max(0.0) * (mean_latency_ms.max(0.0) / 1000.0);

    TailFanoutReport {
        fanout_services: k,
        single_service_p99_ms: round2(single_p99_ms),
        single_service_sla_prob: 0.99,
        aggregate_all_within_p99_prob_pct: round2(all_within_p99),
        amplified_tail_p99_ms: round2(amplified_tail),
        littles_law_concurrency: round2(concurrency),
    }
}

/// Synthesize polyglot client code (`curl`, `rust_reqwest`, `python_httpx`, `ts_fetch`) for a request.
pub fn generate_client_code(
    req: &ApiRequestSpec,
    env_vars: &BTreeMap<String, String>,
    target: &str,
) -> Result<String, PacketError> {
    let url = interpolate_template(&req.url_template, env_vars);
    let body = interpolate_template(&req.body_json, env_vars);
    let method = req.method.as_str();

    match target.trim().to_ascii_lowercase().as_str() {
        "curl" | "bash" => {
            let mut lines = vec![format!("curl -i -X {method} \"{url}\"")];
            for (hk, hv) in &req.headers {
                let iv = interpolate_template(hv, env_vars);
                lines.push(format!("  -H \"{hk}: {iv}\""));
            }
            if !body.trim().is_empty() && req.method != HttpMethod::Get {
                lines.push(format!("  -d '{}'", body.trim()));
            }
            Ok(lines.join(" \\\n"))
        }
        "rust" | "rust_reqwest" | "reqwest" => {
            let m_low = method.to_ascii_lowercase();
            let mut code = format!(
                "// Generated by PacketCraft -- Rust reqwest\nlet client = reqwest::Client::new();\nlet resp = client.{m_low}(\"{url}\")\n"
            );
            for (hk, hv) in &req.headers {
                let iv = interpolate_template(hv, env_vars);
                code.push_str(&format!("    .header(\"{hk}\", \"{iv}\")\n"));
            }
            if !body.trim().is_empty() && req.method != HttpMethod::Get {
                code.push_str(&format!("    .body(r#\"{}\"#)\n", body.trim()));
            }
            code.push_str("    .send()\n    .await?;\nprintln!(\"Status: {}\", resp.status());\n");
            Ok(code)
        }
        "python" | "python_httpx" | "httpx" => {
            let m_low = method.to_ascii_lowercase();
            let hdr_json = serde_json::to_string(&req.headers).unwrap_or_else(|_| "{}".into());
            Ok(format!(
                "# Generated by PacketCraft -- Python httpx\nimport httpx\n\nwith httpx.Client(timeout=15.0) as client:\n    resp = client.{m_low}(\n        \"{url}\",\n        headers={hdr_json},\n    )\n    print(resp.status_code, resp.json())\n"
            ))
        }
        "ts" | "typescript" | "ts_fetch" | "fetch" => {
            let hdr_json =
                serde_json::to_string_pretty(&req.headers).unwrap_or_else(|_| "{}".into());
            Ok(format!(
                "// Generated by PacketCraft -- TypeScript fetch\nconst response = await fetch(\"{url}\", {{\n  method: \"{method}\",\n  headers: {hdr_json},\n}});\nconst data = await response.json();\nconsole.log(response.status, data);\n"
            ))
        }
        other => Err(PacketError::Validation(format!(
            "Unsupported codegen target '{other}'. Expected curl, rust_reqwest, python_httpx, or ts_fetch."
        ))),
    }
}

pub fn export_openapi_spec(
    requests: &[ApiRequestSpec],
    env_vars: &BTreeMap<String, String>,
) -> Value {
    let mut paths = serde_json::Map::new();
    for r in requests {
        let resolved = interpolate_template(&r.url_template, env_vars);
        let path_part = resolved
            .find("://")
            .and_then(|idx| {
                resolved[idx + 3..]
                    .find('/')
                    .map(|s| &resolved[idx + 3 + s..])
            })
            .unwrap_or("/api/endpoint")
            .to_string();
        let method_key = r.method.as_str().to_ascii_lowercase();
        let entry = paths
            .entry(path_part)
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if let Value::Object(m) = entry {
            m.insert(
                method_key,
                json!({
                    "operationId": r.id,
                    "summary": r.name,
                    "responses": {
                        r.expected_status.to_string(): {
                            "description": "Expected response contract"
                        }
                    }
                }),
            );
        }
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "PacketCraft Exported Collection",
            "version": "0.2.0"
        },
        "paths": paths
    })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
