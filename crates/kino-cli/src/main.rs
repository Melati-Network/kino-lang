use clap::{Parser, Subcommand, ValueEnum};
use kino_dag::{build_render_plan, diff_plans, NodeDiffStatus, RenderPlan};
use kino_diagnostic::{Diagnostic, DiagnosticReport};
use kino_fmt::format_source;
use kino_lexer_parser::parse_source;
use kino_previz::write_previz_bundle;
use kino_publish::{verify_lockstep, ReleaseLedger, WorkerArtifactManifest};
use kino_typecheck::{check_ast, CheckOptions, CheckedModule};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "kino",
    version,
    about = "KINO Deterministic Cinematic Compiler & Universal Dramatic Video CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Commands {
    /// Lex, parse, type-check physical units, timeline windows, fidelity, and continuity.
    Check {
        /// Path to the `.kino` source file.
        file: PathBuf,
        /// Output format (`text` or `json` for AI self-healing loops).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
        /// Allow gaps between consecutive sibling shots inside a sequence.
        #[arg(long, default_value_t = false)]
        allow_shot_gaps: bool,
        /// Fail with `E_MISSING_CANON_FILE` when referenced external canon files or imports are missing.
        #[arg(long, default_value_t = false)]
        strict_canon: bool,
    },
    /// Compile a `.kino` file into a deterministic, Merkle-hashed `render_plan.json`.
    Plan {
        /// Path to the `.kino` source file.
        file: PathBuf,
        /// Output path for `render_plan.json`.
        #[arg(long, short, default_value = "target/render_plan.json")]
        out: PathBuf,
        /// Also write the exported `.kino_state` snapshot if `export state -> "..."` is declared.
        #[arg(long, default_value_t = false)]
        emit_state: bool,
        /// Output format for compiler diagnostics on failure.
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Format a `.kino` file into KINO's canonical, minimal-token style.
    Fmt {
        /// Path to the `.kino` source file.
        file: PathBuf,
        /// Check whether the file is already canonically formatted without writing.
        #[arg(long, default_value_t = false)]
        check: bool,
        /// Overwrite the file in-place with canonical formatting.
        #[arg(long, short, default_value_t = false)]
        write: bool,
    },
    /// Compare two `render_plan.json` files to inspect cache hits vs invalidated DAG passes.
    Diff {
        /// Base (previous) `render_plan.json`.
        base: PathBuf,
        /// Next (updated) `render_plan.json`.
        next: PathBuf,
        /// Output format (`text` or `json`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Generate headless local previz bundle (`previz_manifest.json`, `storyboard.svg`, `previz_player.html`).
    Previz {
        /// Path to a `.kino` source file or pre-compiled `render_plan.json`.
        input: PathBuf,
        /// Output directory for previz artifacts.
        #[arg(long, short, default_value = "target/previz")]
        out: PathBuf,
        /// Output format (`text` or `json`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Emit only the `.kino_state` continuity snapshot for an episode.
    EmitState {
        /// Path to the `.kino` source file.
        file: PathBuf,
        /// Optional explicit output path (defaults to `export state -> "..."` path in source).
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Verify strict lockstep between a `render_plan.json` and a GPU worker artifact manifest.
    VerifyPublish {
        /// Path to compiled `render_plan.json`.
        #[arg(long)]
        plan: PathBuf,
        /// Path to worker artifact manifest JSON.
        #[arg(long)]
        manifest: PathBuf,
        /// Optional path to `release_ledger.json` to update on verification success.
        #[arg(long)]
        ledger: Option<PathBuf>,
        /// Output format (`text` or `json`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Check {
            file,
            format,
            allow_shot_gaps,
            strict_canon,
        } => cmd_check(&file, format, !allow_shot_gaps, strict_canon),
        Commands::Plan {
            file,
            out,
            emit_state,
            format,
        } => cmd_plan(&file, &out, emit_state, format),
        Commands::Fmt { file, check, write } => cmd_fmt(&file, check, write),
        Commands::Diff { base, next, format } => cmd_diff(&base, &next, format),
        Commands::Previz { input, out, format } => cmd_previz(&input, &out, format),
        Commands::EmitState { file, out } => cmd_emit_state(&file, out.as_deref()),
        Commands::VerifyPublish {
            plan,
            manifest,
            ledger,
            format,
        } => cmd_verify_publish(&plan, &manifest, ledger.as_deref(), format),
    }
}

fn compile_file(
    file: &Path,
    strict_shot_gaps: bool,
    strict_canon_files: bool,
) -> Result<CheckedModule, Vec<Diagnostic>> {
    let file_display = file.display().to_string();
    let source = std::fs::read_to_string(file).map_err(|err| {
        vec![Diagnostic::error(
            "E_IO_ERROR",
            kino_diagnostic::Span::new(&file_display, 1, 1),
            "io.read",
            "Check that the `.kino` file path exists and is readable.",
        )
        .with_message(format!("Failed to read `{file_display}`: {err}"))]
    })?;

    let ast = parse_source(&file_display, &source)?;
    let mut opts = CheckOptions {
        base_dir: file.parent().map(Path::to_path_buf),
        prev_state_override: None,
        strict_shot_gaps,
        strict_canon_files,
    };
    if opts
        .base_dir
        .as_ref()
        .is_some_and(|p| p.as_os_str().is_empty())
    {
        opts.base_dir = Some(PathBuf::from("."));
    }
    check_ast(&ast, &opts)
}

fn emit_report(report: &DiagnosticReport, format: OutputFormat) {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                report
                    .to_json_pretty()
                    .expect("DiagnosticReport serialization")
            );
        }
        OutputFormat::Text => {
            if report.is_ok() {
                println!("OK: {} passed all KINO compiler checks.", report.file);
            } else {
                for diag in &report.diagnostics {
                    eprintln!("{diag}");
                }
                eprintln!(
                    "COMPILE_ERROR: {} failed with {} error(s).",
                    report.file, report.error_count
                );
            }
        }
    }
}

fn cmd_check(
    file: &Path,
    format: OutputFormat,
    strict_shot_gaps: bool,
    strict_canon_files: bool,
) -> ExitCode {
    let file_display = file.display().to_string();
    match compile_file(file, strict_shot_gaps, strict_canon_files) {
        Ok(_) => {
            emit_report(&DiagnosticReport::ok(file_display), format);
            ExitCode::SUCCESS
        }
        Err(diags) => {
            emit_report(&DiagnosticReport::from_diagnostics(file_display, diags), format);
            ExitCode::FAILURE
        }
    }
}

fn cmd_plan(file: &Path, out: &Path, emit_state: bool, format: OutputFormat) -> ExitCode {
    let file_display = file.display().to_string();
    let checked = match compile_file(file, true, false) {
        Ok(m) => m,
        Err(diags) => {
            emit_report(&DiagnosticReport::from_diagnostics(file_display, diags), format);
            return ExitCode::FAILURE;
        }
    };

    let plan = build_render_plan(&checked);
    if let Err(err) = plan.save_to_path(out) {
        eprintln!("Failed to write render plan to '{}': {err}", out.display());
        return ExitCode::FAILURE;
    }

    if emit_state {
        if let Some(rel_state) = &plan.export_state_path {
            let state_path = file
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.join(rel_state))
                .unwrap_or_else(|| PathBuf::from(rel_state));
            if let Err(err) = plan.next_state_snapshot.save_to_path(&state_path) {
                eprintln!(
                    "Failed to write state snapshot to '{}': {err}",
                    state_path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    }

    match format {
        OutputFormat::Json => {
            let summary = serde_json::json!({
                "status": "OK",
                "plan_path": out.display().to_string(),
                "plan_hash": plan.plan_hash,
                "project_id": plan.project_id,
                "node_count": plan.nodes.len(),
                "targets": plan.targets.iter().map(|t| &t.aspect).collect::<Vec<_>>(),
            });
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        }
        OutputFormat::Text => {
            println!(
                "PLAN OK: {} -> {} (plan_hash={}, nodes={}, targets={})",
                plan.project_id,
                out.display(),
                &plan.plan_hash[..16],
                plan.nodes.len(),
                plan.targets.len()
            );
        }
    }
    ExitCode::SUCCESS
}

fn cmd_fmt(file: &Path, check_only: bool, write_in_place: bool) -> ExitCode {
    let file_display = file.display().to_string();
    let source = match std::fs::read_to_string(file) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed to read '{}': {err}", file_display);
            return ExitCode::FAILURE;
        }
    };
    let formatted = match format_source(&file_display, &source) {
        Ok(f) => f,
        Err(diags) => {
            emit_report(
                &DiagnosticReport::from_diagnostics(file_display, diags),
                OutputFormat::Text,
            );
            return ExitCode::FAILURE;
        }
    };

    if check_only {
        if formatted == source {
            println!("FMT OK: {} is canonically formatted.", file_display);
            return ExitCode::SUCCESS;
        } else {
            eprintln!(
                "FMT DIFF: {} is not canonically formatted. Run `kino fmt --write {}`.",
                file_display, file_display
            );
            return ExitCode::FAILURE;
        }
    }

    if write_in_place {
        if let Err(err) = std::fs::write(file, &formatted) {
            eprintln!("Failed to write '{}': {err}", file_display);
            return ExitCode::FAILURE;
        }
        println!("FMT OK: formatted {} in-place.", file_display);
    } else {
        print!("{formatted}");
    }
    ExitCode::SUCCESS
}

fn cmd_diff(base_path: &Path, next_path: &Path, format: OutputFormat) -> ExitCode {
    let base = match RenderPlan::load_from_path(base_path) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Failed to load base plan '{}': {err}", base_path.display());
            return ExitCode::FAILURE;
        }
    };
    let next = match RenderPlan::load_from_path(next_path) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Failed to load next plan '{}': {err}", next_path.display());
            return ExitCode::FAILURE;
        }
    };
    let diff = diff_plans(&base, &next);

    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&diff).unwrap());
        }
        OutputFormat::Text => {
            println!(
                "PLAN DIFF: root_changed={} | reused={} | invalidated={} | added={} | removed={} | cache_hit={:.1}%",
                diff.root_changed,
                diff.reused_count,
                diff.invalidated_count,
                diff.added_count,
                diff.removed_count,
                diff.cache_hit_ratio * 100.0
            );
            for node in &diff.nodes {
                let tag = match node.status {
                    NodeDiffStatus::Reused => "CACHE_HIT  ",
                    NodeDiffStatus::Invalidated => "INVALIDATED",
                    NodeDiffStatus::Added => "ADDED      ",
                    NodeDiffStatus::Removed => "REMOVED    ",
                };
                println!("  [{tag}] {}", node.id);
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_previz(input: &Path, out_dir: &Path, format: OutputFormat) -> ExitCode {
    let is_json = input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));

    let plan = if is_json {
        match RenderPlan::load_from_path(input) {
            Ok(p) => p,
            Err(err) => {
                eprintln!("Failed to load RenderPlan '{}': {err}", input.display());
                return ExitCode::FAILURE;
            }
        }
    } else {
        match compile_file(input, true, false) {
            Ok(checked) => build_render_plan(&checked),
            Err(diags) => {
                emit_report(
                    &DiagnosticReport::from_diagnostics(input.display().to_string(), diags),
                    format,
                );
                return ExitCode::FAILURE;
            }
        }
    };

    match write_previz_bundle(&plan, out_dir) {
        Ok(bundle) => {
            match format {
                OutputFormat::Json => {
                    let payload = serde_json::json!({
                        "status": "OK",
                        "project_id": bundle.manifest.project_id,
                        "plan_hash": bundle.manifest.plan_hash,
                        "shots": bundle.manifest.shots.len(),
                        "targets": bundle.manifest.targets.iter().map(|t| &t.aspect_raw).collect::<Vec<_>>(),
                        "manifest_path": bundle.manifest_path.display().to_string(),
                        "storyboard_svg_path": bundle.storyboard_svg_path.display().to_string(),
                        "html_player_path": bundle.html_player_path.display().to_string(),
                    });
                    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
                }
                OutputFormat::Text => {
                    println!(
                        "PREVIZ OK: {} ({} shots × {} targets)",
                        bundle.manifest.project_id,
                        bundle.manifest.shots.len(),
                        bundle.manifest.targets.len()
                    );
                    println!("  manifest:   {}", bundle.manifest_path.display());
                    println!("  storyboard: {}", bundle.storyboard_svg_path.display());
                    println!("  player:     {}", bundle.html_player_path.display());
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Failed to write previz bundle: {err}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_emit_state(file: &Path, explicit_out: Option<&Path>) -> ExitCode {
    let checked = match compile_file(file, true, false) {
        Ok(m) => m,
        Err(diags) => {
            emit_report(
                &DiagnosticReport::from_diagnostics(file.display().to_string(), diags),
                OutputFormat::Text,
            );
            return ExitCode::FAILURE;
        }
    };
    let plan = build_render_plan(&checked);
    let out_path = if let Some(p) = explicit_out {
        p.to_path_buf()
    } else if let Some(rel) = &plan.export_state_path {
        file.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join(rel))
            .unwrap_or_else(|| PathBuf::from(rel))
    } else {
        eprintln!("No `export state -> \"...\"` declared in source and no `--out` specified.");
        return ExitCode::FAILURE;
    };

    if let Err(err) = plan.next_state_snapshot.save_to_path(&out_path) {
        eprintln!("Failed to write state snapshot: {err}");
        return ExitCode::FAILURE;
    }
    println!(
        "STATE OK: wrote {} (plan_hash={})",
        out_path.display(),
        &plan.plan_hash[..16]
    );
    ExitCode::SUCCESS
}

fn cmd_verify_publish(
    plan_path: &Path,
    manifest_path: &Path,
    ledger_path: Option<&Path>,
    format: OutputFormat,
) -> ExitCode {
    let plan = match RenderPlan::load_from_path(plan_path) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Failed to load RenderPlan '{}': {err}", plan_path.display());
            return ExitCode::FAILURE;
        }
    };
    let manifest: WorkerArtifactManifest = match std::fs::read_to_string(manifest_path)
        .and_then(|s| {
            serde_json::from_str(&s)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }) {
        Ok(m) => m,
        Err(err) => {
            eprintln!(
                "Failed to load worker manifest '{}': {err}",
                manifest_path.display()
            );
            return ExitCode::FAILURE;
        }
    };

    match verify_lockstep(&plan, &manifest) {
        Ok(()) => {
            if let Some(lp) = ledger_path {
                match ReleaseLedger::load_or_default(lp) {
                    Ok(mut ledger) => {
                        if let Err(diag) = ledger.check_not_duplicate(&manifest, &plan.source_file) {
                            emit_report(
                                &DiagnosticReport::from_diagnostics(
                                    manifest_path.display().to_string(),
                                    vec![diag],
                                ),
                                format,
                            );
                            return ExitCode::FAILURE;
                        }
                        ledger.record_verified(&manifest);
                        if let Err(err) = ledger.save(lp) {
                            eprintln!("Failed to save release ledger '{}': {err}", lp.display());
                            return ExitCode::FAILURE;
                        }
                    }
                    Err(err) => {
                        eprintln!("Failed to load release ledger '{}': {err}", lp.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            emit_report(&DiagnosticReport::ok(manifest_path.display().to_string()), format);
            ExitCode::SUCCESS
        }
        Err(diag) => {
            emit_report(
                &DiagnosticReport::from_diagnostics(
                    manifest_path.display().to_string(),
                    vec![diag],
                ),
                format,
            );
            ExitCode::FAILURE
        }
    }
}
