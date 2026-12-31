use clap::{Parser, Subcommand, ValueEnum};
use kino_dag::{build_render_plan, RenderPlan};
use kino_diagnostic::{Diagnostic, DiagnosticReport};
use kino_lexer_parser::parse_source;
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
        } => cmd_check(&file, format, !allow_shot_gaps),
        Commands::Plan {
            file,
            out,
            emit_state,
            format,
        } => cmd_plan(&file, &out, emit_state, format),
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

fn cmd_check(file: &Path, format: OutputFormat, strict_shot_gaps: bool) -> ExitCode {
    let file_display = file.display().to_string();
    match compile_file(file, strict_shot_gaps) {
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
    let checked = match compile_file(file, true) {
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

fn cmd_emit_state(file: &Path, explicit_out: Option<&Path>) -> ExitCode {
    let checked = match compile_file(file, true) {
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
