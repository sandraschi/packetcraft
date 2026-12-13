# PacketCraft Help & User Guide

## Get Started

**What is PacketCraft?**
PacketCraft is a zero-bloat 3-tier Pure-Rust ArtCraft API & MCP Protocol Workbench that replaces heavyweight 800 MB cloud-locked API clients (like Postman/Insomnia) with a local SQLite-backed native desktop studio and MCP `2026-07-28` server.

It provides 6 integrated workbenches in the left sidebar:
1. **Composer & Collections** -- HTTP/REST/JSON-RPC request builder with `{{env_var}}` template interpolation, header management, a deterministic offline simulation (mock responses), a real HTTP and JSON-RPC send path with guard rails (see Live sending), and SQLite collection storage.
2. **MCP & JSON-RPC Dissector** -- validates MCP `2026-07-28` protocol frames (`initialize`, `tools/list`, `tools/call`, `resources/list`), checks client-safe tool names (`^[a-z0-9_-]{1,64}$`), and generates compliant MCP frames.
3. **JSON Diff & Assertions** -- structural JSON diff engine comparing Baseline vs Candidate responses by exact JSONPointer path (`/a/b/c`), flagging breaking schema changes and contract assertion results.
4. **Latency & Percentile Lab** -- computes `min`, `max`, `mean`, `stddev`, `p50`, `p90`, `p95`, `p99`, `jitter_ms`, SLA compliance %, and Little's Law concurrency budgets.
5. **Polyglot Code & Spec Forge** -- synthesizes copy-ready client snippets in `cURL`, Rust (`reqwest`), Python (`httpx`), TypeScript (`fetch`), and exports OpenAPI 3.1 / Arazzo workflow specs.
6. **Assistant & Help** -- local-first API Co-Designer Chat and 6-tab interactive documentation.

### First steps

1. **Start the app.** Double-click `start.bat` (or run `.\start.ps1`).
2. **Set the environment.** Set `base_url` to your service, for example
   `http://127.0.0.1:8080`, so every request can use `{{base_url}}`.
3. **Build a request.** In Composer & Collections write method, URL, headers and body; it is
   stored in your collection.
4. **Try it offline, then for real.** Simulate it for a mock response; live sending is opt-in per
   request and reaches loopback hosts only unless you allow more (see Live sending).
5. **Get client code.** In Polyglot Code & Spec Forge copy the request as cURL, Rust, Python or
   TypeScript, or export an OpenAPI 3.1 spec.

## Functions

- **Template Variables**: Interpolate `{{base_url}}`, `{{api_token}}`, `{{mcp_version}}` across URLs, headers, and request bodies.
- **SQLite Persistence**: Auto-saves endpoints, environment variables, and latency history to `%LOCALAPPDATA%\packetcraft\packetcraft.db` (or `--db <PATH>`).

## Usage

### In the window

Paste a JSON-RPC frame from your MCP server into the MCP & JSON-RPC Dissector: it says whether
the frame and every tool name pass strict client validation.

### CLI
```powershell
packetcraft-mcp status --json
packetcraft-mcp list-requests
packetcraft-mcp run-request --id req_health
packetcraft-mcp validate-mcp --frame "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}"
packetcraft-mcp diff-json --baseline "{\"version\":1}" --candidate "{\"version\":2}"
packetcraft-mcp analyze-latency --samples 12.4,14.1,15.8,19.2,42.0,13.5 --sla-ms 25.0
packetcraft-mcp export-code --id req_health --target rust_reqwest
```

### MCP Server (`2026-07-28` stdio)
```powershell
packetcraft-mcp --mcp
```
Exposes 16 MCP tools: `packet_status`, `packet_summary`, `list_requests`, `upsert_request`, `delete_request`, `set_env_var`, `simulate_request`, `validate_mcp_frame`, `diff_json_payloads`, `verify_contract`, `analyze_latency`, `calculate_tail_fanout`, `generate_client_code`, `export_openapi_spec`, `send_request`, and `send_jsonrpc`. The last two really send over the network: loopback hosts only unless the `PACKETCRAFT_ALLOWED_HOSTS` environment variable (set by the user, not by the tool caller) allows more; no redirects, 5 s timeout, 2 MiB response cap.

## Tips

- Use `{{base_url}}` in your endpoint URLs so switching environments updates every request in the collection automatically.
- Use **MCP & JSON-RPC Dissector** before shipping any new MCP server to verify that all tool names and JSON-RPC frames pass strict client validation.
- Press `Ctrl+K` for the Command Palette, `F1` for Help, and `Ctrl+MouseWheel` to zoom the UI.
- `diff-json` shows a breaking change by JSON pointer (`/a/b/c`); run it on the old and new
  response before you release an API change.
- `analyze-latency --sla-ms 25` tells you the share of samples within your SLA, not just the mean.
- Keep tokens in environment variables (`{{api_token}}`) instead of typing them into each
  request.

## Other Crafts

PacketCraft is part of the `sandraschi` Pure-Rust ArtCraft ecosystem alongside `logiccraft`, `graphcraft`, `mathcraft`, `robotcraft`, `smbcraft`, `gamecraft`, and `lenscraft`.

- No data is exchanged with these crafts yet (as of 2026-12-13). Use the Dissector on any craft's
  MCP server (`<craft>-mcp --mcp`) to check its frames and tool names.

## Common Pitfalls & Safety

- **Live sending is real traffic.** `send_request` and `send_jsonrpc` reach loopback hosts only,
  unless you set `PACKETCRAFT_ALLOWED_HOSTS` yourself; an agent cannot widen it. Widen it only for
  hosts you are allowed to test.
- **Tokens are saved with your collection.** Environment variables such as `{{api_token}}` are
  stored in `%LOCALAPPDATA%\packetcraft\packetcraft.db`; protect that file like a password file
  and do not share it.
- **Generated code contains what you typed.** Copied cURL or client code can include headers and
  tokens; check it before you paste it into a ticket or a chat.
- **Simulated is not sent.** A mock response says nothing about the real server; send live
  before you trust a contract check.
- **Limits on live sends:** no redirects, 5 s timeout, 2 MiB response cap.

## Planned Extensions

No feature roadmap in this repo (as of 2026-12-13); `mcp-central-docs/projects/packetcraft/`
holds only its README.
