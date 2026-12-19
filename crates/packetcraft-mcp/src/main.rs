//! PacketCraft L2 CLI & MCP `2026-07-28` stdio server.
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use packetcraft_core::{default_db_path, Command, PacketEngine, APP_VERSION};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Parser)]
#[command(
    name = "packetcraft-mcp",
    version,
    about = "PacketCraft Local API & MCP Protocol Workbench"
)]
pub struct Cli {
    /// Emit structured JSON output
    #[arg(long, global = true, default_value_t = false)]
    pub json: bool,

    /// Optional SQLite database file path override
    #[arg(long, global = true)]
    pub db: Option<PathBuf>,

    /// Launch MCP 2026-07-28 JSON-RPC server on stdio
    #[arg(long, global = true, default_value_t = false)]
    pub mcp: bool,

    #[command(subcommand)]
    pub subcommand: Option<CliSub>,
}

#[derive(Debug, Subcommand)]
pub enum CliSub {
    /// Run MCP 2026-07-28 JSON-RPC server on stdio
    Mcp,
    /// Show PacketCraft status
    Status,
    /// Show full collection and environment variable summary
    Summary,
    /// List saved API requests
    ListRequests,
    /// Add or update an API request in the collection
    UpsertRequest {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "GET")]
        method: String,
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "")]
        body: String,
        #[arg(long, default_value_t = 200)]
        expected_status: u16,
    },
    /// Delete an API request by ID
    DeleteRequest {
        #[arg(long)]
        id: String,
    },
    /// Set an environment variable (`{{key}}`)
    SetEnv {
        #[arg(long)]
        key: String,
        #[arg(long)]
        value: String,
    },
    /// Run a saved API request and evaluate its JSONPointer assertions
    RunRequest {
        #[arg(long, default_value = "req_health")]
        id: String,
    },
    /// Really send a saved request over HTTP (loopback only unless PACKETCRAFT_ALLOWED_HOSTS widens it)
    SendRequest {
        #[arg(long, default_value = "req_health")]
        id: String,
        #[arg(long, default_value_t = 1)]
        samples: usize,
    },
    /// Make one real JSON-RPC 2.0 call over HTTP POST (same host allowlist)
    SendJsonrpc {
        #[arg(long)]
        url: String,
        #[arg(long)]
        method: String,
        #[arg(long, default_value = "")]
        params: String,
    },
    /// Validate an MCP 2026-07-28 JSON-RPC 2.0 frame
    ValidateMcp {
        #[arg(long)]
        frame: String,
    },
    /// Compute structural JSON diff between baseline and candidate JSON payloads
    DiffJson {
        #[arg(long)]
        baseline: String,
        #[arg(long)]
        candidate: String,
    },
    /// Verify required JSONPointer paths on a JSON payload
    VerifyContract {
        #[arg(long)]
        payload: String,
        #[arg(long, value_delimiter = ',')]
        pointers: Vec<String>,
    },
    /// Analyze latency percentiles (p50, p90, p95, p99, jitter, SLA pass rate)
    AnalyzeLatency {
        #[arg(long, value_delimiter = ',')]
        samples: Vec<f64>,
        #[arg(long, default_value_t = 25.0)]
        sla_ms: f64,
    },
    /// Calculate microservice fan-out tail-latency amplification and Little's Law concurrency
    TailFanout {
        #[arg(long, default_value_t = 10)]
        fanout: usize,
        #[arg(long, default_value_t = 20.0)]
        single_p99_ms: f64,
        #[arg(long, default_value_t = 250.0)]
        rps: f64,
        #[arg(long, default_value_t = 8.0)]
        mean_latency_ms: f64,
    },
    /// Generate polyglot client code (curl, rust_reqwest, python_httpx, ts_fetch)
    ExportCode {
        #[arg(long, default_value = "req_health")]
        id: String,
        #[arg(long, default_value = "rust_reqwest")]
        target: String,
    },
    /// Export the collection as an OpenAPI 3.1.0 JSON specification
    ExportOpenapi,
}

fn main() {
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);
    let mut engine = PacketEngine::open_or_seed(&db_path).unwrap_or_default();

    if cli.mcp || matches!(cli.subcommand, Some(CliSub::Mcp)) {
        run_mcp_stdio(&mut engine, &db_path);
        return;
    }

    let cmd = match cli.subcommand.unwrap_or(CliSub::Status) {
        CliSub::Mcp | CliSub::Status => Command::Status,
        CliSub::Summary => Command::Summary,
        CliSub::ListRequests => Command::ListRequests,
        CliSub::UpsertRequest {
            id,
            name,
            method,
            url,
            body,
            expected_status,
        } => Command::UpsertRequest {
            id,
            name,
            method,
            url_template: url,
            body_json: body,
            expected_status,
        },
        CliSub::DeleteRequest { id } => Command::DeleteRequest { request_id: id },
        CliSub::SetEnv { key, value } => Command::SetEnvVar { key, value },
        CliSub::RunRequest { id } => Command::SimulateRequest { request_id: id },
        CliSub::SendRequest { id, samples } => Command::SendRequest {
            request_id: id,
            samples,
        },
        CliSub::SendJsonrpc {
            url,
            method,
            params,
        } => Command::SendJsonrpc {
            url,
            method,
            params_json: params,
        },
        CliSub::ValidateMcp { frame } => Command::ValidateMcpFrame { frame_json: frame },
        CliSub::DiffJson {
            baseline,
            candidate,
        } => Command::DiffJsonPayloads {
            baseline_json: baseline,
            candidate_json: candidate,
        },
        CliSub::VerifyContract { payload, pointers } => Command::VerifyContract {
            payload_json: payload,
            required_pointers: pointers,
        },
        CliSub::AnalyzeLatency { samples, sla_ms } => Command::AnalyzeLatency {
            samples_ms: samples,
            sla_target_ms: sla_ms,
        },
        CliSub::TailFanout {
            fanout,
            single_p99_ms,
            rps,
            mean_latency_ms,
        } => Command::CalculateTailFanout {
            fanout_services: fanout,
            single_p99_ms,
            rps,
            mean_latency_ms,
        },
        CliSub::ExportCode { id, target } => Command::GenerateClientCode {
            request_id: id,
            target,
        },
        CliSub::ExportOpenapi => Command::ExportOpenapiSpec,
    };

    match cmd.dispatch(&mut engine) {
        Ok(val) => {
            let _ = engine.save_db(&db_path);
            let out = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string());
            println!("{out}");
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

/// Newest MCP revision this server speaks.
const PROTOCOL_VERSION: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL_VERSION`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported"), BUG-098.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: Option<&serde_json::Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(serde_json::Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL_VERSION)
}

pub fn handle_mcp_request(req: &Value, engine: &mut PacketEngine, db_path: &Path) -> Option<Value> {
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let id = req.get("id").cloned();

    if method.starts_with("notifications/") {
        return None;
    }
    let req_id = id?;

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": negotiate_protocol(req.get("params")),
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": {
                    "name": "packetcraft-mcp",
                    "version": APP_VERSION
                }
            }
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "tools": mcp_tools_schema()
            }
        })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let cmd_res = match name {
                "packet_status" => Command::Status.dispatch(engine),
                "packet_summary" => Command::Summary.dispatch(engine),
                "list_requests" => Command::ListRequests.dispatch(engine),
                "upsert_request" => {
                    let id = args
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let name = args
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let method = args
                        .get("method")
                        .and_then(Value::as_str)
                        .unwrap_or("GET")
                        .to_string();
                    let url_template = args
                        .get("url_template")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let body_json = args
                        .get("body_json")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let expected_status = args
                        .get("expected_status")
                        .and_then(Value::as_u64)
                        .unwrap_or(200) as u16;
                    Command::UpsertRequest {
                        id,
                        name,
                        method,
                        url_template,
                        body_json,
                        expected_status,
                    }
                    .dispatch(engine)
                }
                "delete_request" => {
                    let request_id = args
                        .get("request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Command::DeleteRequest { request_id }.dispatch(engine)
                }
                "set_env_var" => {
                    let key = args
                        .get("key")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let value = args
                        .get("value")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Command::SetEnvVar { key, value }.dispatch(engine)
                }
                "simulate_request" => {
                    let request_id = args
                        .get("request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("req_health")
                        .to_string();
                    Command::SimulateRequest { request_id }.dispatch(engine)
                }
                "validate_mcp_frame" => {
                    let frame_json = args
                        .get("frame_json")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Command::ValidateMcpFrame { frame_json }.dispatch(engine)
                }
                "diff_json_payloads" => {
                    let baseline_json = args
                        .get("baseline_json")
                        .and_then(Value::as_str)
                        .unwrap_or("{}")
                        .to_string();
                    let candidate_json = args
                        .get("candidate_json")
                        .and_then(Value::as_str)
                        .unwrap_or("{}")
                        .to_string();
                    Command::DiffJsonPayloads {
                        baseline_json,
                        candidate_json,
                    }
                    .dispatch(engine)
                }
                "verify_contract" => {
                    let payload_json = args
                        .get("payload_json")
                        .and_then(Value::as_str)
                        .unwrap_or("{}")
                        .to_string();
                    let required_pointers: Vec<String> = args
                        .get("required_pointers")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    Command::VerifyContract {
                        payload_json,
                        required_pointers,
                    }
                    .dispatch(engine)
                }
                "analyze_latency" => {
                    let samples_ms: Vec<f64> = args
                        .get("samples_ms")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
                        .unwrap_or_default();
                    let sla_target_ms = args
                        .get("sla_target_ms")
                        .and_then(Value::as_f64)
                        .unwrap_or(25.0);
                    Command::AnalyzeLatency {
                        samples_ms,
                        sla_target_ms,
                    }
                    .dispatch(engine)
                }
                "calculate_tail_fanout" => {
                    let fanout_services = args
                        .get("fanout_services")
                        .and_then(Value::as_u64)
                        .unwrap_or(10) as usize;
                    let single_p99_ms = args
                        .get("single_p99_ms")
                        .and_then(Value::as_f64)
                        .unwrap_or(20.0);
                    let rps = args.get("rps").and_then(Value::as_f64).unwrap_or(250.0);
                    let mean_latency_ms = args
                        .get("mean_latency_ms")
                        .and_then(Value::as_f64)
                        .unwrap_or(8.0);
                    Command::CalculateTailFanout {
                        fanout_services,
                        single_p99_ms,
                        rps,
                        mean_latency_ms,
                    }
                    .dispatch(engine)
                }
                "generate_client_code" => {
                    let request_id = args
                        .get("request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("req_health")
                        .to_string();
                    let target = args
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("rust_reqwest")
                        .to_string();
                    Command::GenerateClientCode { request_id, target }.dispatch(engine)
                }
                "send_request" => {
                    let request_id = args
                        .get("request_id")
                        .and_then(Value::as_str)
                        .unwrap_or("req_health")
                        .to_string();
                    let samples = args
                        .get("samples")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or(1);
                    Command::SendRequest {
                        request_id,
                        samples,
                    }
                    .dispatch(engine)
                }
                "send_jsonrpc" => {
                    let url = args
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let method = args
                        .get("method")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let params_json = args
                        .get("params_json")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Command::SendJsonrpc {
                        url,
                        method,
                        params_json,
                    }
                    .dispatch(engine)
                }
                "export_openapi_spec" => Command::ExportOpenapiSpec.dispatch(engine),
                other => Err(packetcraft_core::PacketError::Validation(format!(
                    "Unknown tool '{other}'"
                ))),
            };

            match cmd_res {
                Ok(val) => {
                    let _ = engine.save_db(db_path);
                    let text = serde_json::to_string_pretty(&val).unwrap_or_default();
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    }))
                }
                Err(e) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": e.to_string() }],
                        "isError": true
                    }
                })),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        })),
    }
}

fn mcp_tools_schema() -> Value {
    json!([
        { "name": "packet_status", "description": "Get PacketCraft engine status, saved request count, and environment variable count.", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "packet_summary", "description": "Return all saved API requests and environment variables.", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "list_requests", "description": "List all saved API requests in the PacketCraft collection.", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "upsert_request", "description": "Create or update an API request spec in the collection.", "inputSchema": { "type": "object", "properties": { "id": { "type": "string" }, "name": { "type": "string" }, "method": { "type": "string" }, "url_template": { "type": "string" }, "body_json": { "type": "string" }, "expected_status": { "type": "integer" } }, "required": ["id", "url_template"] } },
        { "name": "delete_request", "description": "Delete a saved API request by ID.", "inputSchema": { "type": "object", "properties": { "request_id": { "type": "string" } }, "required": ["request_id"] } },
        { "name": "set_env_var", "description": "Set an environment template variable ({{key}}).", "inputSchema": { "type": "object", "properties": { "key": { "type": "string" }, "value": { "type": "string" } }, "required": ["key", "value"] } },
        { "name": "simulate_request", "description": "Execute a saved request with {{env_var}} interpolation and verify JSONPointer assertions.", "inputSchema": { "type": "object", "properties": { "request_id": { "type": "string" } }, "required": ["request_id"] } },
        { "name": "validate_mcp_frame", "description": "Validate an MCP 2026-07-28 JSON-RPC 2.0 frame and verify client-safe tool names.", "inputSchema": { "type": "object", "properties": { "frame_json": { "type": "string" } }, "required": ["frame_json"] } },
        { "name": "diff_json_payloads", "description": "Compute structural JSONPointer diff between baseline and candidate JSON payloads.", "inputSchema": { "type": "object", "properties": { "baseline_json": { "type": "string" }, "candidate_json": { "type": "string" } }, "required": ["baseline_json", "candidate_json"] } },
        { "name": "verify_contract", "description": "Check required JSONPointer paths on a JSON payload.", "inputSchema": { "type": "object", "properties": { "payload_json": { "type": "string" }, "required_pointers": { "type": "array", "items": { "type": "string" } } }, "required": ["payload_json", "required_pointers"] } },
        { "name": "analyze_latency", "description": "Compute min, max, mean, stddev, p50, p90, p95, p99, jitter_ms, and SLA pass rate.", "inputSchema": { "type": "object", "properties": { "samples_ms": { "type": "array", "items": { "type": "number" } }, "sla_target_ms": { "type": "number" } }, "required": ["samples_ms"] } },
        { "name": "calculate_tail_fanout", "description": "Calculate microservice fan-out tail-latency amplification and Little's Law concurrency.", "inputSchema": { "type": "object", "properties": { "fanout_services": { "type": "integer" }, "single_p99_ms": { "type": "number" }, "rps": { "type": "number" }, "mean_latency_ms": { "type": "number" } } } },
        { "name": "generate_client_code", "description": "Synthesize polyglot client code (curl, rust_reqwest, python_httpx, ts_fetch) for a request.", "inputSchema": { "type": "object", "properties": { "request_id": { "type": "string" }, "target": { "type": "string" } }, "required": ["request_id", "target"] } },
        { "name": "export_openapi_spec", "description": "Export the collection as an OpenAPI 3.1.0 JSON specification.", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "send_request", "description": "REALLY send a saved request over HTTP and evaluate its assertions against the live response. Loopback hosts only unless PACKETCRAFT_ALLOWED_HOSTS widens the allowlist. Timeouts, no redirects, body size cap.", "inputSchema": { "type": "object", "properties": { "request_id": { "type": "string" }, "samples": { "type": "integer", "description": "Number of sequential sends for latency stats (default 1)" } }, "required": ["request_id"] } },
        { "name": "send_jsonrpc", "description": "Make one real JSON-RPC 2.0 call over HTTP POST and validate the response envelope (id match, result xor error). Same host allowlist as send_request.", "inputSchema": { "type": "object", "properties": { "url": { "type": "string" }, "method": { "type": "string" }, "params_json": { "type": "string" } }, "required": ["url", "method"] } }
    ])
}

fn run_mcp_stdio(engine: &mut PacketEngine, db_path: &Path) {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(raw) = line else { break };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(resp) = handle_mcp_request(&req, engine, db_path) {
            if let Ok(s) = serde_json::to_string(&resp) {
                let _ = writeln!(stdout, "{s}");
                let _ = stdout.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("packetcraft_mcp_test_{}.db", std::process::id()));
        p
    }

    #[test]
    fn mcp_initialize_and_tools_list_return_16_tools() {
        let mut eng = PacketEngine::default();
        let db = temp_db();
        let init = handle_mcp_request(
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
            &mut eng,
            &db,
        );
        assert!(init.is_some());

        let list = handle_mcp_request(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            &mut eng,
            &db,
        )
        .unwrap_or_default();
        let tools = list["result"]["tools"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0);
        assert_eq!(tools, 16);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn mcp_tools_call_executes_diff_latency_and_codegen() {
        let mut eng = PacketEngine::default();
        let db = temp_db();

        let diff = handle_mcp_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "diff_json_payloads",
                    "arguments": {
                        "baseline_json": "{\"a\":1}",
                        "candidate_json": "{\"a\":2}"
                    }
                }
            }),
            &mut eng,
            &db,
        )
        .unwrap_or_default();
        assert_eq!(diff["result"]["isError"], false);

        let lat = handle_mcp_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "analyze_latency",
                    "arguments": {
                        "samples_ms": [4.0, 5.0, 6.0, 12.0],
                        "sla_target_ms": 15.0
                    }
                }
            }),
            &mut eng,
            &db,
        )
        .unwrap_or_default();
        assert_eq!(lat["result"]["isError"], false);

        let code = handle_mcp_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "generate_client_code",
                    "arguments": {
                        "request_id": "req_health",
                        "target": "rust_reqwest"
                    }
                }
            }),
            &mut eng,
            &db,
        )
        .unwrap_or_default();
        assert_eq!(code["result"]["isError"], false);
        let _ = std::fs::remove_file(&db);
    }
}

#[cfg(test)]
mod bug098_negotiate_tests {
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| serde_json::json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(Some(&p("2024-11-05"))), "2024-11-05");
        assert_eq!(negotiate_protocol(Some(&p("2025-06-18"))), "2025-06-18");
        assert_eq!(negotiate_protocol(Some(&p("1999-01-01"))), PROTOCOL_VERSION);
        assert_eq!(negotiate_protocol(None), PROTOCOL_VERSION);
    }
}
