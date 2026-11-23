# Changelog

## [0.2.0] - 2026-11-23

### Added
- Built 3-tier Pure-Rust ArtCraft workspace (`packetcraft-core`, `packetcraft-mcp`, `packetcraft-app`).
- Added 6 hierarchical workbenches (`Composer & Collections`, `MCP & JSON-RPC Dissector`, `JSON Diff & Assertions`, `Latency & Percentile Lab`, `Polyglot Code & Spec Forge`, `Assistant & Help`).
- Added structural JSONPointer diff engine, MCP `2024-11-05` frame validator, `p50/p95/p99` percentile analyzer, polyglot client code synthesizer (`curl`, `rust_reqwest`, `python_httpx`, `ts_fetch`, `openapi`), and bundled SQLite persistence (`rusqlite` 0.40).
- Added 14 MCP `2024-11-05` tools and 14 CLI subcommands sharing `Command::dispatch`.
