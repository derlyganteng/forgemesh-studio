/**
 * ForgeMesh Studio — Remote MCP Tunnel (Cloudflare Worker + Durable Object)
 *
 * Zero-setup MCP Streamable HTTP relay (2025-06-18 / 2025-03-26 / 2024-11-05)
 * modeled on Ro-Studio's remote MCP relay with Durable Object edge bridging.
 *
 * Public MCP Client Endpoints (all equivalent):
 *   POST/GET/DELETE /<TOKEN>
 *   POST/GET/DELETE /mcp/<TOKEN>
 *   POST/GET/DELETE /api/mcp/<TOKEN>
 *
 * ChatGPT Custom GPT Actions (OpenAPI 3.1.0):
 *   GET  /api/gpt/openapi.json  (alias: /openapi.json)
 *   POST /api/gpt/tools         ({ connectCode })
 *   POST /api/gpt/call          ({ connectCode, toolName, arguments })
 *
 * Health & Discovery:
 *   GET  /
 *   GET  /api/health
 *   GET  /.well-known/oauth-protected-resource*   (404: direct token auth, no OAuth login required)
 *   GET  /.well-known/oauth-authorization-server  (404: direct token auth, no OAuth login required)
 *
 * Internal Android App Bridge:
 *   POST   /bridge/<TOKEN>/register    -> Device registers live tool catalog
 *   GET    /bridge/<TOKEN>/poll        -> Device long-poll for incoming MCP commands
 *   POST   /bridge/<TOKEN>/reply       -> Device posts JSON-RPC response back to client
 *   DELETE /bridge/<TOKEN>/disconnect  -> Device marks itself offline cleanly
 */

const PROTOCOL_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_PROTOCOL_VERSION = PROTOCOL_VERSIONS[0];
const SERVER_INFO = {
  name: "forgemesh-studio-mcp",
  title: "ForgeMesh Studio",
  version: "4.5.0",
};

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
  "Access-Control-Allow-Headers":
    "Content-Type, Authorization, Mcp-Session-Id, Last-Event-ID, MCP-Protocol-Version, Accept",
  "Access-Control-Expose-Headers": "Mcp-Session-Id, MCP-Protocol-Version",
};

const DEFAULT_OFFLINE_TOOLS = [
  { name: "get_scene_info", description: "Get complete 3D scene hierarchy, lighting, timeline, rig, and GPU backend.", inputSchema: { type: "object", properties: {} } },
  { name: "screenshot", description: "Render a real PNG screenshot of the live 3D scene (mode: quad 4-view sheet or single active camera, optional auto_frame).", inputSchema: { type: "object", properties: { mode: { type: "string" }, camera_preset: { type: "string" }, yaw: { type: "number" }, pitch: { type: "number" }, zoom: { type: "number" }, auto_frame: { type: "boolean" }, frame_id: { type: "integer" } } } },
  { name: "inspect_bounds", description: "Get exact world-space AABB (min, max, center, size), parent/children IDs, mesh stats, and UV resolution for one object or the entire scene.", inputSchema: { type: "object", properties: { id: { type: "integer" } } } },
  { name: "frame_scene", description: "Auto-fit camera target and distance to cleanly frame an object or the entire visible scene.", inputSchema: { type: "object", properties: { id: { type: "integer" }, yaw_deg: { type: "number" }, pitch_deg: { type: "number" }, padding: { type: "number" } } } },
  { name: "get_rig_info", description: "Get current armature/bone hierarchy, poses, and tails.", inputSchema: { type: "object", properties: {} } },
  { name: "get_timeline_info", description: "Get current animation frame, FPS, keyframes, and camera track.", inputSchema: { type: "object", properties: {} } },
  { name: "get_session_info", description: "Get ForgeMesh Studio version, active MCP clients, and tunnel URLs.", inputSchema: { type: "object", properties: {} } },
  { name: "add_primitive", description: "Spawn a native 3D primitive with optional inline name, transform, PBR material, and smooth shading.", inputSchema: { type: "object", properties: { type: { type: "string" }, name: { type: "string" }, px: { type: "number" }, py: { type: "number" }, pz: { type: "number" }, rx: { type: "number" }, ry: { type: "number" }, rz: { type: "number" }, sx: { type: "number" }, sy: { type: "number" }, sz: { type: "number" }, r: { type: "number" }, g: { type: "number" }, b: { type: "number" }, metallic: { type: "number" }, roughness: { type: "number" }, smooth: { type: "boolean" } } } },
  { name: "create_loft", description: "Natively loft a closed manifold 3D mesh in pure Rust from cross-section rings with inline PBR material.", inputSchema: { type: "object", properties: { name: { type: "string" }, rings: { type: "array" }, cap_start: { type: "boolean" }, cap_end: { type: "boolean" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "create_mesh", description: "Natively construct a custom 3D mesh directly in Rust (zero OBJ overhead) from vertices and 0-based faces.", inputSchema: { type: "object", properties: { name: { type: "string" }, vertices: { type: "array" }, faces: { type: "array" }, position: { type: "array" }, rotation: { type: "array" }, scale: { type: "array" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "create_lathe", description: "Revolve a 2D [radius, y] profile around Y in pure Rust (vases, barrels, columns, helmets, wheels, pommels) in ~30 tokens.", inputSchema: { type: "object", properties: { name: { type: "string" }, profile: { type: "array" }, segments: { type: "integer" }, arc_deg: { type: "number" }, cap_ends: { type: "boolean" }, position: { type: "array" }, rotation: { type: "array" }, scale: { type: "array" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "create_sweep", description: "Sweep a 2D profile or circle along a 3D path with Catmull-Rom smoothing, per-point scales, and twist (curved blades, horns, pipes, cables, handles).", inputSchema: { type: "object", properties: { name: { type: "string" }, path: { type: "array" }, profile: { type: "array" }, radius: { type: "number" }, profile_segments: { type: "integer" }, smooth_subdivs: { type: "integer" }, scales: { type: "array" }, twists_deg: { type: "array" }, closed_path: { type: "boolean" }, cap_ends: { type: "boolean" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "create_extrude_2d", description: "Extrude any 2D [x,z] polygon along Y with optional multi-segment chamfer/bevel (guards, shields, plates, emblems).", inputSchema: { type: "object", properties: { name: { type: "string" }, polygon: { type: "array" }, depth: { type: "number" }, bevel_size: { type: "number" }, bevel_segments: { type: "integer" }, position: { type: "array" }, rotation: { type: "array" }, scale: { type: "array" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "create_sdf_sculpt", description: "Build smooth organic shapes, creatures, or metaballs via Surface Nets SDF extraction from analytical primitives with smooth blending.", inputSchema: { type: "object", properties: { name: { type: "string" }, primitives: { type: "array" }, resolution: { type: "integer" }, smooth_iters: { type: "integer" }, parent_id: { type: "integer" }, position: { type: "array" }, rotation: { type: "array" }, scale: { type: "array" }, color: { type: "array" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "boolean_op", description: "Smooth watertight Surface Nets SDF Boolean (union, subtract, intersect) between any two objects by ID with optional smooth_k fillet.", inputSchema: { type: "object", properties: { target_id: { type: "integer" }, cutter_id: { type: "integer" }, op: { type: "string" }, resolution: { type: "integer" }, smooth_k: { type: "number" }, keep_cutter: { type: "boolean" }, name: { type: "string" } } } },
  { name: "set_parent", description: "Attach an object as a child of another object (cycle-safe parent-child hierarchy), or pass parent_id=0 to unparent.", inputSchema: { type: "object", properties: { id: { type: "integer" }, parent_id: { type: "integer" } } } },
  { name: "add_camera", description: "Spawn a movable, animatable Camera object in the scene (active Camera drives render POV).", inputSchema: { type: "object", properties: { name: { type: "string" }, position: { type: "array" }, rotation: { type: "array" }, look_at: { type: "array" }, fov_deg: { type: "number" }, set_active: { type: "boolean" }, parent_id: { type: "integer" } } } },
  { name: "add_light", description: "Spawn a movable, animatable Light object (sun, point, spot, area) that dynamically lights the scene.", inputSchema: { type: "object", properties: { name: { type: "string" }, kind: { type: "string" }, position: { type: "array" }, rotation: { type: "array" }, look_at: { type: "array" }, color: { type: "array" }, intensity: { type: "number" }, parent_id: { type: "integer" } } } },
  { name: "set_camera_pov", description: "Toggle Camera POV viewport mode (Numpad 0), switch active camera_id, or align camera to view.", inputSchema: { type: "object", properties: { enabled: { type: "boolean" }, camera_id: { type: "integer" }, align_to_view: { type: "boolean" } } } },
  { name: "set_texture_image", description: "Apply a custom 2D RGB image texture (base64 RGB8, up to 512x512) onto an object's UV map, or clear it.", inputSchema: { type: "object", properties: { id: { type: "integer" }, width: { type: "integer" }, height: { type: "integer" }, rgb_b64: { type: "string" }, clear: { type: "boolean" } } } },
  { name: "modifier_stack", description: "Non-destructive Blender Modifier Stack: add, apply, remove, toggle, clear, or list (mirror, subsurf, solidify, bevel, array_linear, array_radial, twist, taper, bend).", inputSchema: { type: "object", properties: { id: { type: "integer" }, action: { type: "string" }, kind: { type: "string" }, axis: { type: "string" }, levels: { type: "integer" }, thickness: { type: "number" }, amount: { type: "number" }, count: { type: "integer" }, step: { type: "number" }, radius: { type: "number" }, angle: { type: "number" }, factor: { type: "number" }, index: { type: "integer" } } } },
  { name: "edit_elements", description: "Blender bmesh-style exact topology editing: select faces by indices/direction/box + extrude, inset, bevel, transform, delete, deform, merge_with, or duplicate.", inputSchema: { type: "object", properties: { id: { type: "integer" }, select_by: { type: "string" }, face_indices: { type: "array" }, normal: { type: "array" }, box_min: { type: "array" }, box_max: { type: "array" }, op: { type: "string" }, distance: { type: "number" }, ratio: { type: "number" }, amount: { type: "number" }, delta: { type: "array" }, scale_xyz: { type: "array" }, rot_deg: { type: "array" }, other_id: { type: "integer" }, name: { type: "string" } } } },
  { name: "sculpt_dab", description: "Direct 3D world-space sculpt brush dab (clay, grab, inflate, crease, smooth, flatten) with optional X symmetry.", inputSchema: { type: "object", properties: { id: { type: "integer" }, kind: { type: "string" }, center: { type: "array" }, delta: { type: "array" }, radius: { type: "number" }, strength: { type: "number" }, sym_x: { type: "boolean" } } } },
  { name: "paint_uv", description: "Paint or procedurally texture an object's 2D UV TextureCanvas up to 512x512 (resize, circle, line, rect, gradient, noise, checker, fill).", inputSchema: { type: "object", properties: { id: { type: "integer" }, op: { type: "string" }, resolution: { type: "integer" }, width: { type: "integer" }, height: { type: "integer" }, uv: { type: "array" }, uv0: { type: "array" }, uv1: { type: "array" }, uv_min: { type: "array" }, uv_max: { type: "array" }, radius: { type: "number" }, color: { type: "array" }, color_b: { type: "array" }, vertical: { type: "boolean" }, scale: { type: "number" }, cells: { type: "integer" }, opacity: { type: "number" } } } },
  { name: "voxel_ops", description: "Build LEGO/stud voxel structures directly on the 3D voxel grid (add, remove, fill_box, clear, rebuild).", inputSchema: { type: "object", properties: { op: { type: "string" }, pos: { type: "array" }, min: { type: "array" }, max: { type: "array" }, color: { type: "array" }, stud: { type: "boolean" }, name: { type: "string" } } } },
  { name: "edit_object", description: "Select, transform, set PBR material/shader, rename, duplicate, delete, join_all, drop_to_floor, clear_scene, or change shading.", inputSchema: { type: "object", properties: { operation: { type: "string" }, id: { type: "integer" }, name: { type: "string" }, px: { type: "number" }, py: { type: "number" }, pz: { type: "number" }, rx: { type: "number" }, ry: { type: "number" }, rz: { type: "number" }, sx: { type: "number" }, sy: { type: "number" }, sz: { type: "number" }, r: { type: "number" }, g: { type: "number" }, b: { type: "number" }, metallic: { type: "number" }, roughness: { type: "number" }, shader: { type: "string" }, smooth: { type: "boolean" } } } },
  { name: "mesh_edit", description: "Run poly-modeling, deform, modifier stack, retopology, shape key, or CAD boolean operations.", inputSchema: { type: "object", properties: { id: { type: "integer" }, operation: { type: "string" }, repeat: { type: "integer" } } } },
  { name: "set_mode", description: "Switch studio workspace mode, sub-selection, viewport shading, active tool, or X symmetry.", inputSchema: { type: "object", properties: { mode: { type: "string" }, sub_select: { type: "string" }, shading: { type: "string" }, tool: { type: "string" }, toggle_symmetry_x: { type: "boolean" } } } },
  { name: "viewport_stroke", description: "Simulate a human finger/stylus stroke on the 3D viewport for sculpting, knife cuts, vertex painting, or voxels.", inputSchema: { type: "object", properties: { mode: { type: "string" }, tool: { type: "string" }, points: { type: "array" }, confirm_knife: { type: "boolean" } } } },
  { name: "set_camera", description: "Jump to a camera preset, orbit/pan/zoom, or set exact yaw_deg/pitch_deg/distance/target/fov_deg.", inputSchema: { type: "object", properties: { preset: { type: "string" }, yaw: { type: "number" }, pitch: { type: "number" }, zoom: { type: "number" }, pan_x: { type: "number" }, pan_y: { type: "number" }, yaw_deg: { type: "number" }, pitch_deg: { type: "number" }, distance: { type: "number" }, target: { type: "array" }, fov_deg: { type: "number" } } } },
  { name: "uv_edit", description: "Unwrap, pack, flip, rotate, or transform UVs.", inputSchema: { type: "object", properties: { id: { type: "integer" }, operation: { type: "string" }, du: { type: "number" }, dv: { type: "number" }, rot_deg: { type: "number" }, scale: { type: "number" } } } },
  { name: "rig_control", description: "Build, bind, pose, and control armatures, humanoid rigs, bones, and 2-bone IK.", inputSchema: { type: "object", properties: { id: { type: "integer" }, operation: { type: "string" }, bone_index: { type: "integer" }, rx: { type: "number" }, ry: { type: "number" }, rz: { type: "number" }, tx: { type: "number" }, ty: { type: "number" }, tz: { type: "number" } } } },
  { name: "animate_control", description: "Control timeline frame, keyframes, playback, easing, onion skin, camera track, and animation presets.", inputSchema: { type: "object", properties: { id: { type: "integer" }, frame: { type: "number" }, operation: { type: "string" } } } },
  { name: "lighting_control", description: "Control HDRI environments, exposure/IBL/AO, add lights, and adjust individual lights.", inputSchema: { type: "object", properties: { operation: { type: "string" }, light_id: { type: "integer" }, delta: { type: "number" } } } },
  { name: "history", description: "Undo or redo scene edits.", inputSchema: { type: "object", properties: { operation: { type: "string" }, steps: { type: "integer" } } } },
  { name: "import_3d_model", description: "Import a 3D model (.obj, .glb, .gltf, .fbx, .stl, .ply, .dae, .off, .usda) from base64.", inputSchema: { type: "object", properties: { filename: { type: "string" }, base64_data: { type: "string" }, auto_fit: { type: "boolean" } } } },
  { name: "export_3d_model", description: "Export the current 3D scene to obj, glb, fbx, stl, or usda.", inputSchema: { type: "object", properties: { format: { type: "string" } } } },
  { name: "run_action", description: "Execute any raw ForgeMesh Studio action ID directly.", inputSchema: { type: "object", properties: { action: { type: "string" } } } },
  { name: "batch_execute", description: "Execute up to 40 MCP tool steps in one round-trip with optional step_delay_ms and final 'quad' or 'single' PNG screenshot.", inputSchema: { type: "object", properties: { steps: { type: "array" }, screenshot: { type: "string" }, step_delay_ms: { type: "integer" } } } },
];

function isValidToken(token) {
  return typeof token === "string" && /^[A-Za-z0-9_-]{12,128}$/.test(token);
}

function negotiateProtocol(requested) {
  if (typeof requested === "string" && PROTOCOL_VERSIONS.includes(requested)) {
    return requested;
  }
  return DEFAULT_PROTOCOL_VERSION;
}

function jsonResponse(body, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      ...CORS_HEADERS,
      ...extraHeaders,
    },
  });
}

function rpcOk(id, result) {
  return { jsonrpc: "2.0", id: id ?? null, result };
}

function rpcError(id, code, message, data = undefined) {
  const err = { code, message };
  if (data !== undefined) err.data = data;
  return { jsonrpc: "2.0", id: id ?? null, error: err };
}

function extractMcpToken(segments) {
  if (segments.length === 1) {
    return segments[0];
  }
  if (segments.length === 2 && segments[0] === "mcp") {
    return segments[1];
  }
  if (segments.length === 3 && segments[0] === "api" && segments[1] === "mcp") {
    return segments[2];
  }
  return null;
}

function buildOpenApiSchema(origin) {
  return {
    openapi: "3.1.0",
    info: {
      title: "ForgeMesh Studio Remote MCP Bridge",
      version: SERVER_INFO.version,
      description:
        "Control ForgeMesh Studio 3D scenes on Android remotely from ChatGPT Custom GPT Actions using your Connect Code (MCP token).",
    },
    servers: [{ url: origin }],
    paths: {
      "/api/gpt/tools": {
        post: {
          operationId: "listTools",
          summary: "List all available ForgeMesh Studio 3D tools for a connected device.",
          requestBody: {
            required: true,
            content: {
              "application/json": {
                schema: {
                  type: "object",
                  required: ["connectCode"],
                  properties: {
                    connectCode: {
                      type: "string",
                      description: "Your ForgeMesh Studio MCP token from Settings -> MCP Tunnel.",
                    },
                  },
                },
              },
            },
          },
          responses: {
            "200": {
              description: "Tool list returned successfully.",
              content: { "application/json": { schema: { type: "object" } } },
            },
          },
        },
      },
      "/api/gpt/call": {
        post: {
          operationId: "callTool",
          summary: "Execute a ForgeMesh Studio 3D MCP tool on the connected Android device.",
          requestBody: {
            required: true,
            content: {
              "application/json": {
                schema: {
                  type: "object",
                  required: ["connectCode", "toolName"],
                  properties: {
                    connectCode: {
                      type: "string",
                      description: "Your ForgeMesh Studio MCP token from Settings -> MCP Tunnel.",
                    },
                    toolName: {
                      type: "string",
                      description: "Exact tool name from listTools (e.g. get_scene_info, add_primitive, set_material).",
                    },
                    arguments: {
                      type: "object",
                      description: "JSON arguments matching the tool's inputSchema.",
                      additionalProperties: true,
                    },
                  },
                },
              },
            },
          },
          responses: {
            "200": {
              description: "Tool execution result.",
              content: { "application/json": { schema: { type: "object" } } },
            },
          },
        },
      },
    },
  };
}

function summarizeToolResult(rpcResponse) {
  if (!rpcResponse) return { ok: false, error: "Empty response from ForgeMesh Studio" };
  if (rpcResponse.error) {
    return {
      ok: false,
      error: rpcResponse.error.message || "MCP RPC error",
      code: rpcResponse.error.code,
    };
  }
  const result = rpcResponse.result || {};
  const content = Array.isArray(result.content) ? result.content : [];
  const textParts = content
    .filter((c) => c && c.type === "text" && typeof c.text === "string")
    .map((c) => c.text);
  const hasImage = content.some((c) => c && c.type === "image");
  return {
    ok: !result.isError,
    isError: Boolean(result.isError),
    text: textParts.join("\n"),
    hasImage,
    content,
  };
}

export default {
  async fetch(request, env) {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }

    const url = new URL(request.url);
    const pathname = url.pathname;
    const segments = pathname.split("/").filter(Boolean);

    // 1. Root landing page
    if (segments.length === 0) {
      return new Response(
        `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>ForgeMesh Studio MCP Relay</title>
<style>
  body{margin:0;background:#141414;color:#e6e6e6;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;display:grid;place-items:center;min-height:100vh;padding:16px}
  .card{background:#1e1e1e;border:1px solid #3f3f3f;border-radius:10px;padding:28px 32px;max-width:560px;width:100%}
  .pill{display:inline-block;padding:3px 9px;border-radius:999px;font-size:11px;background:#2a2a2a;border:1px solid #555;color:#f0f0f0;margin-bottom:12px}
  h1{margin:0 0 10px;font-size:16px;letter-spacing:.08em;text-transform:uppercase}
  p{color:#a8a8a8;font-size:12.5px;line-height:1.6;margin:8px 0}
  code{background:#111;border:1px solid #383838;border-radius:5px;padding:2px 6px;color:#fff;word-break:break-all}
</style></head>
<body><div class="card">
  <span class="pill">ONLINE • MCP ${DEFAULT_PROTOCOL_VERSION}</span>
  <h1>ForgeMesh Studio • Remote MCP Relay</h1>
  <p>Connect Claude, Gemini CLI, Cursor, Windsurf, or any Streamable HTTP MCP client directly using your built-in private token URL:</p>
  <p><code>${url.origin}/&lt;YOUR_TOKEN&gt;</code></p>
  <p>Also supported: <code>${url.origin}/api/mcp/&lt;YOUR_TOKEN&gt;</code> and ChatGPT Custom GPT Actions at <code>${url.origin}/api/gpt/openapi.json</code>.</p>
  <p>Open <b>ForgeMesh Studio → Settings → MCP Tunnel</b> on Android to copy your token URL.</p>
</div></body></html>`,
        { status: 200, headers: { "Content-Type": "text/html; charset=utf-8", ...CORS_HEADERS } }
      );
    }

    // 2. OAuth discovery routes -> explicit 404 so MCP clients skip OAuth login and use token-in-URL
    if (
      pathname === "/.well-known/oauth-authorization-server" ||
      pathname.startsWith("/.well-known/oauth-protected-resource")
    ) {
      return jsonResponse(
        {
          error: "not_found",
          message: "OAuth is not required; authenticate directly with your ForgeMesh token URL.",
        },
        404
      );
    }

    // 3. Health endpoint
    if (pathname === "/api/health" || pathname === "/health") {
      return jsonResponse({
        ok: true,
        service: SERVER_INFO.name,
        version: SERVER_INFO.version,
        runtime: "cloudflare-workers",
        transport: "durable-object-streamable-http",
        protocolVersions: PROTOCOL_VERSIONS,
        timestamp: new Date().toISOString(),
      });
    }

    // 4. ChatGPT Custom GPT OpenAPI schema
    if (pathname === "/api/gpt/openapi.json" || pathname === "/openapi.json") {
      return jsonResponse(buildOpenApiSchema(url.origin));
    }

    // 5. ChatGPT Custom GPT REST-to-MCP endpoints
    if (
      (pathname === "/api/gpt/tools" || pathname === "/api/gpt/call") &&
      request.method === "POST"
    ) {
      let body;
      try {
        body = await request.json();
      } catch {
        return jsonResponse({ ok: false, error: "Invalid JSON body" }, 400);
      }
      const connectCode = String(body?.connectCode || body?.token || "").trim();
      if (!isValidToken(connectCode)) {
        return jsonResponse(
          { ok: false, error: "Missing or invalid connectCode (ForgeMesh MCP token)." },
          401
        );
      }

      const id = env.MCP_TUNNEL.idFromName(connectCode);
      const stub = env.MCP_TUNNEL.get(id);

      const rpcPayload =
        pathname === "/api/gpt/tools"
          ? { jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }
          : {
              jsonrpc: "2.0",
              id: 1,
              method: "tools/call",
              params: {
                name: String(body?.toolName || body?.name || ""),
                arguments:
                  body?.arguments && typeof body.arguments === "object" ? body.arguments : {},
              },
            };

      const doResp = await stub.fetch(
        new Request("https://tunnel.internal/mcp", {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "MCP-Protocol-Version": DEFAULT_PROTOCOL_VERSION,
            "X-ForgeMesh-Client": "chatgpt-action",
          },
          body: JSON.stringify(rpcPayload),
        })
      );

      let rpcJson;
      try {
        rpcJson = await doResp.json();
      } catch {
        return jsonResponse({ ok: false, error: "Invalid MCP response" }, 502);
      }

      if (pathname === "/api/gpt/tools") {
        const tools = rpcJson?.result?.tools || [];
        return jsonResponse({
          ok: true,
          count: tools.length,
          tools,
        });
      }
      return jsonResponse(summarizeToolResult(rpcJson));
    }

    // 6. Internal Android App Bridge: /bridge/<TOKEN>/(register|poll|reply|disconnect)
    if (segments[0] === "bridge" && segments.length === 3) {
      const token = segments[1];
      const action = segments[2];
      if (!isValidToken(token)) {
        return jsonResponse({ error: "Invalid token format" }, 401);
      }
      if (
        action !== "register" &&
        action !== "poll" &&
        action !== "reply" &&
        action !== "disconnect"
      ) {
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

    // 7. Public MCP Client Endpoints: /<TOKEN>, /mcp/<TOKEN>, /api/mcp/<TOKEN>
    const token = extractMcpToken(segments);
    if (token !== null) {
      if (!isValidToken(token)) {
        return jsonResponse(
          rpcError(null, -32000, "Unauthorized: invalid MCP tunnel token"),
          401
        );
      }

      const id = env.MCP_TUNNEL.idFromName(token);
      const stub = env.MCP_TUNNEL.get(id);

      if (request.method === "GET") {
        // Spec-compliant 405 if an MCP client probes GET for SSE stream
        const accept = (request.headers.get("accept") || "").toLowerCase();
        if (accept.includes("text/event-stream")) {
          return new Response(null, {
            status: 405,
            headers: { Allow: "POST, DELETE, OPTIONS", ...CORS_HEADERS },
          });
        }
        return stub.fetch(
          new Request(
            `https://tunnel.internal/status?origin=${encodeURIComponent(
              url.origin
            )}&prefix=${encodeURIComponent(token.slice(0, 6))}`,
            { method: "GET" }
          )
        );
      }

      if (request.method === "DELETE") {
        return stub.fetch(
          new Request("https://tunnel.internal/mcp", {
            method: "DELETE",
            headers: request.headers,
          })
        );
      }

      if (request.method === "POST") {
        return stub.fetch(
          new Request("https://tunnel.internal/mcp", {
            method: "POST",
            headers: request.headers,
            body: request.body,
          })
        );
      }

      return jsonResponse({ error: "Method not allowed" }, 405, {
        Allow: "GET, POST, DELETE, OPTIONS",
      });
    }

    return jsonResponse({ error: "Not found" }, 404);
  },
};

/**
 * Durable Object isolating a single token's MCP Tunnel session.
 * Bridges incoming MCP Streamable HTTP JSON-RPC requests to the connected
 * ForgeMesh Studio Android app, with Ro-Studio-style offline MCP fallback.
 */
export class McpTunnelSession {
  constructor(state, env) {
    this.state = state;
    this.env = env;
    this.lastDeviceSeen = 0;
    this.deviceDisconnected = false;
    this.cachedTools = null;
    this.deviceVersion = SERVER_INFO.version;
    this.sessions = new Map(); // sessionId -> { clientName, lastSeen }
    this.pendingQueue = []; // [{ request_id, payload }]
    this.waiters = new Map(); // request_id -> { resolve, timer, protoVersion, sessionId }
    this.pollWaiter = null; // { resolve, timer }
  }

  isDeviceOnline() {
    if (this.deviceDisconnected) return false;
    return this.pollWaiter !== null || Date.now() - this.lastDeviceSeen < 35000;
  }

  pruneSessions() {
    const cutoff = Date.now() - 10 * 60 * 1000;
    for (const [sid, info] of this.sessions.entries()) {
      if (info.lastSeen < cutoff) this.sessions.delete(sid);
    }
  }

  getToolsCatalog() {
    if (Array.isArray(this.cachedTools) && this.cachedTools.length > 0) {
      return this.cachedTools;
    }
    return DEFAULT_OFFLINE_TOOLS;
  }

  async fetch(request) {
    const url = new URL(request.url);

    // 1. Status check: GET /<TOKEN>
    if (url.pathname === "/status") {
      this.pruneSessions();
      const origin = url.searchParams.get("origin") || "";
      const prefix = url.searchParams.get("prefix") || "";
      return jsonResponse({
        ok: true,
        server: SERVER_INFO.name,
        version: this.deviceVersion,
        protocol: DEFAULT_PROTOCOL_VERSION,
        protocolVersions: PROTOCOL_VERSIONS,
        device_connected: this.isDeviceOnline(),
        active_sessions: this.sessions.size,
        last_seen_ms_ago: this.lastDeviceSeen ? Date.now() - this.lastDeviceSeen : null,
        token_prefix: prefix ? `${prefix}...` : null,
        endpoints: {
          mcp_short: `${origin}/<TOKEN>`,
          mcp_api: `${origin}/api/mcp/<TOKEN>`,
          gpt_openapi: `${origin}/api/gpt/openapi.json`,
        },
      });
    }

    // 2. Device Register: POST /bridge/<TOKEN>/register
    if (url.pathname === "/bridge/register") {
      this.deviceDisconnected = false;
      this.lastDeviceSeen = Date.now();
      try {
        const body = await request.json();
        if (Array.isArray(body?.tools) && body.tools.length > 0) {
          this.cachedTools = body.tools;
        }
        if (typeof body?.version === "string" && body.version.trim()) {
          this.deviceVersion = body.version.trim();
        }
      } catch {
        // Ignore malformed register payload
      }
      return jsonResponse({ ok: true, cached_tools: this.getToolsCatalog().length });
    }

    // 3. Device Disconnect: DELETE/POST /bridge/<TOKEN>/disconnect
    if (url.pathname === "/bridge/disconnect") {
      this.deviceDisconnected = true;
      if (this.pollWaiter) {
        clearTimeout(this.pollWaiter.timer);
        this.pollWaiter.resolve(jsonResponse({ has_job: false, disconnected: true }));
        this.pollWaiter = null;
      }
      // Fail any in-flight MCP calls cleanly with an offline MCP tool result
      for (const [reqId, waiter] of this.waiters.entries()) {
        clearTimeout(waiter.timer);
        waiter.resolve(
          jsonResponse(
            rpcOk(waiter.rpcId, {
              content: [
                {
                  type: "text",
                  text: "ForgeMesh Studio disconnected while running this command. Re-open ForgeMesh Studio and retry.",
                },
              ],
              isError: true,
            }),
            200,
            { "MCP-Protocol-Version": waiter.protoVersion || DEFAULT_PROTOCOL_VERSION }
          )
        );
        this.waiters.delete(reqId);
      }
      this.pendingQueue = [];
      return jsonResponse({ ok: true, disconnected: true });
    }

    // 4. Android App Long-Poll: GET /bridge/<TOKEN>/poll
    if (url.pathname === "/bridge/poll") {
      this.deviceDisconnected = false;
      this.lastDeviceSeen = Date.now();

      if (this.pendingQueue.length > 0) {
        const next = this.pendingQueue.shift();
        return jsonResponse({ has_job: true, ...next });
      }

      if (this.pollWaiter) {
        clearTimeout(this.pollWaiter.timer);
        this.pollWaiter.resolve(jsonResponse({ has_job: false, replaced: true }));
        this.pollWaiter = null;
      }

      return new Promise((resolve) => {
        const timer = setTimeout(() => {
          this.pollWaiter = null;
          this.lastDeviceSeen = Date.now();
          resolve(jsonResponse({ has_job: false }));
        }, 22000);
        this.pollWaiter = { resolve, timer };
      });
    }

    // 5. Android App Reply: POST /bridge/<TOKEN>/reply
    if (url.pathname === "/bridge/reply") {
      this.deviceDisconnected = false;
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
        // Cache live tools/list if returned
        if (Array.isArray(response?.result?.tools) && response.result.tools.length > 0) {
          this.cachedTools = response.result.tools;
        }
        const headers = {
          "MCP-Protocol-Version": waiter.protoVersion || DEFAULT_PROTOCOL_VERSION,
        };
        if (waiter.sessionId) headers["Mcp-Session-Id"] = waiter.sessionId;
        waiter.resolve(jsonResponse(response, 200, headers));
      }
      return jsonResponse({ ok: true });
    }

    // 6. MCP Streamable HTTP: DELETE /mcp
    if (url.pathname === "/mcp" && request.method === "DELETE") {
      const sid = request.headers.get("mcp-session-id");
      if (sid) this.sessions.delete(sid);
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }

    // 7. MCP Streamable HTTP: POST /mcp
    if (url.pathname === "/mcp" && request.method === "POST") {
      let rpc;
      try {
        rpc = await request.json();
      } catch {
        return jsonResponse(rpcError(null, -32700, "Parse error: invalid JSON"), 400);
      }

      const id = rpc?.id;
      const method = typeof rpc?.method === "string" ? rpc.method : "";
      const params = rpc?.params && typeof rpc.params === "object" ? rpc.params : {};
      const reqProto = request.headers.get("mcp-protocol-version");
      const reqSession = request.headers.get("mcp-session-id");

      if (reqSession && this.sessions.has(reqSession)) {
        this.sessions.get(reqSession).lastSeen = Date.now();
      }

      // JSON-RPC notifications (no id, or notifications/*) always return 202 Accepted
      if (id === undefined || method.startsWith("notifications/")) {
        return new Response(null, {
          status: 202,
          headers: {
            ...CORS_HEADERS,
            "MCP-Protocol-Version": negotiateProtocol(reqProto),
          },
        });
      }

      // Edge-handled initialize (works online AND offline, Ro-Studio style)
      if (method === "initialize") {
        const negotiated = negotiateProtocol(params.protocolVersion || reqProto);
        const clientName =
          params?.clientInfo?.name
            ? params?.clientInfo?.version
              ? `${params.clientInfo.name} ${params.clientInfo.version}`
              : String(params.clientInfo.name)
            : request.headers.get("x-forgemesh-client") || "mcp-client";
        const online = this.isDeviceOnline();
        const sessionId = `${online ? "fm" : "offline"}-${crypto.randomUUID().slice(0, 12)}`;
        this.sessions.set(sessionId, { clientName, lastSeen: Date.now() });

        const instructions = online
          ? "Connected live to ForgeMesh Studio v4.0 on Android — a Blender-level pure-Rust 3D modeling, procedural CAD, modifier stack, CSG boolean, bmesh topology, sculpting, UV, rigging, animation, and PBR studio. Use `create_lathe`, `create_sweep` (Catmull-Rom + twist + scale), `create_extrude_2d` (with bevel), `create_loft`, `create_mesh`, `boolean_op`, `modifier_stack`, `edit_elements`, `sculpt_dab`, `paint_uv`, and `voxel_ops` inside `batch_execute` (with `screenshot: \"quad\"`) to build and visually verify complex 3D assets in minimal tokens."
          : "ForgeMesh Studio on Android is currently offline. Open ForgeMesh Studio and turn ON Settings -> MCP Tunnel so tool calls can reach your 3D scene.";

        return jsonResponse(
          rpcOk(id, {
            protocolVersion: negotiated,
            capabilities: {
              tools: { listChanged: false },
              resources: { subscribe: false, listChanged: false },
              prompts: { listChanged: false },
            },
            serverInfo: { ...SERVER_INFO, version: this.deviceVersion },
            instructions,
          }),
          200,
          {
            "Mcp-Session-Id": sessionId,
            "MCP-Protocol-Version": negotiated,
          }
        );
      }

      const protoHeader = negotiateProtocol(reqProto);
      const baseHeaders = { "MCP-Protocol-Version": protoHeader };
      if (reqSession) baseHeaders["Mcp-Session-Id"] = reqSession;

      if (method === "ping") {
        return jsonResponse(rpcOk(id, {}), 200, baseHeaders);
      }
      if (method === "prompts/list") {
        return jsonResponse(rpcOk(id, { prompts: [] }), 200, baseHeaders);
      }

      // Offline MCP Fallback (never hard-crashes Claude/Cursor/Gemini when phone is closed)
      if (!this.isDeviceOnline()) {
        if (method === "tools/list") {
          return jsonResponse(rpcOk(id, { tools: this.getToolsCatalog() }), 200, baseHeaders);
        }
        if (method === "resources/list") {
          return jsonResponse(
            rpcOk(id, {
              resources: [
                {
                  uri: "forgemesh://scene/hierarchy",
                  name: "Current 3D Scene Hierarchy (device offline)",
                  mimeType: "application/json",
                },
              ],
            }),
            200,
            baseHeaders
          );
        }
        if (method === "tools/call") {
          return jsonResponse(
            rpcOk(id, {
              content: [
                {
                  type: "text",
                  text: "ForgeMesh Studio is currently offline. Open ForgeMesh Studio on Android and make sure Settings -> MCP Tunnel is enabled, then try again.",
                },
              ],
              isError: true,
            }),
            200,
            baseHeaders
          );
        }
        return jsonResponse(
          rpcError(
            id,
            -32001,
            "ForgeMesh Studio device is offline. Open ForgeMesh Studio on Android and enable Settings -> MCP Tunnel."
          ),
          503,
          baseHeaders
        );
      }

      // Forward live MCP request to the connected Android device
      const request_id = crypto.randomUUID();
      const clientLabel =
        (reqSession && this.sessions.get(reqSession)?.clientName) ||
        request.headers.get("x-forgemesh-client") ||
        "mcp-client";
      const job = { request_id, client: clientLabel, payload: rpc };

      const responsePromise = new Promise((resolve) => {
        const timer = setTimeout(() => {
          this.waiters.delete(request_id);
          resolve(
            jsonResponse(
              rpcOk(id, {
                content: [
                  {
                    type: "text",
                    text: "ForgeMesh Studio timed out executing the MCP command (50s). Make sure the app is in the foreground and retry.",
                  },
                ],
                isError: true,
              }),
              200,
              baseHeaders
            )
          );
        }, 50000);
        this.waiters.set(request_id, {
          resolve,
          timer,
          rpcId: id,
          protoVersion: protoHeader,
          sessionId: reqSession,
        });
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
