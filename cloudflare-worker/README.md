# ForgeMesh Studio — Remote MCP Relay (Cloudflare Worker)

Built-in zero-setup Cloudflare Worker powering ForgeMesh Studio's remote MCP tunnel (`https://forgemesh-studio.od8684688.workers.dev/<TOKEN>`), modeled on Ro-Studio's Streamable HTTP MCP relay with Durable Object edge bridging.

## Features
- **Zero-config built-in tunnel**: Every ForgeMesh Studio Android install auto-generates a private `fm_<24-hex>` token pointing to `https://forgemesh-studio.od8684688.workers.dev/<TOKEN>`.
- **Full MCP Streamable HTTP (`2025-06-18`, `2025-03-26`, `2024-11-05`)**: `POST`, `GET`, `DELETE`, `OPTIONS`, `Mcp-Session-Id`, `MCP-Protocol-Version`, `notifications/* -> 202`, `prompts/list`, `resources/list`, `ping`.
- **Offline MCP Fallback**: When the Android app is closed or backgrounded, `initialize`, `ping`, `tools/list`, `resources/list`, and `prompts/list` still succeed cleanly (returning cached or default 3D tool schemas), and `tools/call` returns an `isError: true` tool result instructing the user to open ForgeMesh Studio.
- **Route Compatibility**:
  - `POST /<TOKEN>` (default short URL)
  - `POST /mcp/<TOKEN>`
  - `POST /api/mcp/<TOKEN>` (Ro-Studio permanent URL format)
- **ChatGPT Custom GPT Actions (OpenAPI 3.1.0)**:
  - `GET /api/gpt/openapi.json` (paste into ChatGPT Custom GPT Actions schema import)
  - `POST /api/gpt/tools` (`{ "connectCode": "<TOKEN>" }`)
  - `POST /api/gpt/call` (`{ "connectCode": "<TOKEN>", "toolName": "add_primitive", "arguments": { "type": "sphere" } }`)
- **Health Check**: `GET /api/health`

## Deploy / Update on Cloudflare Workers (Free Tier)
```bash
cd cloudflare-worker
npx wrangler deploy
```
Uses SQLite-backed Durable Objects (`McpTunnelSession`) included on the Cloudflare Workers Free Tier—no KV namespace or third-party tunnel service required.
