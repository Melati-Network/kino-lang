use kino_diagnostic::Diagnostic;
use kino_fmt::format_source;
use kino_lexer_parser::parse_source;
use kino_typecheck::{check_ast, CheckOptions};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Minimal zero-extra-dependency Language Server Protocol (LSP) server for `.kino` files.
///
/// Reuses `kino-lexer-parser`, `kino-typecheck`, `kino-diagnostic`, and `kino-fmt` directly.
/// All protocol traffic travels over stdio with `Content-Length` framing; never write logs to stdout.
pub struct LspServer {
    documents: HashMap<String, String>,
    shutdown_requested: bool,
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

impl LspServer {
    pub fn new() -> Self {
        Self {
            documents: HashMap::new(),
            shutdown_requested: false,
        }
    }

    pub fn handle_message(&mut self, msg: &Value) -> (Vec<Value>, bool) {
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                let result = json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "documentFormattingProvider": true,
                        "hoverProvider": true,
                        "completionProvider": {
                            "triggerCharacters": [".", ":", "("]
                        }
                    },
                    "serverInfo": {
                        "name": "kino-lsp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                });
                (vec![rpc_result(id, result)], false)
            }
            "initialized" => (Vec::new(), false),
            "shutdown" => {
                self.shutdown_requested = true;
                (vec![rpc_result(id, Value::Null)], false)
            }
            "exit" => (Vec::new(), true),
            "textDocument/didOpen" => {
                if let (Some(uri), Some(text)) = (
                    params.pointer("/textDocument/uri").and_then(|v| v.as_str()),
                    params.pointer("/textDocument/text").and_then(|v| v.as_str()),
                ) {
                    self.documents.insert(uri.to_string(), text.to_string());
                    return (vec![self.publish_diagnostics(uri, text)], false);
                }
                (Vec::new(), false)
            }
            "textDocument/didChange" => {
                if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                    if let Some(text) = params
                        .pointer("/contentChanges/0/text")
                        .and_then(|v| v.as_str())
                    {
                        self.documents.insert(uri.to_string(), text.to_string());
                        return (vec![self.publish_diagnostics(uri, text)], false);
                    }
                }
                (Vec::new(), false)
            }
            "textDocument/didSave" => {
                if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                    let text = params
                        .get("text")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .or_else(|| self.documents.get(uri).cloned());
                    if let Some(src) = text {
                        self.documents.insert(uri.to_string(), src.clone());
                        return (vec![self.publish_diagnostics(uri, &src)], false);
                    }
                }
                (Vec::new(), false)
            }
            "textDocument/didClose" => {
                if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                    self.documents.remove(uri);
                    return (
                        vec![json!({
                            "jsonrpc": "2.0",
                            "method": "textDocument/publishDiagnostics",
                            "params": {
                                "uri": uri,
                                "diagnostics": []
                            }
                        })],
                        false,
                    );
                }
                (Vec::new(), false)
            }
            "textDocument/formatting" => {
                let edits = params
                    .pointer("/textDocument/uri")
                    .and_then(|v| v.as_str())
                    .and_then(|uri| {
                        let text = self.documents.get(uri)?;
                        let file_path = uri_to_path_string(uri);
                        let formatted = format_source(&file_path, text).ok()?;
                        if formatted == *text {
                            return Some(json!([]));
                        }
                        let (end_line, end_char) = end_position_utf16(text);
                        Some(json!([{
                            "range": {
                                "start": { "line": 0, "character": 0 },
                                "end": { "line": end_line, "character": end_char }
                            },
                            "newText": formatted
                        }]))
                    })
                    .unwrap_or_else(|| json!([]));
                (vec![rpc_result(id, edits)], false)
            }
            "textDocument/completion" => {
                let items: Vec<Value> = completion_catalog()
                    .iter()
                    .map(|(label, kind, detail, doc)| {
                        json!({
                            "label": label,
                            "kind": kind,
                            "detail": detail,
                            "documentation": {
                                "kind": "markdown",
                                "value": doc
                            }
                        })
                    })
                    .collect();
                (vec![rpc_result(id, json!({ "isIncomplete": false, "items": items }))], false)
            }
            "textDocument/hover" => {
                let hover = (|| {
                    let uri = params.pointer("/textDocument/uri")?.as_str()?;
                    let line = params.pointer("/position/line")?.as_u64()? as usize;
                    let character = params.pointer("/position/character")?.as_u64()? as usize;
                    let text = self.documents.get(uri)?;
                    let word = ident_at_position(text, line, character)?;
                    let doc = hover_doc_for(&word)?;
                    Some(json!({
                        "contents": {
                            "kind": "markdown",
                            "value": doc
                        }
                    }))
                })()
                .unwrap_or(Value::Null);
                (vec![rpc_result(id, hover)], false)
            }
            _ => {
                if id.is_some() {
                    (
                        vec![json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": {
                                "code": -32601,
                                "message": format!("Method not found: {method}")
                            }
                        })],
                        false,
                    )
                } else {
                    (Vec::new(), false)
                }
            }
        }
    }

    fn publish_diagnostics(&self, uri: &str, text: &str) -> Value {
        let file_path = uri_to_path_string(uri);
        let path_obj = Path::new(&file_path);
        let base_dir = path_obj
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);

        let opts = CheckOptions {
            base_dir,
            prev_state_override: None,
            strict_shot_gaps: true,
            strict_canon_files: false,
        };

        let diags: Vec<Diagnostic> = match parse_source(&file_path, text) {
            Ok(ast) => match check_ast(&ast, &opts) {
                Ok(_) => Vec::new(),
                Err(errs) => errs,
            },
            Err(errs) => errs,
        };

        let lsp_diags: Vec<Value> = diags.iter().map(diagnostic_to_lsp).collect();
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "diagnostics": lsp_diags
            }
        })
    }
}

fn rpc_result(id: Option<Value>, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "result": result
    })
}

fn diagnostic_to_lsp(d: &Diagnostic) -> Value {
    let start_line = d.span.line.saturating_sub(1);
    let start_char = d.span.col.saturating_sub(1);
    let end_line = d.span.end_line.unwrap_or(d.span.line).saturating_sub(1);
    let end_char = d
        .span
        .end_col
        .map(|c| c.saturating_sub(1))
        .unwrap_or(start_char + 1)
        .max(if end_line == start_line {
            start_char + 1
        } else {
            0
        });

    let mut msg = d
        .message
        .clone()
        .unwrap_or_else(|| format!("{} ({})", d.error_code, d.entity));
    if !d.auto_fix_hint.is_empty() {
        msg.push_str(&format!("\nHint: {}", d.auto_fix_hint));
    }

    json!({
        "range": {
            "start": { "line": start_line, "character": start_char },
            "end": { "line": end_line, "character": end_char }
        },
        "severity": 1,
        "code": d.error_code,
        "source": "kino",
        "message": msg
    })
}

fn uri_to_path_string(uri: &str) -> String {
    if let Some(stripped) = uri.strip_prefix("file://") {
        // Basic percent-decoding for `%20` spaces in file paths.
        stripped.replace("%20", " ")
    } else {
        uri.to_string()
    }
}

fn end_position_utf16(text: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    (line, col)
}

fn ident_at_position(text: &str, line: usize, character: usize) -> Option<String> {
    let target = text.lines().nth(line)?;
    let chars: Vec<char> = target.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let idx = character.min(chars.len() - 1);
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '/';
    let mut probe = idx;
    if !is_word(chars[probe]) && probe > 0 && is_word(chars[probe - 1]) {
        probe -= 1;
    }
    if !is_word(chars[probe]) {
        return None;
    }
    let mut start = probe;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = probe + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    Some(chars[start..end].iter().collect())
}

fn completion_catalog() -> &'static [(&'static str, u32, &'static str, &'static str)] {
    // (label, CompletionItemKind, detail, markdown doc)
    // Kind: 14=Keyword, 12=Value, 3=Function, 15=Snippet/Constant
    &[
        ("film", 14, "Top-level film declaration", "Declares a standalone KINO film project: `film \"Title\" (format: 16:9, fps: 24fps, color: ACEScg) { ... }`."),
        ("episode", 14, "Top-level episode declaration", "Declares a serialized episode supporting cross-episode continuity via `requires continuity(PrevState)`."),
        ("sequence", 14, "Timeline sequence block", "Declares a bounded dramatic sequence: `sequence Name [0.0s .. 12.0s] { ... }`."),
        ("shot", 14, "Camera shot specification", "Declares a camera shot inside a sequence: `shot Wide [0.0s .. 4.0s]: camera(24mm, f/4.0, rig: Crane_Slow);`."),
        ("canon", 14, "Canon identity vault", "Declares or imports locked entities, style family, and material pins: `canon Assets from \"canon.kino\" { lock_entity: [...] }`."),
        ("localization", 14, "Localization & dubbing block", "Configures voice dubbing, safe-zone captions, and metadata language."),
        ("master_targets", 14, "Multi-aspect render targets", "Declares output targets such as `2.39:1` theatrical wide and `9:16` mobile shorts."),
        ("source", 14, "Media ingest declaration", "Binds raw footage, editorial markdown, literary folklore, or wayang marathon transcripts."),
        ("dramaturgy", 14, "Narrative arc planning", "Configures narrative pacing, hook window, and fidelity mode."),
        ("adapt_window", 14, "Long-form slice window", "Slices a marathon performance timecode window (e.g. `02h14m10s .. 02h16m05s`)."),
        ("state", 14, "Episode continuity state", "Persists continuity properties (`armor_state`, `lighting_mood`, etc.) into `.kino_state`."),
        ("transition", 14, "Explicit continuity transition", "Explains a state change between episodes: `transition field from \"old\" to \"new\" reason \"...\"`."),
        ("export", 14, "Export state snapshot", "Writes end-of-episode state: `export state -> \"ep_001.kino_state\"`."),
        ("import", 14, "Import canon or state", "Imports a sibling canon module (`import Universe.*`) or previous `.kino_state`."),
        ("ACEScg", 12, "Color pipeline", "Academy Color Encoding System CG linear working color space."),
        ("Editorial_FactLock", 12, "Fidelity mode", "Factual news/documentary lock. Requires `keep_facts: true`."),
        ("Strict_Doc", 12, "Fidelity mode", "Strict documentary mode. Requires `keep_facts: true`."),
        ("Stylized_Cinema", 12, "Fidelity mode", "Creative dramatization preserving story spine."),
        ("Cinema_Reinvent", 12, "Fidelity mode", "Full cinematic restaging and stylized camera grammar."),
        ("Folklore_Reimagine", 12, "Fidelity mode", "Literary/folklore adaptation into cinema scenes."),
        ("Amateur_Footage", 12, "Ingest mode", "Raw handheld footage triage with automatic dead-air trimming."),
        ("Crane_Slow", 12, "Camera rig", "Slow elevated crane sweep for establishing coverage."),
        ("Crane_Down", 12, "Camera rig", "Descending crane reveal onto the subject."),
        ("Dolly_In", 12, "Camera rig", "Smooth forward dolly tracking shot."),
        ("Dolly_Out", 12, "Camera rig", "Smooth pullback dolly reveal."),
        ("Shoulder_Sway", 12, "Camera rig", "Subtle organic handheld shoulder movement."),
        ("SlowPushIn", 12, "Camera rig", "Intimate slow push-in building tension."),
        ("Slider_Horizontal", 12, "Camera rig", "Parallax lateral slider motion."),
        ("Macro_Scan", 12, "Camera rig", "Close-up detail scan across textures or props."),
        ("Orbit", 12, "Camera rig", "Circular hero orbit move."),
        ("24fps", 12, "Physical unit (fps)", "Standard cinema frame rate."),
        ("35mm", 12, "Physical unit (mm)", "Classic cinema normal/wide focal length."),
        ("50mm", 12, "Physical unit (mm)", "Natural perspective focal length."),
        ("85mm", 12, "Physical unit (mm)", "Portrait/close-up telephoto lens."),
        ("f/1.8", 12, "Physical unit (f-stop)", "Shallow depth-of-field cinema aperture."),
        ("4800K", 12, "Physical unit (Kelvin)", "Cool daylight/storm color temperature."),
        ("-14LUFS", 12, "Physical unit (LUFS)", "Broadcast/streaming integrated loudness target."),
        ("-1.0dBTP", 12, "Physical unit (dBTP)", "True-peak ceiling for safe AAC mastering."),
        ("48kHz", 12, "Physical unit (kHz)", "Standard video audio sample rate."),
    ]
}

fn hover_doc_for(word: &str) -> Option<&'static str> {
    completion_catalog()
        .iter()
        .find(|(label, _, _, _)| *label == word)
        .map(|(_, _, _, doc)| *doc)
}

/// Read a single LSP JSON-RPC message using `Content-Length` framing.
pub fn read_lsp_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>().ok();
            }
        }
    }

    let len = content_length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "Missing Content-Length header")
    })?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let value: Value = serde_json::from_slice(&body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(value))
}

/// Write a single LSP JSON-RPC message using `Content-Length` framing.
pub fn write_lsp_message<W: Write>(writer: &mut W, msg: &Value) -> io::Result<()> {
    let payload = serde_json::to_vec(msg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write!(writer, "Content-Length: {}\r\n\r\n", payload.len())?;
    writer.write_all(&payload)?;
    writer.flush()
}

/// Run the LSP event loop over arbitrary `BufRead` / `Write` streams.
pub fn run_stdio<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> io::Result<()> {
    let mut server = LspServer::new();
    while let Some(msg) = read_lsp_message(&mut reader)? {
        let (responses, should_exit) = server.handle_message(&msg);
        for resp in responses {
            write_lsp_message(&mut writer, &resp)?;
        }
        if should_exit {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(v: Value) -> Vec<u8> {
        let body = serde_json::to_vec(&v).unwrap();
        let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        out.extend(body);
        out
    }

    #[test]
    fn lsp_stdio_round_trip_diagnostics_format_completion_hover() {
        let uri = "file:///tmp/demo.kino";
        let broken = "film \"Demo\" (fps: 24) {\nsequence S [0.0s..5.0s]{\nshot A [0.0s..5.0s]: camera(35mm,f/2.0);\n}\n}\n";
        let fixed = "film \"Demo\" (fps:24fps,color:ACEScg){\nsequence S [0.0s..5.0s]{\nshot A [0.0s..5.0s]: camera(35mm,f/2.0);\n}\n}\n";

        let mut input = Vec::new();
        input.extend(frame(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})));
        input.extend(frame(json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": uri, "text": broken } }
        })));
        input.extend(frame(json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": uri, "version": 2 },
                "contentChanges": [{ "text": fixed }]
            }
        })));
        input.extend(frame(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/formatting",
            "params": { "textDocument": { "uri": uri } }
        })));
        input.extend(frame(json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/completion",
            "params": { "textDocument": { "uri": uri }, "position": { "line": 0, "character": 4 } }
        })));
        input.extend(frame(json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/hover",
            "params": { "textDocument": { "uri": uri }, "position": { "line": 0, "character": 31 } }
        })));
        input.extend(frame(json!({"jsonrpc": "2.0", "id": 5, "method": "shutdown"})));
        input.extend(frame(json!({"jsonrpc": "2.0", "method": "exit"})));

        let mut output = Vec::new();
        run_stdio(Cursor::new(input), &mut output).expect("run_stdio should succeed");

        let mut out_reader = Cursor::new(output);
        let mut msgs = Vec::new();
        while let Some(m) = read_lsp_message(&mut out_reader).unwrap() {
            msgs.push(m);
        }

        assert_eq!(msgs[0]["id"], 1);
        assert_eq!(msgs[0]["result"]["serverInfo"]["name"], "kino-lsp");

        // didOpen publishes E_INVALID_PHYSICAL_UNIT diagnostic
        assert_eq!(msgs[1]["method"], "textDocument/publishDiagnostics");
        assert_eq!(
            msgs[1]["params"]["diagnostics"][0]["code"],
            "E_INVALID_PHYSICAL_UNIT"
        );

        // didChange clears diagnostics
        assert_eq!(msgs[2]["method"], "textDocument/publishDiagnostics");
        assert_eq!(msgs[2]["params"]["diagnostics"].as_array().unwrap().len(), 0);

        // formatting returns a TextEdit normalizing spacing
        assert_eq!(msgs[3]["id"], 2);
        let edits = msgs[3]["result"].as_array().unwrap();
        assert_eq!(edits.len(), 1);
        assert!(edits[0]["newText"].as_str().unwrap().contains("fps: 24fps"));

        // completion returns catalog items
        assert_eq!(msgs[4]["id"], 3);
        assert!(msgs[4]["result"]["items"].as_array().unwrap().len() >= 20);

        // hover on ACEScg returns markdown documentation
        assert_eq!(msgs[5]["id"], 4);
        assert!(msgs[5]["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("Academy Color Encoding System"));

        // shutdown returns null
        assert_eq!(msgs[6]["id"], 5);
        assert!(msgs[6]["result"].is_null());
    }
}
