# Changelog

## [0.3.0] - 2026-12-31

- First release with downloads: a Windows installer, plain programs and a Claude Desktop extension.
- Six workbenches: requests and collections, MCP and JSON-RPC checks, JSON comparison, response time figures, code generation, and Help.
- Requests are simulated until you switch on live sending for one, and then go only to this PC unless you allow other addresses.

### Added
- Live send path (`packetcraft-core::send`): `send_request` and `send_jsonrpc` as MCP tools (now 16), CLI subcommands `send-request` and `send-jsonrpc`, and a "Send for real" button in the Composer. Host allowlist (loopback default, `PACKETCRAFT_ALLOWED_HOSTS`), timeout, no redirects, body cap, unresolved-variable refusal, JSON-RPC envelope checks. 17 tests against a local TCP server.

### Changed
- README and HELP no longer describe the studio as simulation only, and list what the sender does not do.
- MCP `2026-07-28` is the advertised version; `2024-11-05` is only recognised as a legacy value by the frame validator.

## [0.2.0] - 2026-11-23

### Added
- Built 3-tier Pure-Rust ArtCraft workspace (`packetcraft-core`, `packetcraft-mcp`, `packetcraft-app`).
- Added 6 hierarchical workbenches (`Composer & Collections`, `MCP & JSON-RPC Dissector`, `JSON Diff & Assertions`, `Latency & Percentile Lab`, `Polyglot Code & Spec Forge`, `Assistant & Help`).
- Added structural JSONPointer diff engine, MCP `2026-07-28` frame validator, `p50/p95/p99` percentile analyzer, polyglot client code synthesizer (`curl`, `rust_reqwest`, `python_httpx`, `ts_fetch`, `openapi`), and bundled SQLite persistence (`rusqlite` 0.40).
- Added 14 MCP `2026-07-28` tools and 14 CLI subcommands sharing `Command::dispatch`.
