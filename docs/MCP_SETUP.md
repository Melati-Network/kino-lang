# KINO Universal MCP Setup Guide

Connect **any AI assistant** to KINO using the built-in, zero-dependency **Model Context Protocol (MCP)** server (`python_bridges/mcp_server/`).

Once connected, you can talk naturally to **Antigravity (AGY), Gemini CLI, Claude Desktop, Claude Code, ChatGPT, or Cursor**, and the AI will automatically write, validate, heal, format, compile, diff, preview, and verify KINO projects.

---

## Prerequisites

1. Clone and build KINO:
   ```bash
   git clone https://github.com/Melati-Network/kino-lang.git
   cd kino-lang
   cargo build --release
   ```
2. Optional: install the CLI entrypoints (`kino-mcp`, `kino-director`, `kino-worker`):
   ```bash
   pip install -e .
   ```
3. You can print the exact JSON config for **your own machine paths** anytime with:
   ```bash
   python3 -m python_bridges.mcp_server --print-config agy
   python3 -m python_bridges.mcp_server --print-config gemini
   python3 -m python_bridges.mcp_server --print-config claude-desktop
   python3 -m python_bridges.mcp_server --print-config claude-code
   python3 -m python_bridges.mcp_server --print-config chatgpt
   python3 -m python_bridges.mcp_server --print-config cursor
   ```

> **Note:** Replace `/ABSOLUTE/PATH/TO/kino-lang` below with the actual path where you cloned `kino-lang` (for example `/Users/you/kino-lang` or `C:\\Users\\you\\kino-lang`).

---

## 1. Antigravity (AGY)

Add KINO to your Antigravity MCP configuration (`mcp_config.json`):

```json
{
  "mcpServers": {
    "kino": {
      "command": "python3",
      "args": ["-m", "python_bridges.mcp_server", "--transport", "stdio"],
      "env": {
        "PYTHONPATH": "/ABSOLUTE/PATH/TO/kino-lang",
        "KINO_BIN": "/ABSOLUTE/PATH/TO/kino-lang/target/release/kino"
      }
    }
  }
}
```

*(Optional)* Also install the KINO Skill so Antigravity proactively reaches for KINO tools: copy [`skills/kino/SKILL.md`](../skills/kino/SKILL.md) into your skills folder.

---

## 2. Gemini CLI

Add KINO to `~/.gemini/settings.json`:

```json
{
  "mcpServers": {
    "kino": {
      "command": "python3",
      "args": ["-m", "python_bridges.mcp_server", "--transport", "stdio"],
      "env": {
        "PYTHONPATH": "/ABSOLUTE/PATH/TO/kino-lang",
        "KINO_BIN": "/ABSOLUTE/PATH/TO/kino-lang/target/release/kino"
      },
      "trust": true
    }
  }
}
```

Restart Gemini CLI and run `/mcp` to confirm all **11 KINO tools** are active.

---

## 3. Claude Desktop

Edit your Claude Desktop config file:
- **macOS:** `~/Library/Application Support/Claude/claude_desktop_config.json`
- **Windows:** `%APPDATA%\Claude\claude_desktop_config.json`
- **Linux:** `~/.config/Claude/claude_desktop_config.json`

```json
{
  "mcpServers": {
    "kino": {
      "command": "python3",
      "args": ["-m", "python_bridges.mcp_server", "--transport", "stdio"],
      "env": {
        "PYTHONPATH": "/ABSOLUTE/PATH/TO/kino-lang",
        "KINO_BIN": "/ABSOLUTE/PATH/TO/kino-lang/target/release/kino"
      }
    }
  }
}
```

Restart Claude Desktop. You will see the **kino** MCP tools icon in the chat input bar.

---

## 4. Claude Code

Run a single command:

```bash
claude mcp add kino \
  -e PYTHONPATH=/ABSOLUTE/PATH/TO/kino-lang \
  -e KINO_BIN=/ABSOLUTE/PATH/TO/kino-lang/target/release/kino \
  -- python3 -m python_bridges.mcp_server --transport stdio
```

Verify with:
```bash
claude mcp list
```

---

## 5. ChatGPT (Remote MCP Connector **or** Custom GPT Actions)

ChatGPT connects over **HTTPS**, so KINO includes a built-in **Streamable HTTP MCP server** AND an auto-generated **OpenAPI 3.1.0 schema**!

### Step A: Start KINO HTTP Server with Bearer Auth
```bash
export KINO_MCP_API_KEY="your-strong-random-secret"
python3 -m python_bridges.mcp_server --transport http --host 127.0.0.1 --port 8765
```

Health check:
```bash
curl http://127.0.0.1:8765/health
```

### Step B: Expose via HTTPS Tunnel
Use Cloudflare Tunnel (free, no account needed for quick tunnel) or ngrok:
```bash
cloudflared tunnel --url http://127.0.0.1:8765
# Copy the generated https://xxxx.trycloudflare.com URL
```

### Step C (Option 1): ChatGPT Remote MCP Connector
- **Server URL:** `https://<your-tunnel-domain>/mcp`
- **Authentication:** Bearer token → paste your `KINO_MCP_API_KEY`

### Step C (Option 2): ChatGPT Custom GPT Actions (OpenAPI 3.1)
1. Open **Create a GPT → Configure → Actions → Create new action**.
2. Click **Import from URL** and enter:
   `https://<your-tunnel-domain>/openapi.json`
3. Set **Authentication** to **API Key → Bearer** and paste your `KINO_MCP_API_KEY`.
4. Paste the core instructions from [`skills/kino/SKILL.md`](../skills/kino/SKILL.md) into the GPT's **Instructions** field.

---

## 6. Cursor / Windsurf / VS Code

Add the same `stdio` entry to `.cursor/mcp.json` (or your IDE's MCP config):

```json
{
  "mcpServers": {
    "kino": {
      "command": "python3",
      "args": ["-m", "python_bridges.mcp_server", "--transport", "stdio"],
      "env": {
        "PYTHONPATH": "/ABSOLUTE/PATH/TO/kino-lang",
        "KINO_BIN": "/ABSOLUTE/PATH/TO/kino-lang/target/release/kino"
      }
    }
  }
}
```

---

## Available MCP Tools (11 Total)

| Tool | What It Does |
| :--- | :--- |
| `kino_language_guide` | Returns KINO syntax cheat sheet, physical units, fidelity modes, and rigs |
| `kino_direct` | One-shot: raw `.mp4` (auto FFmpeg scene/silence ingest, no SRT needed), story/article/SRT/stage/pattern → `.kino` + `render_plan.json` + 3D previz |
| `kino_check` | Validates inline `.kino` code or file paths with structured JSON diagnostics (supports `strict_canon`) |
| `kino_heal` | Auto-repairs unit, timeline, fidelity, and continuity errors in `.kino` code |
| `kino_fmt` | Formats `.kino` code canonically while preserving comments and keeping `plan_hash` unchanged |
| `kino_plan` | Compiles `.kino` into deterministic SHA-256 `render_plan.json` |
| `kino_diff` | Compares two plans (or two inline scripts) and computes DAG cache hit ratio |
| `kino_previz` | Builds `previz_manifest.json`, `storyboard.svg`, and interactive 3D `previz_player.html` |
| `kino_build` | Runs incremental Scale-to-Zero Worker + OpenUSD `.usda` + pluggable `backend` (`stub`, `ffmpeg`, `blender`, `fal`, `veo`, `runway`) |
| `kino_verify_publish` | Enforces lockstep `plan_hash` & duplicate-publish checks before release |
| `kino_analyze_retention` | Turns retention metrics into hook & cut-pace tuning advice |

### Exposed MCP Resources & Prompts
- **Resources:** `kino://cheat-sheet`, `kino://spec`, `kino://examples/*.kino`
- **Prompts:** `direct_from_story`, `dramatize_amateur_video`, `adapt_news_article`, `fix_kino_errors`

---

## Example Prompts You Can Ask Any Connected AI

- *"Use KINO to turn this short folklore story into a 2.39:1 pilot film and generate a 3D previz."*
- *"Adapt this news article into a fact-locked 60-second 9:16 vertical KINO short."*
- *"Dramatize this SRT transcript from my phone footage, trim dead air, and show me the camera coverage."*
- *"Heal the errors in this `.kino` script and explain every fix you made."*
- *"Compare what happens to the DAG cache if I change only the lighting from `4800K` to `3200K`."*
- *"Build the incremental OpenUSD scenes for this plan and verify lockstep before publishing."*
