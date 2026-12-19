# ForgeMesh Studio — Cloudflare Workers Remote MCP Tunnel

Deploy this single-file Cloudflare Worker to control **ForgeMesh Studio** on Android from any MCP-compatible AI client (Claude Desktop, Cursor, Windsurf, Gemini CLI, etc.) over a private token URL:

```text
https://forgemesh-studio.<your-subdomain>.workers.dev/<TOKEN>
```

Works on the **Cloudflare Workers Free Plan** (uses SQLite-backed Durable Objects).

---

## Option A — Deploy via Wrangler CLI (Recommended, 30 seconds)

```bash
cd cloudflare-worker
npx wrangler login
npx wrangler deploy
```

Wrangler prints your live Worker URL (for example `https://forgemesh-studio.workers.dev`).

---

## Option B — Paste Directly in Cloudflare Dashboard

1. Open **Cloudflare Dashboard → Workers & Pages → Create → Create Worker** and name it `forgemesh-studio`.
2. Click **Edit Code**, paste the full contents of `worker.js`, and click **Deploy**.
3. Go to **Settings → Bindings → Add → Durable Object**:
   - Variable name: `MCP_TUNNEL`
   - Class name: `McpTunnelSession`
   - Click **Save and Deploy**.

---

## Connect ForgeMesh Studio Android App

1. Open **ForgeMesh Studio → Settings (⚙) → MCP Tunnel** (or **File → MCP Tunnel**).
2. Set **Worker URL** to your deployed Worker URL (default: `https://forgemesh-studio.workers.dev`).
3. Toggle **Remote MCP Tunnel → ON**.
4. Tap **Copy MCP URL** — this copies `https://forgemesh-studio.workers.dev/<YOUR_TOKEN>`.

---

## Connect Your MCP Client

Add the copied token URL as a Streamable HTTP MCP server:

```json
{
  "mcpServers": {
    "forgemesh-studio": {
      "url": "https://forgemesh-studio.workers.dev/<YOUR_TOKEN>"
    }
  }
}
```

### Exposed MCP Tools
| Tool | Description |
|---|---|
| `get_scene_info` | Scene hierarchy, object transforms/materials, lighting, and GPU backend |
| `add_primitive` | Spawn `cube`, `sphere`, `cylinder`, `cone`, `torus`, `plane`, `icosphere`, `monkey`, `capsule`, `gear` |
| `select_object` | Select an object by numeric ID |
| `delete_object` | Delete the currently selected object |
| `rename_object` | Rename an object by ID |
| `set_transform` | Set position, rotation (deg), and scale of an object |
| `set_material` | Set PBR base color (RGB 0–1), metallic, and roughness |
| `run_action` | Run any ForgeMesh modeling, knife, UV, retopo, sculpt, modifier, or shading action |
| `import_3d_model` | Import `.obj`, `.glb`, `.gltf`, `.fbx`, `.stl`, `.ply`, `.dae`, `.off`, `.usda` from base64 |
| `export_3d_model` | Export current scene to `.obj`, `.glb`, `.fbx`, `.stl`, or `.usda` |
| `set_camera` | Orbit/zoom camera or snap to `front`, `side`, `top`, `iso`, `reset` |
| `render_snapshot` | Render a studio PNG or 4-view sheet and return it as an MCP image |
