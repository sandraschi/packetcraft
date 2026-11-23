//! PacketCraft L1 Core Engine & Universal Command Bus.
//!
//! Pure-Rust local API & MCP Protocol Workbench: HTTP/JSON-RPC request composer,
//! `{{env_var}}` template interpolation, MCP 2026-07-28 frame validator,
//! structural JSONPointer diff engine, p50/p95/p99 latency percentile analyzer,
//! and polyglot client code & OpenAPI 3.1 synthesizer.
#![forbid(unsafe_code)]

pub mod db;
pub mod error;
pub mod model;
pub mod send;

pub use db::{default_db_path, load_from_db, save_to_db};
pub use error::PacketError;
pub use model::{
    analyze_latency, calculate_tail_fanout, diff_json_payloads, export_openapi_spec,
    generate_client_code, interpolate_template, is_client_safe_tool_name, validate_mcp_frame,
    ApiRequestSpec, HttpMethod, JsonDiffEntry, JsonDiffReport, LatencyReport, McpValidationReport,
    SimulatedResponse, TailFanoutReport,
};
pub use send::{send_jsonrpc, JsonRpcOutcome, LiveResponse, SendPolicy};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn one() -> usize {
    1
}

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PacketEngine {
    pub requests: Vec<ApiRequestSpec>,
    pub env_vars: BTreeMap<String, String>,
}

impl Default for PacketEngine {
    fn default() -> Self {
        Self::vienna_fleet_seed()
    }
}

impl PacketEngine {
    pub fn open_or_seed(path: &Path) -> Result<Self, PacketError> {
        if let Some(loaded) = load_from_db(path)? {
            return Ok(loaded);
        }
        let seeded = Self::vienna_fleet_seed();
        save_to_db(&seeded, path)?;
        Ok(seeded)
    }

    pub fn save_db(&self, path: &Path) -> Result<(), PacketError> {
        save_to_db(self, path)
    }

    pub fn vienna_fleet_seed() -> Self {
        let mut env_vars = BTreeMap::new();
        env_vars.insert("base_url".into(), "http://127.0.0.1:10705".into());
        env_vars.insert("ollama_url".into(), "http://127.0.0.1:11434".into());
        env_vars.insert("api_token".into(), "goliath-local-dev-token".into());
        env_vars.insert("mcp_version".into(), "2026-07-28".into());

        let mut json_headers = BTreeMap::new();
        json_headers.insert("Content-Type".into(), "application/json".into());
        json_headers.insert("Authorization".into(), "Bearer {{api_token}}".into());

        let requests = vec![
            ApiRequestSpec {
                id: "req_health".into(),
                name: "Fleet Memory Daemon Health".into(),
                method: HttpMethod::Get,
                url_template: "{{base_url}}/api/v1/health".into(),
                headers: json_headers.clone(),
                body_json: String::new(),
                expected_status: 200,
                required_pointers: vec!["/status".into(), "/service".into()],
                mock_response_json: r#"{"status":"ok","service":"advanced-memory-mcp","uptime_s":18420}"#.into(),
                sample_latencies_ms: vec![4.2, 4.8, 5.1, 4.5, 5.4, 6.2, 11.8, 4.9, 5.0, 5.3],
            },
            ApiRequestSpec {
                id: "req_ollama_tags".into(),
                name: "Goliath Ollama Local Models".into(),
                method: HttpMethod::Get,
                url_template: "{{ollama_url}}/api/tags".into(),
                headers: BTreeMap::new(),
                body_json: String::new(),
                expected_status: 200,
                required_pointers: vec!["/models/0/name".into()],
                mock_response_json: r#"{"models":[{"name":"gemma4:12b","size_gb":8.2},{"name":"qwen3.8:27b","size_gb":16.4}]}"#.into(),
                sample_latencies_ms: vec![8.1, 9.4, 8.7, 10.2, 9.0, 14.5, 8.8, 9.1],
            },
            ApiRequestSpec {
                id: "req_mcp_init".into(),
                name: "MCP 2026-07-28 Initialize Handshake".into(),
                method: HttpMethod::Post,
                url_template: "{{base_url}}/mcp".into(),
                headers: json_headers.clone(),
                body_json: r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"{{mcp_version}}"}}"#.into(),
                expected_status: 200,
                required_pointers: vec!["/jsonrpc".into(), "/result/protocolVersion".into()],
                mock_response_json: r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2026-07-28","capabilities":{"tools":{"listChanged":true},"resources":{"subscribe":true}},"serverInfo":{"name":"packetcraft-mcp","version":"0.2.0"}}}"#.into(),
                sample_latencies_ms: vec![1.8, 2.1, 1.9, 2.3, 2.0, 3.4, 1.9, 2.2],
            },
            ApiRequestSpec {
                id: "req_yahboom_telemetry".into(),
                name: "Yahboom Rover Telemetry Snapshot".into(),
                method: HttpMethod::Get,
                url_template: "http://127.0.0.1:10892/api/v1/telemetry".into(),
                headers: json_headers,
                body_json: String::new(),
                expected_status: 200,
                required_pointers: vec!["/battery_v".into(), "/lidar_ready".into()],
                mock_response_json: r#"{"battery_v":12.1,"lidar_ready":true,"pose":{"x":1.5,"y":3.7,"yaw_deg":0.0}}"#.into(),
                sample_latencies_ms: vec![12.4, 14.1, 15.8, 13.5, 19.2, 24.6, 13.9, 14.4],
            },
        ];

        Self { requests, env_vars }
    }

    pub fn simulate_request(&self, request_id: &str) -> Result<SimulatedResponse, PacketError> {
        let req = self
            .requests
            .iter()
            .find(|r| r.id == request_id)
            .ok_or_else(|| PacketError::NotFound(request_id.to_string()))?;

        let resolved_url = interpolate_template(&req.url_template, &self.env_vars);
        let body_val: Value = serde_json::from_str(&req.mock_response_json).unwrap_or_else(|_| {
            json!({
                "raw": req.mock_response_json
            })
        });

        let mut notes = Vec::new();
        let mut passed = true;

        for ptr in &req.required_pointers {
            if body_val.pointer(ptr).is_some() {
                notes.push(format!("PASS: JSONPointer '{ptr}' present"));
            } else {
                passed = false;
                notes.push(format!("FAIL: Required JSONPointer '{ptr}' missing"));
            }
        }

        let latency_ms = req.sample_latencies_ms.first().copied().unwrap_or(5.0);

        Ok(SimulatedResponse {
            request_id: req.id.clone(),
            resolved_url,
            method: req.method.as_str().to_string(),
            status_code: req.expected_status,
            latency_ms,
            response_body: body_val,
            assertions_passed: passed,
            assertion_notes: notes,
        })
    }

    pub fn upsert_request(
        &mut self,
        id: &str,
        name: &str,
        method: HttpMethod,
        url_template: &str,
        body_json: &str,
        expected_status: u16,
    ) -> Result<ApiRequestSpec, PacketError> {
        let clean_id = id.trim();
        if clean_id.is_empty() {
            return Err(PacketError::Validation("Request ID cannot be empty".into()));
        }
        if let Some(existing) = self.requests.iter_mut().find(|r| r.id == clean_id) {
            existing.name = name.trim().to_string();
            existing.method = method;
            existing.url_template = url_template.trim().to_string();
            existing.body_json = body_json.to_string();
            existing.expected_status = expected_status;
            return Ok(existing.clone());
        }
        let spec = ApiRequestSpec {
            id: clean_id.to_string(),
            name: if name.trim().is_empty() {
                clean_id.to_string()
            } else {
                name.trim().to_string()
            },
            method,
            url_template: url_template.trim().to_string(),
            headers: BTreeMap::new(),
            body_json: body_json.to_string(),
            expected_status,
            required_pointers: vec!["/status".into()],
            mock_response_json: r#"{"status":"ok"}"#.into(),
            sample_latencies_ms: vec![6.5, 7.1, 6.8, 8.2],
        };
        self.requests.push(spec.clone());
        Ok(spec)
    }

    pub fn delete_request(&mut self, request_id: &str) -> Result<(), PacketError> {
        let before = self.requests.len();
        self.requests.retain(|r| r.id != request_id);
        if self.requests.len() == before {
            return Err(PacketError::NotFound(request_id.to_string()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", content = "params", rename_all = "snake_case")]
pub enum Command {
    Status,
    Summary,
    ListRequests,
    UpsertRequest {
        id: String,
        name: String,
        method: String,
        url_template: String,
        body_json: String,
        expected_status: u16,
    },
    DeleteRequest {
        request_id: String,
    },
    SetEnvVar {
        key: String,
        value: String,
    },
    SimulateRequest {
        request_id: String,
    },
    /// Send a saved request for real (see the `send` module for the guard rails).
    SendRequest {
        request_id: String,
        #[serde(default = "one")]
        samples: usize,
    },
    /// Make one real JSON-RPC 2.0 call over HTTP POST.
    SendJsonrpc {
        url: String,
        method: String,
        #[serde(default)]
        params_json: String,
    },
    ValidateMcpFrame {
        frame_json: String,
    },
    DiffJsonPayloads {
        baseline_json: String,
        candidate_json: String,
    },
    VerifyContract {
        payload_json: String,
        required_pointers: Vec<String>,
    },
    AnalyzeLatency {
        samples_ms: Vec<f64>,
        sla_target_ms: f64,
    },
    CalculateTailFanout {
        fanout_services: usize,
        single_p99_ms: f64,
        rps: f64,
        mean_latency_ms: f64,
    },
    GenerateClientCode {
        request_id: String,
        target: String,
    },
    ExportOpenapiSpec,
}

impl Command {
    pub fn dispatch(&self, engine: &mut PacketEngine) -> Result<Value, PacketError> {
        match self {
            Self::Status => Ok(json!({
                "app": "packetcraft",
                "version": APP_VERSION,
                "status": "ready",
                "request_count": engine.requests.len(),
                "env_var_count": engine.env_vars.len(),
            })),
            Self::Summary => Ok(json!({
                "requests": engine.requests,
                "env_vars": engine.env_vars,
            })),
            Self::ListRequests => Ok(json!({
                "requests": engine.requests,
            })),
            Self::UpsertRequest {
                id,
                name,
                method,
                url_template,
                body_json,
                expected_status,
            } => {
                let m = HttpMethod::parse(method).ok_or_else(|| {
                    PacketError::Validation(format!("Invalid HTTP method '{method}'"))
                })?;
                let spec = engine.upsert_request(
                    id,
                    name,
                    m,
                    url_template,
                    body_json,
                    *expected_status,
                )?;
                Ok(json!({ "request": spec }))
            }
            Self::DeleteRequest { request_id } => {
                engine.delete_request(request_id)?;
                Ok(json!({ "deleted": request_id }))
            }
            Self::SetEnvVar { key, value } => {
                let k = key.trim();
                if k.is_empty() {
                    return Err(PacketError::Validation("Env key cannot be empty".into()));
                }
                engine.env_vars.insert(k.to_string(), value.clone());
                Ok(json!({ "key": k, "value": value, "env_vars": engine.env_vars }))
            }
            Self::SimulateRequest { request_id } => {
                let sim = engine.simulate_request(request_id)?;
                serde_json::to_value(sim).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::SendRequest {
                request_id,
                samples,
            } => {
                let live = engine.send_request(request_id, *samples, &SendPolicy::from_env())?;
                serde_json::to_value(live).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::SendJsonrpc {
                url,
                method,
                params_json,
            } => {
                let params: Value = if params_json.trim().is_empty() {
                    Value::Null
                } else {
                    serde_json::from_str(params_json)
                        .map_err(|e| PacketError::Validation(format!("params_json: {e}")))?
                };
                let out = send_jsonrpc(url, method, &params, &SendPolicy::from_env())?;
                serde_json::to_value(out).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::ValidateMcpFrame { frame_json } => {
                let rep = validate_mcp_frame(frame_json);
                serde_json::to_value(rep).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::DiffJsonPayloads {
                baseline_json,
                candidate_json,
            } => {
                let rep = diff_json_payloads(baseline_json, candidate_json)?;
                serde_json::to_value(rep).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::VerifyContract {
                payload_json,
                required_pointers,
            } => {
                let val: Value = serde_json::from_str(payload_json)
                    .map_err(|e| PacketError::Serialization(e.to_string()))?;
                let mut missing = Vec::new();
                for ptr in required_pointers {
                    if val.pointer(ptr).is_none() {
                        missing.push(ptr.clone());
                    }
                }
                Ok(json!({
                    "passed": missing.is_empty(),
                    "checked_count": required_pointers.len(),
                    "missing_pointers": missing,
                }))
            }
            Self::AnalyzeLatency {
                samples_ms,
                sla_target_ms,
            } => {
                let rep = analyze_latency(samples_ms, *sla_target_ms)?;
                serde_json::to_value(rep).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::CalculateTailFanout {
                fanout_services,
                single_p99_ms,
                rps,
                mean_latency_ms,
            } => {
                let rep =
                    calculate_tail_fanout(*fanout_services, *single_p99_ms, *rps, *mean_latency_ms);
                serde_json::to_value(rep).map_err(|e| PacketError::Serialization(e.to_string()))
            }
            Self::GenerateClientCode { request_id, target } => {
                let req = engine
                    .requests
                    .iter()
                    .find(|r| r.id == *request_id)
                    .ok_or_else(|| PacketError::NotFound(request_id.clone()))?;
                let code = generate_client_code(req, &engine.env_vars, target)?;
                Ok(json!({
                    "request_id": request_id,
                    "target": target,
                    "code": code,
                }))
            }
            Self::ExportOpenapiSpec => Ok(export_openapi_spec(&engine.requests, &engine.env_vars)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_interpolation_replaces_all_env_vars() {
        let eng = PacketEngine::vienna_fleet_seed();
        let sim = eng.simulate_request("req_health");
        assert!(sim.is_ok());
        if let Ok(s) = sim {
            assert_eq!(s.resolved_url, "http://127.0.0.1:10705/api/v1/health");
            assert!(s.assertions_passed);
        }
    }

    #[test]
    fn mcp_frame_validator_catches_invalid_tool_names_and_bad_versions() {
        let good = validate_mcp_frame(
            r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"packet_status","description":"Check status","inputSchema":{"type":"object"}}]}}"#,
        );
        assert!(good.valid);
        assert_eq!(good.tool_count, 1);

        let bad = validate_mcp_frame(
            r#"{"jsonrpc":"1.0","id":1,"result":{"tools":[{"name":"bad.tool/name","description":"","inputSchema":{"type":"array"}}]}}"#,
        );
        assert!(!bad.valid);
        assert!(bad.errors.len() >= 2);
    }

    #[test]
    fn structural_json_diff_detects_breaking_removals_and_type_changes() {
        let base = r#"{"version":1,"user":{"name":"Sandra","role":"admin"},"tags":["rust"]}"#;
        let cand =
            r#"{"version":"1","user":{"name":"Sandra"},"tags":["rust","egui"],"extra":true}"#;
        let rep = diff_json_payloads(base, cand);
        assert!(rep.is_ok());
        if let Ok(r) = rep {
            assert!(!r.identical);
            assert!(r.breaking_count >= 2); // /version type_changed + /user/role removed
            assert!(r.non_breaking_count >= 2); // /tags/1 added + /extra added
        }
    }

    #[test]
    fn latency_analyzer_computes_percentiles_and_sla_rate() {
        let samples = vec![10.0, 12.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 25.0, 80.0];
        let rep = analyze_latency(&samples, 30.0);
        assert!(rep.is_ok());
        if let Ok(r) = rep {
            assert_eq!(r.sample_count, 10);
            assert_eq!(r.min_ms, 10.0);
            assert_eq!(r.max_ms, 80.0);
            assert_eq!(r.sla_pass_rate_pct, 90.0);
        }
    }

    #[test]
    fn sqlite_roundtrip_persists_requests_and_env_vars() {
        let mut path = std::env::temp_dir();
        path.push(format!("packetcraft_test_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let mut eng = PacketEngine::vienna_fleet_seed();
        let _ = Command::SetEnvVar {
            key: "custom_host".into(),
            value: "https://goliath.local".into(),
        }
        .dispatch(&mut eng);
        assert!(eng.save_db(&path).is_ok());

        let loaded = load_from_db(&path).ok().flatten();
        let _ = std::fs::remove_file(&path);
        assert!(loaded.is_some());
        if let Some(l) = loaded {
            assert_eq!(
                l.env_vars.get("custom_host").map(String::as_str),
                Some("https://goliath.local")
            );
            assert_eq!(l.requests.len(), 4);
        }
    }
}
