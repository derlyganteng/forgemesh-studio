/**
 * ForgeMesh Studio — Remote MCP Tunnel (Cloudflare Worker + Durable Object)
 *
 * Exact MCP endpoint format:
 *   https://forgemesh-studio.workers.dev/<TOKEN>
 *
 * Compatible with:
 *   - Claude Desktop / Claude Code / Cursor / Windsurf / Gemini CLI (MCP Streamable HTTP)
 *   - ForgeMesh Studio Android app (built-in Remote MCP Tunnel bridge)
 *   - Cloudflare Workers Free Tier (uses SQLite-backed Durable Objects)
 *
 * Routes:
 *   GET  /                        -> Landing / health info (never exposes tokens)
 *   POST /<TOKEN>                 -> MCP JSON-RPC 2.0 endpoint (Streamable HTTP)
 *   GET  /<TOKEN>                 -> Live tunnel status & device connectivity check
 *   GET  /bridge/<TOKEN>/poll     -> Android app long-poll for incoming MCP commands
 *   POST /bridge/<TOKEN>/reply    -> Android app posts JSON-RPC response back to client
 */

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type, Authorization, Mcp-Session-Id, Accept",
};

const PROTOCOL_VERSION = "2025-03-26";
const SERVER_INFO = {
  name: "forgemesh-studio-mcp",
  version: "3.1.0",
};

function isValidToken(token) {
  return typeof token === "string" && /^[A-Za-z0-9_-]{12,128}$/.test(token);
}

function jsonResponse(body, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      ...CORS_HEADERS,
      ...extraHeaders,
    },
  });
}

function rpcError(id, code, message, data = undefined) {
  const err = { code, message };
  if (data !== undefined) err.data = data;
  return { jsonrpc: "2.0", id: id ?? null, error: err };
}

export default {
  async fetch(request, env) {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }

    const url = new URL(request.url);
    const segments = url.pathname.split("/").filter(Boolean);

    // Root landing page
    if (segments.length === 0) {
      return new Response(
        `<!doctype html>
<html><head><meta charset="utf-8"><title>ForgeMesh Studio MCP Tunnel</title>
<style>
  body{margin:0;background:#181818;color:#e6e6e6;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;display:grid;place-items:center;min-height:100vh}
  .card{background:#222;border:1px solid #4a4a4a;border-radius:10px;padding:28px 32px;max-width:540px}
  h1{margin:0 0 10px;font-size:16px;letter-spacing:.08em;text-transform:uppercase}
  p{color:#a8a8a8;font-size:12.5px;line-height:1.6}
  code{background:#151515;border:1px solid #3a3a3a;border-radius:5px;padding:2px 6px;color:#fff}
</style></head>
<body><div class="card">
  <h1>ForgeMesh Studio • Remote MCP Tunnel</h1>
  <p>Connect any MCP client to your Android device using your private token URL:</p>
  <p><code>${url.origin}/&lt;YOUR_TOKEN&gt;</code></p>
  <p>Generate or copy your token inside <b>ForgeMesh Studio → Settings → MCP Tunnel</b>.</p>
</div></body></html>`,
        { status: 200, headers: { "Content-Type": "text/html; charset=utf-8", ...CORS_HEADERS } }
      );
    }

    // Internal Android App Bridge: /bridge/<TOKEN>/poll or /bridge/<TOKEN>/reply
    if (segments[0] === "bridge" && segments.length === 3) {
      const token = segments[1];
      const action = segments[2];
      if (!isValidToken(token)) {
        return jsonResponse({ error: "Invalid token format" }, 401);
      }
      if (action !== "poll" && action !== "reply") {
        return jsonResponse({ error: "Unknown bridge action" }, 404);
      }
      const id = env.MCP_TUNNEL.idFromName(token);
      const stub = env.MCP_TUNNEL.get(id);
      return stub.fetch(
        new Request(`https://tunnel.internal/bridge/${action}`, {
          method: request.method,
          headers: request.headers,
          body: request.method === "POST" ? request.body : undefined,
        })
      );
    }

    // Public MCP Client Endpoint: /<TOKEN>
    if (segments.length === 1) {
      const token = segments[0];
      if (!isValidToken(token)) {
        return jsonResponse(
          rpcError(null, -32000, "Unauthorized: invalid MCP tunnel token"),
          401
        );
      }

      const id = env.MCP_TUNNEL.idFromName(token);
      const stub = env.MCP_TUNNEL.get(id);

      if (request.method === "GET") {
        return stub.fetch(
          new Request(`https://tunnel.internal/status?origin=${encodeURIComponent(url.origin)}&prefix=${encodeURIComponent(token.slice(0, 6))}`, {
            method: "GET",
          })
        );
      }

      if (request.method === "POST") {
        return stub.fetch(
          new Request("https://tunnel.internal/mcp", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: request.body,
          })
        );
      }

      return jsonResponse({ error: "Method not allowed" }, 405);
    }

    return jsonResponse({ error: "Not found" }, 404);
  },
};

/**
 * Durable Object isolating a single token's MCP Tunnel session.
 * Bridges incoming MCP JSON-RPC requests to the connected ForgeMesh Studio Android app.
 */
export class McpTunnelSession {
  constructor(state, env) {
    this.state = state;
    this.env = env;
    this.lastDeviceSeen = 0;
    this.pendingQueue = []; // [{ request_id, payload }]
    this.waiters = new Map(); // request_id -> { resolve, timer }
    this.pollWaiter = null; // { resolve, timer }
  }

  isDeviceOnline() {
    return this.pollWaiter !== null || Date.now() - this.lastDeviceSeen < 35000;
  }

  async fetch(request) {
    const url = new URL(request.url);

    // 1. Status check: GET /<TOKEN>
    if (url.pathname === "/status") {
      const origin = url.searchParams.get("origin") || "";
      const prefix = url.searchParams.get("prefix") || "";
      return jsonResponse({
        ok: true,
        server: SERVER_INFO.name,
        version: SERVER_INFO.version,
        protocol: PROTOCOL_VERSION,
        device_connected: this.isDeviceOnline(),
        last_seen_ms_ago: this.lastDeviceSeen ? Date.now() - this.lastDeviceSeen : null,
        token_prefix: prefix ? `${prefix}...` : null,
        mcp_url_format: `${origin}/<TOKEN>`,
      });
    }

    // 2. Android App Long-Poll: GET /bridge/<TOKEN>/poll
    if (url.pathname === "/bridge/poll") {
      this.lastDeviceSeen = Date.now();

      // If a command is already queued, dispatch immediately
      if (this.pendingQueue.length > 0) {
        const next = this.pendingQueue.shift();
        return jsonResponse({ has_job: true, ...next });
      }

      // Cancel any stale prior poll from the same device
      if (this.pollWaiter) {
        clearTimeout(this.pollWaiter.timer);
        this.pollWaiter.resolve(jsonResponse({ has_job: false, replaced: true }));
        this.pollWaiter = null;
      }

      // Wait up to 22 seconds for an incoming MCP command
      return new Promise((resolve) => {
        const timer = setTimeout(() => {
          this.pollWaiter = null;
          this.lastDeviceSeen = Date.now();
          resolve(jsonResponse({ has_job: false }));
        }, 22000);
        this.pollWaiter = { resolve, timer };
      });
    }

    // 3. Android App Reply: POST /bridge/<TOKEN>/reply
    if (url.pathname === "/bridge/reply") {
      this.lastDeviceSeen = Date.now();
      let body;
      try {
        body = await request.json();
      } catch {
        return jsonResponse({ error: "Invalid JSON" }, 400);
      }
      const { request_id, response } = body || {};
      const waiter = this.waiters.get(request_id);
      if (waiter) {
        clearTimeout(waiter.timer);
        this.waiters.delete(request_id);
        waiter.resolve(jsonResponse(response));
      }
      return jsonResponse({ ok: true });
    }

    // 4. MCP Client JSON-RPC 2.0: POST /<TOKEN>
    if (url.pathname === "/mcp") {
      let rpc;
      try {
        rpc = await request.json();
      } catch {
        return jsonResponse(rpcError(null, -32700, "Parse error: invalid JSON"), 400);
      }

      const id = rpc?.id ?? null;
      const method = rpc?.method || "";

      // Handle protocol handshake & lightweight notifications directly at the edge
      if (method === "initialize") {
        return jsonResponse({
          jsonrpc: "2.0",
          id,
          result: {
            protocolVersion: PROTOCOL_VERSION,
            capabilities: {
              tools: { listChanged: false },
              resources: { subscribe: false, listChanged: false },
            },
            serverInfo: SERVER_INFO,
          },
        });
      }
      if (method === "notifications/initialized" || method === "notifications/cancelled") {
        return new Response(null, { status: 202, headers: CORS_HEADERS });
      }
      if (method === "ping") {
        return jsonResponse({ jsonrpc: "2.0", id, result: {} });
      }

      // Forward tools/list, tools/call, resources/* to the connected ForgeMesh Studio app
      if (!this.isDeviceOnline()) {
        return jsonResponse(
          rpcError(
            id,
            -32001,
            "ForgeMesh Studio device is offline. Open ForgeMesh Studio on Android and enable Settings -> MCP Tunnel."
          ),
          503
        );
      }

      const request_id = crypto.randomUUID();
      const job = { request_id, payload: rpc };

      const responsePromise = new Promise((resolve) => {
        const timer = setTimeout(() => {
          this.waiters.delete(request_id);
          resolve(
            jsonResponse(
              rpcError(id, -32002, "ForgeMesh Studio timed out executing MCP command (25s)"),
              504
            )
          );
        }, 25000);
        this.waiters.set(request_id, { resolve, timer });
      });

      if (this.pollWaiter) {
        const pw = this.pollWaiter;
        this.pollWaiter = null;
        clearTimeout(pw.timer);
        pw.resolve(jsonResponse({ has_job: true, ...job }));
      } else {
        this.pendingQueue.push(job);
      }

      return responsePromise;
    }

    return jsonResponse({ error: "Not found" }, 404);
  }
}
