//! Comprehensive 6-Tab In-App Documentation for PacketCraft.

use crate::app::{HelpTab, PacketCraftApp};
use eframe::egui;
use packetcraft_core::APP_VERSION;

const HELP_MD: &str = include_str!("../../../HELP.md");

pub fn render_help_tab_content(app: &PacketCraftApp, ui: &mut egui::Ui) {
    match app.help_tab {
        HelpTab::GetStarted => {
            ui.label(HELP_MD);
        }
        HelpTab::ComposerEnv => {
            ui.heading(
                "Workbench 1: Request Composer, Collection Vault & Environment Interpolation",
            );
            ui.label(
                "PacketCraft stores your API endpoints and environment variables locally in a single bundled SQLite database with zero cloud synchronization or telemetry.",
            );
            ui.add_space(6.0);

            ui.group(|ui| {
                ui.strong("1. Template Variable Interpolation ({{key}})");
                ui.label("Any placeholder wrapped in double braces is resolved dynamically from the Environment Vault before execution or code generation:");
                ui.monospace(
                    "URL Template:    {{base_url}}/api/v1/health\nHeader Value:    Bearer {{api_token}}\nJSON Body:       {\"protocolVersion\": \"{{mcp_version}}\"}",
                );
                ui.label("Default seeded environment variables:");
                egui::Grid::new("help_env_grid").striped(true).show(ui, |ui| {
                    ui.strong("Variable");
                    ui.strong("Default Seed Value");
                    ui.strong("Purpose");
                    ui.end_row();
                    ui.monospace("{{base_url}}");
                    ui.monospace("http://127.0.0.1:10705");
                    ui.label("Local Fleet Memory / REST service base URL");
                    ui.end_row();
                    ui.monospace("{{ollama_url}}");
                    ui.monospace("http://127.0.0.1:11434");
                    ui.label("Goliath local Ollama model server");
                    ui.end_row();
                    ui.monospace("{{api_token}}");
                    ui.monospace("goliath-local-dev-token");
                    ui.label("Bearer token injected into Authorization headers");
                    ui.end_row();
                    ui.monospace("{{mcp_version}}");
                    ui.monospace("2026-07-28");
                    ui.label("Active Model Context Protocol specification revision");
                    ui.end_row();
                });
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("2. Adding & Managing Endpoints (Subpage: Collection & Env Vault)");
                ui.label("- Switch to 'Collection & Env Vault' in the sidebar under '1. Composer & Collections'.");
                ui.label("- Enter a unique Request ID (e.g. 'req_vla_status'), display name, HTTP verb (GET, POST, PUT, PATCH, DELETE), and URL template.");
                ui.label("- Click 'Save Endpoint' to persist immediately to SQLite. If the ID already exists, PacketCraft updates the endpoint in place.");
                ui.label("- Every saved endpoint includes RFC 6901 JSONPointer contract assertions (e.g. '/status', '/models/0/name') that run automatically when the endpoint is simulated.");
            });
        }
        HelpTab::McpJsonRpc => {
            ui.heading("Workbench 2: MCP 2026-07-28 & JSON-RPC 2.0 Protocol Frame Dissector");
            ui.label(
                "The MCP Dissector validates raw JSON-RPC 2.0 wire frames against the Model Context Protocol specification (2026-07-28 current spec, with backward-compatibility checks for 2025-11-25, 2025-06-18, 2025-03-26, and legacy 2024-11-05).",
            );
            ui.add_space(6.0);

            ui.group(|ui| {
                ui.strong("1. JSON-RPC 2.0 Envelope Classification Rules");
                egui::Grid::new("help_mcp_envelope_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Frame Kind");
                        ui.strong("Required Fields");
                        ui.strong("Forbidden Fields");
                        ui.strong("Example Method / Payload");
                        ui.end_row();

                        ui.monospace("request");
                        ui.monospace("jsonrpc=\"2.0\", id, method");
                        ui.monospace("result, error");
                        ui.monospace("initialize, tools/list, tools/call");
                        ui.end_row();

                        ui.monospace("notification");
                        ui.monospace("jsonrpc=\"2.0\", method");
                        ui.monospace("id, result, error");
                        ui.monospace("notifications/initialized, notifications/cancelled");
                        ui.end_row();

                        ui.monospace("response");
                        ui.monospace("jsonrpc=\"2.0\", id, result");
                        ui.monospace("method, error");
                        ui.monospace("{\"protocolVersion\":\"2026-07-28\", ...}");
                        ui.end_row();

                        ui.monospace("error_response");
                        ui.monospace("jsonrpc=\"2.0\", id, error");
                        ui.monospace("method, result");
                        ui.monospace("{\"code\":-32601,\"message\":\"Method not found\"}");
                        ui.end_row();
                    });
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("2. Client-Safe Tool Name & Schema Linting");
                ui.label("Strict MCP hosts (Claude Desktop, Antigravity, Cursor, Zed, OpenCode) reject entire servers if even one tool in 'tools/list' violates client rules:");
                ui.label("- Tool Name Regex: Must match ^[a-zA-Z0-9_-]{1,64}$ (no dots '.', slashes '/', colons ':', or spaces).");
                ui.label("- Input Schema Root: 'inputSchema.type' MUST be exactly \"object\" (arrays or primitives at the root schema fail schema validators).");
                ui.label("- Tool Description: Non-empty description string so agent planners can route tool calls accurately.");
                ui.label("- Protocol Revision Notice: Frames carrying legacy '2024-11-05' emit a warning recommending migration to '2026-07-28' (Multi-Round Tool Resolution / modern capability negotiation).");
            });
        }
        HelpTab::DiffContracts => {
            ui.heading(
                "Workbenches 3 & 4: Structural JSONPointer Diff, Contract Verifier & Latency Lab",
            );
            ui.add_space(4.0);

            ui.group(|ui| {
                ui.strong("1. Structural JSONPointer Diff Engine (RFC 6901)");
                ui.label("Unlike line-by-line text diffs that break whenever keys are reordered or whitespace changes, PacketCraft parses both JSON payloads into ASTs and compares every node by its canonical JSONPointer path (e.g. '/user/role', '/models/0/name'):");
                ui.label("- [BREAKING] removed: A field or array element present in Baseline is missing in Candidate.");
                ui.label("- [BREAKING] type_changed: A field changed JSON type (e.g. number 1 -> string \"1\", or object -> null).");
                ui.label("- [NON-BREAKING] added: A new field or array element was added in Candidate without removing existing fields.");
                ui.label("- [NON-BREAKING] value_changed: A field kept the same JSON type but changed scalar value (e.g. version 1 -> 2).");
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("2. Latency Percentiles, Jitter & Microservice Tail Amplification");
                ui.label("Mean latency hides tail spikes. PacketCraft sorts raw latency samples and computes:");
                ui.monospace(
                    "p50 (Median)      : 50% of requests finish at or below this latency\np90 / p95 / p99   : Tail latency percentiles across sorted sample distribution\nJitter (p99 - p50): Spread between median and 99th-percentile tail\nSLA Pass Rate (%) : Percentage of samples <= SLA Target (ms)",
                );
                ui.add_space(4.0);
                ui.strong("3. Microservice Fan-Out Amplification & Little's Law (Subpage 2)");
                ui.label("When a single user request fans out to K parallel backend services, the probability that ALL K calls finish within the single-service p99 is (0.99)^K:");
                ui.monospace(
                    "K = 1 service   -> 99.00% within p99\nK = 10 services -> 90.44% within p99\nK = 50 services -> 60.50% within p99 (nearly 40% of user requests hit a p99 spike!)",
                );
                ui.label("Little's Law In-Flight Concurrency: L = lambda * W, where lambda is arrival rate (requests/sec) and W is mean latency in seconds.");
            });
        }
        HelpTab::CliMcp => {
            ui.heading("L2 CLI Subcommands & 14 MCP Tools Reference");
            ui.label("Both the human CLI and the MCP stdio server invoke the exact same L1 'Command::dispatch' bus.");
            ui.add_space(6.0);

            ui.group(|ui| {
                ui.strong("1. Complete 14 MCP Tools Table");
                egui::Grid::new("help_mcp_tools_table")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("MCP Tool Name");
                        ui.strong("CLI Subcommand");
                        ui.strong("Arguments & Behavior");
                        ui.end_row();

                        for (tool, cli, desc) in [
                            ("packet_status", "status", "Engine version, saved request count, and env var count"),
                            ("packet_summary", "summary", "Full dump of all saved requests and environment variables"),
                            ("list_requests", "list-requests", "List all endpoints in the SQLite collection"),
                            ("upsert_request", "upsert-request", "Create or update an endpoint (id, name, method, url_template, body_json, expected_status)"),
                            ("delete_request", "delete-request", "Remove an endpoint by request_id"),
                            ("set_env_var", "set-env", "Upsert a template variable {{key}} = value"),
                            ("simulate_request", "run-request", "Interpolate {{env_vars}}, simulate response, and check JSONPointer assertions"),
                            ("validate_mcp_frame", "validate-mcp", "Validate JSON-RPC 2.0 envelope, MCP 2026-07-28 version, and tool name regex"),
                            ("diff_json_payloads", "diff-json", "Recursive JSONPointer diff classifying BREAKING vs NON-BREAKING changes"),
                            ("verify_contract", "verify-contract", "Check that all required JSONPointers exist in a candidate JSON payload"),
                            ("analyze_latency", "analyze-latency", "Compute min, max, mean, stddev, p50, p90, p95, p99, jitter, and SLA %"),
                            ("calculate_tail_fanout", "tail-fanout", "Compute (0.99)^K fan-out tail probability and Little's Law concurrency"),
                            ("generate_client_code", "export-code", "Generate curl, rust_reqwest, python_httpx, or ts_fetch snippet"),
                            ("export_openapi_spec", "export-openapi", "Export the entire collection as an OpenAPI 3.1.0 JSON document"),
                        ] {
                            ui.monospace(tool);
                            ui.monospace(cli);
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("2. IDE MCP Client Configuration (mcp_config.json)");
                ui.monospace(
                    "{\n  \"mcpServers\": {\n    \"packetcraft\": {\n      \"command\": \"D:\\\\Dev\\\\repos\\\\packetcraft\\\\target\\\\release\\\\packetcraft-mcp.exe\",\n      \"args\": [\"--mcp\"]\n    }\n  }\n}",
                );
            });
        }
        HelpTab::TechnicalInfo => {
            ui.heading("Technical Architecture, Storage Schema & Verification Gates");
            ui.add_space(4.0);

            ui.group(|ui| {
                ui.strong("1. 3-Tier Pure-Rust ArtCraft Architecture");
                ui.label(format!("Application Version: v{APP_VERSION}"));
                ui.label(format!("Active SQLite Database Path: {}", app.db_path.display()));
                ui.monospace(
                    "L1: crates/packetcraft-core  (Pure-Rust domain engine, rusqlite 0.40 bundled, Command::dispatch)\nL2: crates/packetcraft-mcp   (clap 4.5 CLI + MCP 2026-07-28 JSON-RPC 2.0 stdio server)\nL3: crates/packetcraft-app   (eframe/egui 0.37 native desktop studio + egui_kittest harness)",
                );
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("2. SQLite Schema (api_requests & env_vars)");
                ui.monospace(
                    "CREATE TABLE api_requests (\n    id TEXT PRIMARY KEY,\n    name TEXT NOT NULL,\n    method TEXT NOT NULL,\n    url_template TEXT NOT NULL,\n    headers_json TEXT NOT NULL,\n    body_json TEXT NOT NULL,\n    expected_status INTEGER NOT NULL,\n    required_pointers_json TEXT NOT NULL,\n    mock_response_json TEXT NOT NULL,\n    sample_latencies_json TEXT NOT NULL\n);\nCREATE TABLE env_vars (\n    key TEXT PRIMARY KEY,\n    val TEXT NOT NULL\n);",
                );
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.strong("3. Safety & Quality Containment Invariants");
                ui.label("- #![forbid(unsafe_code)] enforced across all three workspace crates.");
                ui.label("- clippy::deny(unwrap_used, expect_used, panic, todo, unimplemented) enforced at workspace level.");
                ui.label("- Zero network ports bound by the desktop studio; L3 calls L1 directly in-process.");
                ui.label("- Headless egui_kittest accessibility and rendering verification across all 12 workbench subpages and all 6 help tabs.");
            });
        }
    }
}
