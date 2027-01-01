"""Comprehensive tests for KINO Universal MCP Server (stdio, Streamable HTTP, OpenAPI 3.1, all 11 tools)."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
KINO_BIN = str(ROOT / "target" / "debug" / "kino")

if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from python_bridges.mcp_server import KinoMcpServer, KinoToolchain, create_http_server  # noqa: E402


def _stdio_exchange(requests: list[dict]) -> list[dict]:
    env = {
        **os.environ,
        "PYTHONPATH": str(ROOT),
        "KINO_BIN": KINO_BIN,
    }
    stdin_payload = "".join(json.dumps(r) + "\n" for r in requests)
    proc = subprocess.run(
        [sys.executable, "-m", "python_bridges.mcp_server", "--transport", "stdio"],
        input=stdin_payload,
        capture_output=True,
        text=True,
        env=env,
        cwd=ROOT,
        timeout=30,
        check=True,
    )
    lines = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    return [json.loads(ln) for ln in lines]


def test_stdio_handshake_resources_and_prompts() -> None:
    responses = _stdio_exchange(
        [
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {"protocolVersion": "2025-03-26", "clientInfo": {"name": "pytest"}},
            },
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "ping"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 4, "method": "resources/list"},
            {"jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": {"uri": "kino://cheat-sheet"}},
            {"jsonrpc": "2.0", "id": 6, "method": "resources/read", "params": {"uri": "kino://spec"}},
            {"jsonrpc": "2.0", "id": 7, "method": "resources/read", "params": {"uri": "kino://examples/ep_002_bimas_vow.kino"}},
            {"jsonrpc": "2.0", "id": 8, "method": "prompts/list"},
            {
                "jsonrpc": "2.0",
                "id": 9,
                "method": "prompts/get",
                "params": {"name": "direct_from_story", "arguments": {"project_name": "Hero", "story_text": "Once upon a time"}},
            },
        ]
    )
    by_id = {r["id"]: r for r in responses}
    assert by_id[1]["result"]["protocolVersion"] == "2025-03-26"
    assert by_id[1]["result"]["serverInfo"]["name"] == "kino-mcp"
    assert "instructions" in by_id[1]["result"]
    assert by_id[2]["result"] == {}
    tool_names = {t["name"] for t in by_id[3]["result"]["tools"]}
    assert len(tool_names) == 11
    assert {
        "kino_language_guide",
        "kino_check",
        "kino_heal",
        "kino_fmt",
        "kino_plan",
        "kino_diff",
        "kino_previz",
        "kino_direct",
        "kino_build",
        "kino_verify_publish",
        "kino_analyze_retention",
    } == tool_names

    res_uris = {r["uri"] for r in by_id[4]["result"]["resources"]}
    assert "kino://cheat-sheet" in res_uris
    assert "kino://spec" in res_uris
    assert "kino://examples/ep_002_bimas_vow.kino" in res_uris
    assert "Physical Units" in by_id[5]["result"]["contents"][0]["text"]
    assert "KINO:" in by_id[6]["result"]["contents"][0]["text"]
    assert "Clip_002_Bimas_Vow" in by_id[7]["result"]["contents"][0]["text"]

    prompt_names = {p["name"] for p in by_id[8]["result"]["prompts"]}
    assert {"direct_from_story", "dramatize_amateur_video", "adapt_news_article", "fix_kino_errors"} == prompt_names
    assert "kino_direct" in by_id[9]["result"]["messages"][0]["content"]["text"]


def test_all_11_mcp_tools_end_to_end(tmp_path: Path) -> None:
    tc = KinoToolchain(kino_bin=KINO_BIN, workspace_root=ROOT)

    # 1. kino_language_guide
    guide = tc.call_tool("kino_language_guide")
    assert guide["version"] == "2.0-unified"
    assert "ACEScg" in guide["guide"]

    # 2. kino_check (broken inline source returns COMPILE_ERROR JSON cleanly)
    broken_src = """film "Broken" (format: 16:9, fps: 24, color: ACEScg) {
    sequence S [10.0s .. 4.0s] {
        camera: VirtualRig(lens: 35),
        lighting: Relight(mood: "night", temp: 4800),
        audio: [dialogue_clean(-14)]
    }
}
"""
    chk_bad = tc.call_tool("kino_check", {"source": broken_src})
    assert chk_bad["status"] == "COMPILE_ERROR"
    assert chk_bad["error_count"] >= 2

    # 3. kino_check with inline prev_state_json (continuity mismatch)
    cont_src = """import state from "prev.kino_state" as PrevState
episode Ep2 (target_duration: 30s, fps: 24fps, color: ACEScg) requires continuity(PrevState) {
    state {
        armor_state: "Pristine",
        lighting_mood: "Night_Storm"
    }
    sequence S [0.0s .. 10.0s] {
        camera: VirtualRig(lens: 35mm)
    }
}
"""
    chk_cont = tc.call_tool(
        "kino_check",
        {
            "source": cont_src,
            "prev_state_json": {
                "episode_id": "Ep1",
                "armor_state": "Damaged_Cracked",
                "lighting_mood": "Night_Storm",
                "timeline_end_ms": 10000,
                "custom_props": {},
            },
        },
    )
    assert chk_cont["status"] == "COMPILE_ERROR"
    assert any(d["error_code"] == "E_CONTINUITY_MISMATCH" for d in chk_cont["diagnostics"])

    # 4. kino_heal
    healed = tc.call_tool("kino_heal", {"source": broken_src})
    assert healed["ok"] is True
    assert "24fps" in healed["healed_source"]
    assert "35mm" in healed["healed_source"]
    assert "4800K" in healed["healed_source"]

    # 5. kino_fmt
    fmtd = tc.call_tool("kino_fmt", {"source": healed["healed_source"]})
    assert fmtd["status"] == "OK"
    assert "film \"Broken\"" in fmtd["formatted_source"]

    # 6. kino_plan
    plan_out = tmp_path / "broken_healed_plan.json"
    planned = tc.call_tool(
        "kino_plan",
        {"source": fmtd["formatted_source"], "out_path": str(plan_out), "include_plan": True},
    )
    assert planned["status"] == "OK"
    assert len(planned["plan_hash"]) == 64
    assert planned["render_plan"]["project_id"] == "Broken"

    # 7. kino_diff (inline lighting-only edit)
    relight_src = fmtd["formatted_source"].replace("4800K", "3200K")
    diff = tc.call_tool("kino_diff", {"base_source": fmtd["formatted_source"], "next_source": relight_src})
    assert diff["root_changed"] is True
    assert diff["cache_hit_ratio"] > 0.0

    # 8. kino_previz
    previz = tc.call_tool(
        "kino_previz",
        {"source": fmtd["formatted_source"], "out_dir": str(tmp_path / "previz")},
    )
    assert previz["status"] == "OK"
    assert Path(previz["html_player_path"]).exists()
    assert Path(previz["storyboard_svg_path"]).exists()

    # 9. kino_direct (one-shot folklore from inline text)
    direct = tc.call_tool(
        "kino_direct",
        {
            "mode": "folklore",
            "project_name": "MCP_Rawa_Pening",
            "content": (ROOT / "examples" / "inputs" / "folklore_rawa_pening.md").read_text(encoding="utf-8"),
            "out_dir": str(tmp_path / "direct"),
        },
    )
    assert direct["status"] == "OK"
    assert direct["heal_report"]["ok"] is True
    assert Path(direct["previz"]["html_player_path"]).exists()

    # 10. kino_build (cold -> warm cache hit)
    store_dir = tmp_path / "cache"
    build_dir = tmp_path / "build"
    build1 = tc.call_tool(
        "kino_build",
        {"plan_path": direct["plan_path"], "store_dir": str(store_dir), "out_dir": str(build_dir), "gpu_sku": "RTX_4090"},
    )
    assert build1["worker_final_state"] == "SCALED_TO_ZERO"
    assert len(build1["usd_scene_files"]) >= 1
    assert len(build1["manifest_paths"]) == 2

    build2 = tc.call_tool(
        "kino_build",
        {"plan_path": direct["plan_path"], "store_dir": str(store_dir), "out_dir": str(build_dir), "gpu_sku": "RTX_4090"},
    )
    assert build2["cache_hit_ratio"] == 1.0
    assert build2["estimated_gpu_cost_usd"] == 0.0

    # 11. kino_verify_publish (with release queue enqueue)
    mobile_manifest = next(p for p in build1["manifest_paths"] if "mobile_short" in p)
    vp = tc.call_tool(
        "kino_verify_publish",
        {
            "plan_path": direct["plan_path"],
            "manifest_path": mobile_manifest,
            "ledger_path": str(tmp_path / "ledger.json"),
            "queue_path": str(tmp_path / "queue.json"),
            "title_en": "MCP Rawa Pening Pilot",
            "tags": ["kino", "mcp", "folklore"],
        },
    )
    assert vp["status"] == "OK"
    assert vp["enqueued"] is True

    # 12. kino_analyze_retention
    fb = tc.call_tool(
        "kino_analyze_retention",
        {
            "episode_id": "MCP_Rawa_Pening",
            "views": 50000,
            "hook_3s_hold_rate": 0.52,
            "avg_view_percentage": 0.41,
            "sharpest_dropoff_ms": 12000,
        },
    )
    assert fb["tighten_hook_to_ms"] == 2200
    assert fb["boost_climax_tension"] is True


def test_streamable_http_openapi_and_bearer_auth() -> None:
    server = KinoMcpServer(KinoToolchain(kino_bin=KINO_BIN, workspace_root=ROOT))
    api_key = "test-secret-kino-token"
    httpd = create_http_server(server, host="127.0.0.1", port=0, api_key=api_key)
    port = httpd.server_port
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    base = f"http://127.0.0.1:{port}"

    try:
        # /health is unauthenticated
        with urllib.request.urlopen(f"{base}/health", timeout=5) as resp:
            assert resp.status == 200
            health = json.loads(resp.read().decode("utf-8"))
            assert health["status"] == "ok"
            assert health["tools"] == 11

        # /openapi.json returns valid OpenAPI 3.1.0 schema
        with urllib.request.urlopen(f"{base}/openapi.json", timeout=5) as resp:
            assert resp.status == 200
            oa = json.loads(resp.read().decode("utf-8"))
            assert oa["openapi"] == "3.1.0"
            assert "/api/tools/kino_direct" in oa["paths"]
            assert len(oa["paths"]) == 11

        # /mcp without Bearer token -> 401
        req_unauth = urllib.request.Request(
            f"{base}/mcp",
            data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            urllib.request.urlopen(req_unauth, timeout=5)
            raise AssertionError("Expected 401 without Bearer token")
        except urllib.error.HTTPError as exc:
            assert exc.code == 401

        # /mcp with valid Bearer token -> 200 + Mcp-Session-Id
        req_auth = urllib.request.Request(
            f"{base}/mcp",
            data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).encode("utf-8"),
            headers={"Content-Type": "application/json", "Authorization": f"Bearer {api_key}"},
            method="POST",
        )
        with urllib.request.urlopen(req_auth, timeout=5) as resp:
            assert resp.status == 200
            assert resp.headers.get("Mcp-Session-Id")
            body = json.loads(resp.read().decode("utf-8"))
            assert len(body["result"]["tools"]) == 11

        # Notification returns 202 Accepted
        req_notif = urllib.request.Request(
            f"{base}/mcp",
            data=json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}).encode("utf-8"),
            headers={"Content-Type": "application/json", "Authorization": f"Bearer {api_key}"},
            method="POST",
        )
        with urllib.request.urlopen(req_notif, timeout=5) as resp:
            assert resp.status == 202

        # REST action endpoint /api/tools/kino_check
        valid_src = (ROOT / "examples" / "amateur_dramatize.kino").read_text(encoding="utf-8")
        req_rest = urllib.request.Request(
            f"{base}/api/tools/kino_check",
            data=json.dumps({"source": valid_src}).encode("utf-8"),
            headers={"Content-Type": "application/json", "Authorization": f"Bearer {api_key}"},
            method="POST",
        )
        with urllib.request.urlopen(req_rest, timeout=5) as resp:
            assert resp.status == 200
            chk = json.loads(resp.read().decode("utf-8"))
            assert chk["status"] == "OK"
            assert chk["error_count"] == 0
    finally:
        httpd.shutdown()
        httpd.server_close()


def test_print_config_all_clients() -> None:
    for client in ("agy", "claude-desktop", "claude-code", "gemini", "chatgpt", "cursor"):
        proc = subprocess.run(
            [sys.executable, "-m", "python_bridges.mcp_server", "--print-config", client],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=True,
        )
        assert "kino" in proc.stdout.lower()
        if client in ("agy", "claude-desktop", "gemini", "cursor"):
            parsed = json.loads(proc.stdout)
            assert "kino" in parsed["mcpServers"]
        if client == "chatgpt":
            assert "/mcp" in proc.stdout
            assert "/openapi.json" in proc.stdout
