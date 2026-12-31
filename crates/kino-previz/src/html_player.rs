use crate::manifest::PrevizManifest;

/// Generate a self-contained, zero-dependency interactive HTML5 Canvas 3D Previz Player.
///
/// Renders a real-time 3D perspective wireframe stage with focal-length projection,
/// animated camera rig trajectories (`Crane_Slow`, `Dolly_In`, `Shoulder_Sway`, etc.),
/// live aspect-ratio switcher (`2.39:1` / `16:9` / `9:16`), rule-of-thirds & mobile
/// caption safe-zone overlays, timeline scrubbing, and DAG hash inspection.
pub fn render_previz_html(manifest: &PrevizManifest) -> String {
    let manifest_json = serde_json::to_string(manifest)
        .expect("PrevizManifest JSON serialization must succeed")
        .replace("</", "<\\/");
    let title = manifest
        .project_id
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>KINO 3D Previz — {title}</title>
<style>
  :root {{
    --bg: #080b11;
    --panel: #111622;
    --panel-2: #171e2e;
    --border: #243047;
    --text: #f1f5f9;
    --muted: #94a3b8;
    --accent: #38bdf8;
    --cyan: #22d3ee;
    --amber: #f59e0b;
  }}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    background: var(--bg);
    color: var(--text);
    font-family: ui-sans-serif, system-ui, -apple-system, sans-serif;
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }}
  header {{
    background: var(--panel);
    border-bottom: 1px solid var(--border);
    padding: 12px 20px;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
  }}
  .brand {{
    display: flex;
    align-items: center;
    gap: 10px;
  }}
  .badge {{
    background: rgba(56, 189, 248, 0.14);
    color: var(--accent);
    border: 1px solid rgba(56, 189, 248, 0.35);
    padding: 2px 8px;
    border-radius: 999px;
    font-family: ui-monospace, monospace;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
  }}
  .meta-line {{
    font-family: ui-monospace, monospace;
    font-size: 12px;
    color: var(--muted);
  }}
  .layout {{
    display: grid;
    grid-template-columns: 1fr 310px;
    gap: 16px;
    padding: 16px 20px;
    flex: 1;
  }}
  @media (max-width: 920px) {{
    .layout {{ grid-template-columns: 1fr; }}
  }}
  .stage-card {{
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }}
  .toolbar {{
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }}
  .btn-group {{
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }}
  button {{
    background: var(--panel-2);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 6px 11px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: border-color 0.15s, background 0.15s;
  }}
  button:hover {{ border-color: var(--accent); }}
  button.active {{
    background: rgba(56, 189, 248, 0.18);
    border-color: var(--accent);
    color: var(--accent);
  }}
  .canvas-wrap {{
    background: #04060a;
    border-radius: 8px;
    border: 1px solid #1c2537;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 12px;
    min-height: 380px;
  }}
  canvas {{
    max-width: 100%;
    max-height: 440px;
    border-radius: 4px;
    display: block;
  }}
  .timeline {{
    display: flex;
    flex-direction: column;
    gap: 8px;
  }}
  .shot-bar {{
    display: flex;
    height: 28px;
    border-radius: 6px;
    overflow: hidden;
    border: 1px solid var(--border);
    background: #090d16;
  }}
  .shot-seg {{
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    font-family: ui-monospace, monospace;
    border-right: 1px solid rgba(255,255,255,0.12);
    cursor: pointer;
    overflow: hidden;
    white-space: nowrap;
    padding: 0 6px;
    opacity: 0.72;
  }}
  .shot-seg.active {{ opacity: 1; outline: 2px solid var(--accent); outline-offset: -2px; }}
  input[type="range"] {{ width: 100%; accent-color: var(--accent); }}
  .inspector {{
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }}
  .sec-title {{
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    margin-bottom: 6px;
  }}
  .kv {{
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 0;
    border-bottom: 1px solid rgba(36, 48, 71, 0.55);
    font-size: 12px;
  }}
  .kv span:first-child {{ color: var(--muted); }}
  .kv span:last-child {{ font-family: ui-monospace, monospace; text-align: right; }}
  .swatch {{
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    margin-right: 6px;
    vertical-align: middle;
  }}
</style>
</head>
<body>
<header>
  <div class="brand">
    <span class="badge">KINO PREVIZ</span>
    <strong id="projectTitle">{title}</strong>
  </div>
  <div class="meta-line" id="planMeta"></div>
</header>

<div class="layout">
  <div class="stage-card">
    <div class="toolbar">
      <div class="btn-group" id="targetButtons"></div>
      <div class="btn-group">
        <button id="btnThirds" class="active">Rule of Thirds</button>
        <button id="btnSafe" class="active">Safe Zone</button>
        <button id="btnGrid" class="active">3D Stage</button>
      </div>
    </div>

    <div class="canvas-wrap">
      <canvas id="stage" width="960" height="540"></canvas>
    </div>

    <div class="timeline">
      <div class="toolbar">
        <div class="btn-group">
          <button id="btnPlay">▶ Play</button>
          <button id="btnPrev">◀ Frame</button>
          <button id="btnNext">Frame ▶</button>
        </div>
        <div class="meta-line" id="timecodeReadout">00:00.00 · F0 / F0</div>
      </div>
      <input type="range" id="scrubber" min="0" max="1000" value="0" />
      <div class="shot-bar" id="shotBar"></div>
    </div>
  </div>

  <aside class="inspector">
    <div>
      <div class="sec-title">Active Shot Optics & Rig</div>
      <div id="shotSpecs"></div>
    </div>
    <div>
      <div class="sec-title">Target Framing Contract</div>
      <div id="targetSpecs"></div>
    </div>
    <div>
      <div class="sec-title">DAG Content Hashes (SHA-256)</div>
      <div id="dagHashes"></div>
    </div>
  </aside>
</div>

<script>
const MANIFEST = {manifest_json};

let activeTargetIdx = 0;
let currentMs = MANIFEST.shots.length ? MANIFEST.shots[0].start_ms : 0;
let playing = false;
let lastTick = 0;
let showThirds = true;
let showSafe = true;
let showGrid = true;

const canvas = document.getElementById("stage");
const ctx = canvas.getContext("2d");
const scrubber = document.getElementById("scrubber");

const minMs = MANIFEST.shots.length ? MANIFEST.shots[0].start_ms : 0;
const maxMs = Math.max(minMs + 1000, MANIFEST.total_duration_ms || 1000);
scrubber.min = minMs;
scrubber.max = maxMs;
scrubber.value = currentMs;

document.getElementById("planMeta").textContent =
  `plan_hash=${{MANIFEST.plan_hash.slice(0, 12)}} · ${{MANIFEST.fps}}fps · ${{MANIFEST.color_space}} · ${{MANIFEST.shots.length}} shot(s)`;

function buildControls() {{
  const tb = document.getElementById("targetButtons");
  tb.innerHTML = "";
  MANIFEST.targets.forEach((t, idx) => {{
    const b = document.createElement("button");
    b.textContent = `${{t.name}} (${{t.aspect_raw}})`;
    if (idx === activeTargetIdx) b.classList.add("active");
    b.onclick = () => {{ activeTargetIdx = idx; buildControls(); render(); }};
    tb.appendChild(b);
  }});

  const bar = document.getElementById("shotBar");
  bar.innerHTML = "";
  const totalSpan = Math.max(1, maxMs - minMs);
  MANIFEST.shots.forEach((sh) => {{
    const el = document.createElement("div");
    el.className = "shot-seg";
    el.style.width = `${{Math.max(8, ((sh.end_ms - sh.start_ms) / totalSpan) * 100)}}%`;
    el.style.background = sh.tint_hex + "33";
    el.textContent = `${{sh.label}} (${{sh.focal_mm}}mm)`;
    el.onclick = () => {{ currentMs = sh.start_ms; scrubber.value = currentMs; render(); }};
    el.dataset.shotId = sh.id;
    bar.appendChild(el);
  }});
}}

function activeShotAt(ms) {{
  for (const s of MANIFEST.shots) {{
    if (ms >= s.start_ms && ms <= s.end_ms) return s;
  }}
  return MANIFEST.shots[MANIFEST.shots.length - 1] || null;
}}

function project3D(pt, cam, focalPx, w, h) {{
  const dx = pt[0] - cam.x;
  const dy = pt[1] - cam.y;
  const dz = pt[2] - cam.z;
  const cosY = Math.cos(-cam.yaw), sinY = Math.sin(-cam.yaw);
  const rx = dx * cosY - dz * sinY;
  const rz = dx * sinY + dz * cosY;
  const cosP = Math.cos(-cam.pitch), sinP = Math.sin(-cam.pitch);
  const ry = dy * cosP - rz * sinP;
  const rz2 = dy * sinP + rz * cosP;
  if (rz2 <= 0.15) return null;
  return [w * 0.5 + (rx / rz2) * focalPx, h * 0.5 - (ry / rz2) * focalPx, rz2];
}}

function cameraPoseFor(shot, tNorm) {{
  let x = 0, y = shot.camera_height_m || 1.6, z = -4.6, yaw = 0, pitch = -0.04;
  switch (shot.rig_move) {{
    case "Crane_Slow":
      y = 3.2 - tNorm * 1.1; z = -5.8 + tNorm * 0.6; pitch = -0.22 + tNorm * 0.08; break;
    case "Crane_Down":
      y = 3.6 - tNorm * 1.8; z = -5.2; pitch = -0.28 + tNorm * 0.18; break;
    case "Dolly_In":
    case "SlowPushIn":
      z = -5.2 + tNorm * 2.1; y = shot.camera_height_m || 0.9; pitch = 0.08; break;
    case "Shoulder_Sway":
      x = 0.9 + Math.sin(tNorm * Math.PI * 4) * 0.08;
      y = 1.65 + Math.cos(tNorm * Math.PI * 3) * 0.04;
      z = -3.1; yaw = -0.22; break;
    case "Slider_Horizontal":
    case "Macro_Scan":
      x = -1.2 + tNorm * 2.4; z = -3.8; break;
    case "Beat_PunchIn":
      z = -4.8 + Math.floor(tNorm * 3) * 0.55; break;
    default:
      z = -4.6;
  }}
  return {{ x, y, z, yaw, pitch }};
}}

function render() {{
  const target = MANIFEST.targets[activeTargetIdx] || {{ aspect_raw: "16:9", aspect_ratio: 1.78, width: 1920, height: 1080, framing: "Standard", safe_zone: {{ x: 0.06, y: 0.06, width: 0.88, height: 0.88 }}, target_hash: "" }};
  const shot = activeShotAt(currentMs);

  // Fit canvas to target aspect ratio
  const maxW = 860, maxH = 440;
  let cw = maxW, ch = maxW / target.aspect_ratio;
  if (ch > maxH) {{ ch = maxH; cw = maxH * target.aspect_ratio; }}
  canvas.width = Math.round(cw);
  canvas.height = Math.round(ch);

  ctx.fillStyle = "#06080d";
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  if (!shot) return;

  const dur = Math.max(1, shot.end_ms - shot.start_ms);
  const tNorm = Math.min(1, Math.max(0, (currentMs - shot.start_ms) / dur));

  // Kelvin ambient gradient
  const grad = ctx.createRadialGradient(canvas.width * 0.5, canvas.height * 0.35, 10, canvas.width * 0.5, canvas.height * 0.5, Math.max(canvas.width, canvas.height) * 0.75);
  grad.addColorStop(0, shot.tint_hex + "36");
  grad.addColorStop(1, "#05070c");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const focalPx = (shot.focal_mm / 36.0) * canvas.width;
  const cam = cameraPoseFor(shot, tNorm);

  if (showGrid) {{
    // 3D Stage floor grid
    ctx.strokeStyle = "rgba(148, 163, 184, 0.22)";
    ctx.lineWidth = 1;
    for (let gx = -6; gx <= 6; gx += 1) {{
      const p1 = project3D([gx, 0, -2], cam, focalPx, canvas.width, canvas.height);
      const p2 = project3D([gx, 0, 12], cam, focalPx, canvas.width, canvas.height);
      if (p1 && p2) {{ ctx.beginPath(); ctx.moveTo(p1[0], p1[1]); ctx.lineTo(p2[0], p2[1]); ctx.stroke(); }}
    }}
    for (let gz = 0; gz <= 12; gz += 1.5) {{
      const p1 = project3D([-6, 0, gz], cam, focalPx, canvas.width, canvas.height);
      const p2 = project3D([6, 0, gz], cam, focalPx, canvas.width, canvas.height);
      if (p1 && p2) {{ ctx.beginPath(); ctx.moveTo(p1[0], p1[1]); ctx.lineTo(p2[0], p2[1]); ctx.stroke(); }}
    }}

    // Primary hero 3D wireframe rig at origin (0, 0..1.88m, 1.5)
    drawActorRig([0, 0, 1.5], 1.88, shot.tint_hex, cam, focalPx);
    // Secondary foreground/counter rig for OTS depth
    drawActorRig([1.15, 0, -0.4], 1.75, "#64748b", cam, focalPx);
  }}

  if (showThirds) {{
    ctx.strokeStyle = "rgba(241, 245, 249, 0.24)";
    ctx.setLineDash([5, 5]);
    ctx.lineWidth = 1;
    for (const f of [1/3, 2/3]) {{
      ctx.beginPath(); ctx.moveTo(canvas.width * f, 0); ctx.lineTo(canvas.width * f, canvas.height); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(0, canvas.height * f); ctx.lineTo(canvas.width, canvas.height * f); ctx.stroke();
    }}
    ctx.setLineDash([]);
  }}

  if (showSafe) {{
    const sz = target.safe_zone;
    ctx.strokeStyle = "rgba(34, 211, 238, 0.85)";
    ctx.setLineDash([6, 3]);
    ctx.lineWidth = 1.5;
    ctx.strokeRect(sz.x * canvas.width, sz.y * canvas.height, sz.width * canvas.width, sz.height * canvas.height);
    ctx.setLineDash([]);
    ctx.fillStyle = "rgba(34, 211, 238, 0.9)";
    ctx.font = "600 10px ui-monospace, monospace";
    ctx.fillText(`SAFE ZONE (${{target.aspect_raw}})`, sz.x * canvas.width + 6, sz.y * canvas.height + 14);
  }}

  // HUD overlay
  ctx.fillStyle = "rgba(8, 11, 17, 0.72)";
  ctx.fillRect(10, canvas.height - 32, Math.min(canvas.width - 20, 420), 22);
  ctx.fillStyle = "#e2e8f0";
  ctx.font = "600 11px ui-monospace, monospace";
  ctx.fillText(`${{shot.sequence}} / ${{shot.label}} · ${{shot.focal_mm}}mm f/${{shot.aperture_f}} · ${{shot.rig_move}} · ${{shot.kelvin}}K`, 16, canvas.height - 17);

  // Update readouts & inspector
  const frame = Math.round((currentMs / 1000) * MANIFEST.fps);
  document.getElementById("timecodeReadout").textContent =
    `${{(currentMs / 1000).toFixed(2)}}s · F${{frame}} / F${{MANIFEST.total_frames}}`;

  document.querySelectorAll(".shot-seg").forEach((el) => {{
    el.classList.toggle("active", el.dataset.shotId === shot.id);
  }});

  document.getElementById("shotSpecs").innerHTML = kvHtml([
    ["Sequence / Shot", `${{shot.sequence}} :: ${{shot.label}}`],
    ["Optics", `${{shot.focal_mm}}mm · f/${{shot.aperture_f}}`],
    ["16:9 FOV", `${{shot.hfov_16x9_deg}}° H × ${{shot.vfov_16x9_deg}}° V`],
    ["Camera Rig", `${{shot.rig_move}} (H=${{shot.camera_height_m}}m)`],
    ["Lighting", `<span class="swatch" style="background:${{shot.tint_hex}}"></span>${{shot.kelvin}}K · ${{shot.lighting_mood}}`],
    ["Audio Target", `${{shot.loudness_lufs}} LUFS`],
  ]);

  document.getElementById("targetSpecs").innerHTML = kvHtml([
    ["Target", `${{target.name}} (${{target.aspect_raw}})`],
    ["Resolution", `${{target.width}}×${{target.height}}`],
    ["Framing", target.framing],
    ["Safe Zone", `${{Math.round(target.safe_zone.width*100)}}% × ${{Math.round(target.safe_zone.height*100)}}%`],
  ]);

  document.getElementById("dagHashes").innerHTML = kvHtml([
    ["plan_hash", MANIFEST.plan_hash.slice(0, 14)],
    ["camera_pass", shot.camera_hash.slice(0, 14)],
    ["shader_pass", shot.shader_hash.slice(0, 14)],
    ["audio_pass", shot.audio_hash.slice(0, 14)],
    ["composite", shot.composite_hash.slice(0, 14)],
    ["target_hash", (target.target_hash || "").slice(0, 14)],
  ]);
}}

function drawActorRig(base, height, color, cam, focalPx) {{
  const [bx, by, bz] = base;
  const w = 0.28;
  const pts = [
    [bx - w, by, bz], [bx + w, by, bz],
    [bx + w, by + height * 0.78, bz], [bx - w, by + height * 0.78, bz]
  ].map((p) => project3D(p, cam, focalPx, canvas.width, canvas.height));
  if (pts.every(Boolean)) {{
    ctx.strokeStyle = color;
    ctx.fillStyle = color + "2e";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }}
  const head = project3D([bx, by + height * 0.9, bz], cam, focalPx, canvas.width, canvas.height);
  if (head) {{
    const r = Math.max(4, (0.14 / head[2]) * focalPx);
    ctx.beginPath();
    ctx.arc(head[0], head[1], r, 0, Math.PI * 2);
    ctx.fillStyle = color + "aa";
    ctx.fill();
    ctx.strokeStyle = color;
    ctx.stroke();
  }}
}}

function kvHtml(rows) {{
  return rows.map(([k, v]) => `<div class="kv"><span>${{k}}</span><span>${{v}}</span></div>`).join("");
}}

function tick(ts) {{
  if (playing) {{
    if (lastTick) {{
      currentMs += ts - lastTick;
      if (currentMs > maxMs) currentMs = minMs;
      scrubber.value = currentMs;
      render();
    }}
    lastTick = ts;
    requestAnimationFrame(tick);
  }}
}}

document.getElementById("btnPlay").onclick = (e) => {{
  playing = !playing;
  e.target.textContent = playing ? "⏸ Pause" : "▶ Play";
  lastTick = 0;
  if (playing) requestAnimationFrame(tick);
}};
document.getElementById("btnPrev").onclick = () => {{
  currentMs = Math.max(minMs, currentMs - 1000 / MANIFEST.fps);
  scrubber.value = currentMs;
  render();
}};
document.getElementById("btnNext").onclick = () => {{
  currentMs = Math.min(maxMs, currentMs + 1000 / MANIFEST.fps);
  scrubber.value = currentMs;
  render();
}};
document.getElementById("btnThirds").onclick = (e) => {{ showThirds = !showThirds; e.target.classList.toggle("active", showThirds); render(); }};
document.getElementById("btnSafe").onclick = (e) => {{ showSafe = !showSafe; e.target.classList.toggle("active", showSafe); render(); }};
document.getElementById("btnGrid").onclick = (e) => {{ showGrid = !showGrid; e.target.classList.toggle("active", showGrid); render(); }};
scrubber.oninput = (e) => {{ currentMs = Number(e.target.value); render(); }};
window.addEventListener("keydown", (e) => {{
  if (e.code === "Space") {{ e.preventDefault(); document.getElementById("btnPlay").click(); }}
  if (e.code === "ArrowLeft") document.getElementById("btnPrev").click();
  if (e.code === "ArrowRight") document.getElementById("btnNext").click();
}});

buildControls();
render();
</script>
</body>
</html>
"##
    )
}
