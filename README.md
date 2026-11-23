# PacketCraft

**Zero-Bloat Pure-Rust Local API & MCP Protocol Workbench** (`L1 packetcraft-core` + `L2 packetcraft-mcp` + `L3 packetcraft-app`).

## Overview

PacketCraft replaces heavyweight 800 MB forced-cloud API clients (like Postman and Insomnia) with an offline-first, SQLite-backed Pure-Rust desktop studio and MCP `2026-07-28` server. It bundles 6 hierarchical workbenches:

1. **Composer & Collections** -- HTTP/REST/JSON-RPC request builder with `{{env_var}}` template interpolation, header management, deterministic offline simulation, and SQLite collection storage.
2. **MCP & JSON-RPC Dissector** -- validates MCP `2026-07-28` protocol frames (`initialize`, `tools/list`, `tools/call`, `resources/list`), checks client-safe tool names (`^[a-z0-9_-]{1,64}$`), and generates compliant MCP frames.
3. **JSON Diff & Contract Assertions** -- structural JSON diff engine comparing Baseline vs Candidate payloads by exact JSONPointer path (`/a/b/c`), flagging breaking schema changes and multi-rule contract checks.
4. **Latency & Percentile Lab** -- computes `min`, `max`, `mean`, `stddev`, `p50`, `p90`, `p95`, `p99`, `jitter_ms`, SLA compliance %, and Little's Law microservice fan-out amplification.
5. **Polyglot Code & Spec Forge** -- synthesizes copy-ready client code in `cURL`, Rust (`reqwest`), Python (`httpx`), TypeScript (`fetch`), plus OpenAPI 3.1 and Arazzo multi-step workflow specs.
6. **Assistant & 6-Tab Help** -- local-first API Co-Designer Chat and interactive documentation.

## Feature Matrix

| Capability | Status | Crate / Module |
|---|---|---|
| Request Composer, `{{env_var}}` Interpolation & SQLite Collection Vault | `Implemented` | `packetcraft-core`, `packetcraft-app` |
| MCP `2026-07-28` & JSON-RPC 2.0 Frame Dissector & Tool-Name Validator | `Implemented` | `packetcraft-core::model` |
| Structural JSON Diff Engine (JSONPointer Paths & Breaking Change Detection) | `Implemented` | `packetcraft-core::model` |
| Latency Percentile Histogrammer (`p50/p90/p95/p99`, Jitter & SLA Budget) | `Implemented` | `packetcraft-core::model` |
| Polyglot Code Generator (`curl`, `rust_reqwest`, `python_httpx`, `ts_fetch`, `openapi`) | `Implemented` | `packetcraft-core` |
| Bundled SQLite Persistence (`%LOCALAPPDATA%\packetcraft\packetcraft.db`) | `Implemented` | `packetcraft-core::db` |
| CLI (`--json`) + MCP `2026-07-28` Stdio Server (`14` tools) | `Implemented` | `packetcraft-mcp` |
| Native `eframe`/`egui` 0.37 Studio (6 Workbenches, WCAG AAA Dark/Light) | `Implemented` | `packetcraft-app` |

## Quick Start

```powershell
# Launch desktop studio
.\start.ps1

# Run headless smoke test
.\start.ps1 -Smoke

# Run CLI commands
cargo run -p packetcraft-mcp -- status --json
cargo run -p packetcraft-mcp -- list-requests
cargo run -p packetcraft-mcp -- analyze-latency --samples 11.2,13.5,14.9,18.4,41.0 --sla-ms 25.0
cargo run -p packetcraft-mcp -- export-code --id req_health --target rust_reqwest

# Run MCP 2026-07-28 stdio server
cargo run -p packetcraft-mcp -- --mcp
```

## License

Dual-licensed under `MIT OR Apache-2.0`.
