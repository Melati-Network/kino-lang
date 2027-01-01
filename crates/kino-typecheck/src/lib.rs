use kino_diagnostic::{codes, Diagnostic, Span};
use kino_lexer_parser::ast::*;
use kino_lexer_parser::token::{AspectRatio, PhysicalValue, Resolution, UnitKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Serializable continuity snapshot persisted as `.kino_state` between episodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeState {
    pub episode_id: String,
    pub armor_state: String,
    pub lighting_mood: String,
    pub timeline_end_ms: u64,
    #[serde(default)]
    pub custom_props: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_plan_hash: Option<String>,
}

impl EpisodeState {
    pub fn load_from_path(path: &Path, span: &Span) -> Result<Self, Diagnostic> {
        let content = std::fs::read_to_string(path).map_err(|err| {
            Diagnostic::error(
                codes::E_MISSING_STATE_FILE,
                span.clone(),
                format!("state_file:{}", path.display()),
                format!(
                    "Ensure the previous episode state snapshot exists at '{}' or run `kino emit-state` on the prior episode.",
                    path.display()
                ),
            )
            .with_message(format!("Failed to read state file '{}': {err}", path.display()))
        })?;
        serde_json::from_str(&content).map_err(|err| {
            Diagnostic::error(
                codes::E_INVALID_STATE_FILE,
                span.clone(),
                format!("state_file:{}", path.display()),
                "Fix the JSON format in the `.kino_state` file or regenerate it via `kino plan`.",
            )
            .with_message(format!(
                "Invalid JSON in state file '{}': {err}",
                path.display()
            ))
        })
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionSpec {
    pub entity: String,
    pub from_val: String,
    pub to_val: String,
    pub reason: Option<String>,
}

/// Verified check options allowing in-memory state overrides or filesystem resolution.
#[derive(Debug, Clone, Default)]
pub struct CheckOptions {
    /// Base directory for resolving relative `.kino_state` and canon file paths.
    pub base_dir: Option<PathBuf>,
    /// Optional explicit previous state override (useful for tests & AI self-healing loops).
    pub prev_state_override: Option<EpisodeState>,
    /// Require gaps between consecutive sibling shots inside a sequence to be zero.
    pub strict_shot_gaps: bool,
    /// Fail with `E_MISSING_CANON_FILE` when referenced external canon files or imports cannot be found.
    pub strict_canon_files: bool,
}

impl CheckOptions {
    pub fn with_base_dir(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: Some(base_dir.into()),
            prev_state_override: None,
            strict_shot_gaps: true,
            strict_canon_files: false,
        }
    }
}

/// Verified representation of a compiled `.kino` module, ready for DAG lowering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckedModule {
    pub file: String,
    pub project_id: String,
    pub kind: ProjectKind,
    pub fps: f64,
    pub color_space: String,
    pub target_duration_ms: Option<u64>,
    pub fidelity: Option<String>,
    pub canon_decls: Vec<CheckedCanon>,
    pub localization: Option<CheckedLocalization>,
    pub targets: Vec<CheckedTarget>,
    pub sources: Vec<CheckedSource>,
    pub dramaturgy: Vec<CheckedDramaturgy>,
    pub sequences: Vec<CheckedSequence>,
    pub prev_state: Option<EpisodeState>,
    pub next_state: EpisodeState,
    pub transitions: Vec<TransitionSpec>,
    pub export_state_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    Film,
    Episode,
    Standalone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedCanon {
    pub name: String,
    pub from_path: Option<String>,
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedLocalization {
    pub name: String,
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedTarget {
    pub name: String,
    pub aspect: String,
    pub resolution: Option<String>,
    pub framing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedSource {
    pub name: String,
    pub kind: String,
    pub uri: Option<String>,
    pub mode: Option<String>,
    pub source_range_ms: Option<(u64, u64)>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedDramaturgy {
    pub name: String,
    pub source_ref: String,
    pub fidelity: Option<String>,
    pub keep_facts: Option<bool>,
    pub config: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedSequence {
    pub name: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub from_ref: Option<String>,
    pub shots: Vec<CheckedShot>,
    pub props: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedShot {
    pub name: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub spec: BTreeMap<String, String>,
}

/// Validates a timeline range, returning its positive duration in milliseconds.
pub fn check_timeline_window(
    start_ms: i64,
    end_ms: i64,
    entity: &str,
    span: &Span,
) -> Result<u64, Diagnostic> {
    if start_ms < 0 || end_ms <= start_ms {
        return Err(Diagnostic::error(
            codes::E_INVALID_TIMELINE_RANGE,
            span.clone(),
            entity,
            "Ensure start_ms >= 0 and end_ms is strictly greater than start_ms.",
        )
        .with_found(format!("{start_ms}ms..{end_ms}ms"))
        .with_message(format!(
            "Invalid timeline window [{start_ms}ms .. {end_ms}ms]"
        )));
    }
    Ok((end_ms - start_ms) as u64)
}

/// Validates continuity between `prev` and `curr` episode states, honoring explicit transitions.
pub fn check_continuity(
    prev: Option<&EpisodeState>,
    curr: &EpisodeState,
    transitions: &[TransitionSpec],
    span: &Span,
) -> Result<(), Vec<Diagnostic>> {
    let Some(prev_state) = prev else {
        return Ok(());
    };
    let mut errors = Vec::new();

    check_field_continuity(
        "armor_state",
        &prev_state.armor_state,
        &curr.armor_state,
        &curr.episode_id,
        transitions,
        span,
        &mut errors,
    );
    check_field_continuity(
        "lighting_mood",
        &prev_state.lighting_mood,
        &curr.lighting_mood,
        &curr.episode_id,
        transitions,
        span,
        &mut errors,
    );

    for (key, prev_val) in &prev_state.custom_props {
        if let Some(curr_val) = curr.custom_props.get(key) {
            check_field_continuity(
                key,
                prev_val,
                curr_val,
                &curr.episode_id,
                transitions,
                span,
                &mut errors,
            );
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn check_field_continuity(
    field: &str,
    prev_val: &str,
    curr_val: &str,
    episode_id: &str,
    transitions: &[TransitionSpec],
    span: &Span,
    errors: &mut Vec<Diagnostic>,
) {
    if prev_val == curr_val {
        return;
    }
    // Check if an explicit transition explains the change.
    let valid_transition = transitions.iter().any(|t| {
        t.entity == field && t.from_val == prev_val && t.to_val == curr_val
    });
    if valid_transition {
        return;
    }
    errors.push(
        Diagnostic::error(
            codes::E_CONTINUITY_MISMATCH,
            span.clone(),
            format!("{episode_id}.{field}"),
            format!(
                "Inherit {field} = \"{prev_val}\" from PrevState or add `transition {field} from \"{prev_val}\" to \"{curr_val}\" reason \"...\"`."
            ),
        )
        .with_expected(prev_val)
        .with_found(curr_val)
        .with_message(format!(
            "Continuity mismatch on `{field}`: previous state was `{prev_val}`, current episode declares `{curr_val}` without an explicit transition."
        )),
    );
}

/// Type-check an entire parsed `SceneAst` (physical units, timelines, fidelity, and continuity).
pub fn check_ast(ast: &SceneAst, opts: &CheckOptions) -> Result<CheckedModule, Vec<Diagnostic>> {
    let mut checker = TypeChecker::new(ast, opts);
    checker.run()
}

struct TypeChecker<'a> {
    ast: &'a SceneAst,
    opts: &'a CheckOptions,
    errors: Vec<Diagnostic>,
    state_imports: BTreeMap<String, (String, Span)>,
    canon_decls: Vec<CheckedCanon>,
    localization: Option<CheckedLocalization>,
    targets: Vec<CheckedTarget>,
    visited_canon_files: BTreeSet<PathBuf>,
    imported_canon_entities: BTreeMap<String, BTreeSet<String>>,
}

impl<'a> TypeChecker<'a> {
    fn new(ast: &'a SceneAst, opts: &'a CheckOptions) -> Self {
        let mut visited_canon_files = BTreeSet::new();
        let current_path = Path::new(&ast.file);
        if let Ok(canon) = std::fs::canonicalize(current_path) {
            visited_canon_files.insert(canon);
        } else {
            visited_canon_files.insert(current_path.to_path_buf());
        }
        Self {
            ast,
            opts,
            errors: Vec::new(),
            state_imports: BTreeMap::new(),
            canon_decls: Vec::new(),
            localization: None,
            targets: Vec::new(),
            visited_canon_files,
            imported_canon_entities: BTreeMap::new(),
        }
    }

    fn run(&mut self) -> Result<CheckedModule, Vec<Diagnostic>> {
        // Pass 1: Validate all physical values in the arena for range sanity.
        for expr in &self.ast.exprs {
            if let ExprKind::Physical(pv) = &expr.kind {
                self.validate_physical_bounds(pv, "literal", &expr.span);
            }
        }

        // Pass 2: Collect top-level imports, canon, localization, master_targets.
        let local_canon_names: BTreeSet<String> = self
            .ast
            .items
            .iter()
            .filter_map(|item| match item {
                TopLevelItem::Canon(c) => Some(c.name.clone()),
                _ => None,
            })
            .collect();

        for item in &self.ast.items {
            match item {
                TopLevelItem::Import(ImportDecl::State { path, alias, span }) => {
                    self.state_imports
                        .insert(alias.clone(), (path.clone(), span.clone()));
                }
                TopLevelItem::Import(ImportDecl::Module { path, span, .. }) => {
                    self.resolve_module_import(path, span, &local_canon_names);
                }
                TopLevelItem::Canon(c) => {
                    self.check_prop_list(&c.props);
                    self.process_canon_decl(c);
                }
                TopLevelItem::Localization(loc) => {
                    self.check_prop_list(&loc.props);
                    self.localization = Some(CheckedLocalization {
                        name: loc.name.clone(),
                        props: self.props_to_map(&loc.props),
                    });
                }
                TopLevelItem::MasterTargets(mt) => {
                    self.check_prop_list(&mt.props);
                    for prop in &mt.props {
                        self.targets.push(self.extract_target(prop));
                    }
                }
                _ => {}
            }
        }

        // Pass 3: Check primary project container (Film, Episode, or top-level Sequences).
        let mut module: Option<CheckedModule> = None;
        let mut standalone_sequences: Vec<SequenceDecl> = Vec::new();

        for item in &self.ast.items {
            match item {
                TopLevelItem::Film(film) => {
                    module = Some(self.check_film(film));
                }
                TopLevelItem::Episode(ep) => {
                    module = Some(self.check_episode(ep));
                }
                TopLevelItem::Sequence(seq) => {
                    standalone_sequences.push(seq.clone());
                }
                _ => {}
            }
        }

        let checked = if let Some(m) = module {
            m
        } else {
            let sequences = self.check_sequences(&standalone_sequences, None);
            let timeline_end_ms = sequences.iter().map(|s| s.end_ms).max().unwrap_or(0);
            CheckedModule {
                file: self.ast.file.clone(),
                project_id: Path::new(&self.ast.file)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("kino_project")
                    .to_string(),
                kind: ProjectKind::Standalone,
                fps: 24.0,
                color_space: "ACEScg".to_string(),
                target_duration_ms: None,
                fidelity: None,
                canon_decls: self.canon_decls.clone(),
                localization: self.localization.clone(),
                targets: self.targets.clone(),
                sources: Vec::new(),
                dramaturgy: Vec::new(),
                sequences,
                prev_state: None,
                next_state: EpisodeState {
                    episode_id: "standalone".to_string(),
                    armor_state: "Default".to_string(),
                    lighting_mood: "Default".to_string(),
                    timeline_end_ms,
                    custom_props: BTreeMap::new(),
                    source_plan_hash: None,
                },
                transitions: Vec::new(),
                export_state_path: None,
            }
        };

        if self.errors.is_empty() {
            Ok(checked)
        } else {
            Err(std::mem::take(&mut self.errors))
        }
    }

    fn check_film(&mut self, film: &FilmDecl) -> CheckedModule {
        self.check_arg_list(&film.params);
        let fps = self.extract_fps_arg(&film.params).unwrap_or(24.0);
        let color_space = self
            .extract_ident_or_str_arg(&film.params, "color")
            .unwrap_or_else(|| "ACEScg".to_string());
        let target_duration_ms = self.extract_duration_arg(&film.params, "target_duration");

        if let Some(format_ar) = self.extract_aspect_arg(&film.params, "format") {
            if self.targets.is_empty() {
                self.targets.push(CheckedTarget {
                    name: "primary".to_string(),
                    aspect: format_ar.raw,
                    resolution: None,
                    framing: None,
                });
            }
        }

        self.check_body(
            &film.title,
            ProjectKind::Film,
            fps,
            color_space,
            target_duration_ms,
            None,
            &film.body,
            &film.span,
        )
    }

    fn check_episode(&mut self, ep: &EpisodeDecl) -> CheckedModule {
        self.check_arg_list(&ep.params);
        let fps = self.extract_fps_arg(&ep.params).unwrap_or(24.0);
        let color_space = self
            .extract_ident_or_str_arg(&ep.params, "color")
            .unwrap_or_else(|| "ACEScg".to_string());
        let target_duration_ms = self.extract_duration_arg(&ep.params, "target_duration");

        let prev_state = if let Some(override_state) = &self.opts.prev_state_override {
            Some(override_state.clone())
        } else if let Some(alias) = &ep.requires_continuity {
            if let Some((rel_path, import_span)) = self.state_imports.get(alias).cloned() {
                let full_path = self.resolve_path(&rel_path);
                match EpisodeState::load_from_path(&full_path, &import_span) {
                    Ok(st) => Some(st),
                    Err(diag) => {
                        self.errors.push(diag);
                        None
                    }
                }
            } else {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_MISSING_STATE_FILE,
                        ep.span.clone(),
                        format!("{}.requires_continuity", ep.name),
                        format!(
                            "Add `import state from \"prev.kino_state\" as {alias}` at the top of the file."
                        ),
                    )
                    .with_found(alias.clone()),
                );
                None
            }
        } else {
            None
        };

        self.check_body(
            &ep.name,
            ProjectKind::Episode,
            fps,
            color_space,
            target_duration_ms,
            prev_state,
            &ep.body,
            &ep.span,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn check_body(
        &mut self,
        project_id: &str,
        kind: ProjectKind,
        fps: f64,
        color_space: String,
        target_duration_ms: Option<u64>,
        prev_state: Option<EpisodeState>,
        body: &[StmtId],
        owner_span: &Span,
    ) -> CheckedModule {
        let mut sources = Vec::new();
        let mut dramaturgy = Vec::new();
        let mut raw_sequences = Vec::new();
        let mut transitions = Vec::new();
        let mut state_props: BTreeMap<String, String> = BTreeMap::new();
        let mut state_span: Option<Span> = None;
        let mut export_state_path: Option<String> = None;
        let mut fidelity: Option<String> = None;

        for &stmt_id in body {
            let stmt = self.ast.stmt(stmt_id);
            match &stmt.kind {
                StmtKind::Source { name, init, config } => {
                    self.check_expr_calls(*init);
                    self.check_prop_list(config);
                    let src = self.extract_source(name, *init, config);
                    if let Some(m) = &src.mode {
                        if fidelity.is_none() {
                            fidelity = Some(m.clone());
                        }
                    }
                    self.check_fidelity_props(config, &stmt.span, name);
                    sources.push(src);
                }
                StmtKind::Dramaturgy { name, init, config } => {
                    self.check_expr_calls(*init);
                    self.check_prop_list(config);
                    let d = self.extract_dramaturgy(name, *init, config);
                    if let Some(f) = &d.fidelity {
                        fidelity = Some(f.clone());
                    }
                    self.check_fidelity_props(config, &stmt.span, name);
                    dramaturgy.push(d);
                }
                StmtKind::AdaptWindow { name, init, config } => {
                    self.check_expr_calls(*init);
                    self.check_prop_list(config);
                    let src = self.extract_adapt_window(name, *init, config);
                    sources.push(src);
                }
                StmtKind::Canon(c) => {
                    self.check_prop_list(&c.props);
                    self.process_canon_decl(c);
                }
                StmtKind::Sequence(seq) => {
                    raw_sequences.push(seq.clone());
                }
                StmtKind::State { props } => {
                    self.check_prop_list(props);
                    state_span = Some(stmt.span.clone());
                    for p in props {
                        state_props.insert(p.key.clone(), self.format_expr(p.value));
                    }
                }
                StmtKind::Transition {
                    entity,
                    from_val,
                    to_val,
                    reason,
                } => {
                    transitions.push(TransitionSpec {
                        entity: entity.clone(),
                        from_val: from_val.clone(),
                        to_val: to_val.clone(),
                        reason: reason.clone(),
                    });
                }
                StmtKind::ExportState { path } => {
                    export_state_path = Some(path.clone());
                }
                StmtKind::Property(prop) => {
                    self.check_prop(prop);
                }
                StmtKind::Shot { .. } => {}
            }
        }

        let sequences = self.check_sequences(&raw_sequences, target_duration_ms);
        let timeline_end_ms = sequences
            .iter()
            .map(|s| s.end_ms)
            .max()
            .or(target_duration_ms)
            .unwrap_or(0);

        // Build current EpisodeState inheriting omitted fields from PrevState when present.
        let armor_state = state_props
            .remove("armor_state")
            .or_else(|| prev_state.as_ref().map(|p| p.armor_state.clone()))
            .unwrap_or_else(|| "Default".to_string());
        let lighting_mood = state_props
            .remove("lighting_mood")
            .or_else(|| prev_state.as_ref().map(|p| p.lighting_mood.clone()))
            .unwrap_or_else(|| "Default".to_string());

        let mut custom_props = prev_state
            .as_ref()
            .map(|p| p.custom_props.clone())
            .unwrap_or_default();
        for (k, v) in state_props {
            custom_props.insert(k, v);
        }

        let next_state = EpisodeState {
            episode_id: project_id.to_string(),
            armor_state,
            lighting_mood,
            timeline_end_ms,
            custom_props,
            source_plan_hash: None,
        };

        let continuity_span = state_span.as_ref().unwrap_or(owner_span);
        if let Err(mut continuity_errs) =
            check_continuity(prev_state.as_ref(), &next_state, &transitions, continuity_span)
        {
            self.errors.append(&mut continuity_errs);
        }

        CheckedModule {
            file: self.ast.file.clone(),
            project_id: project_id.to_string(),
            kind,
            fps,
            color_space,
            target_duration_ms,
            fidelity,
            canon_decls: self.canon_decls.clone(),
            localization: self.localization.clone(),
            targets: self.targets.clone(),
            sources,
            dramaturgy,
            sequences,
            prev_state,
            next_state,
            transitions,
            export_state_path,
        }
    }

    fn check_sequences(
        &mut self,
        raw_sequences: &[SequenceDecl],
        target_duration_ms: Option<u64>,
    ) -> Vec<CheckedSequence> {
        let mut checked = Vec::new();
        let mut windows: Vec<(String, u64, u64, Span)> = Vec::new();

        for seq in raw_sequences {
            let start_ms = self.expect_duration_ms(seq.range.start, &format!("{}.start", seq.name));
            let end_ms = self.expect_duration_ms(seq.range.end, &format!("{}.end", seq.name));

            let (valid_start, valid_end) = match (start_ms, end_ms) {
                (Some(s), Some(e)) => {
                    match check_timeline_window(s, e, &format!("sequence.{}", seq.name), &seq.range.span) {
                        Ok(_) => (s as u64, e as u64),
                        Err(diag) => {
                            self.errors.push(diag);
                            continue;
                        }
                    }
                }
                _ => continue,
            };

            if let Some(target_ms) = target_duration_ms {
                if valid_end > target_ms {
                    self.errors.push(
                        Diagnostic::error(
                            codes::E_TIMELINE_EXCEEDS_TARGET,
                            seq.range.span.clone(),
                            format!("sequence.{}", seq.name),
                            format!(
                                "Trim sequence `{}` end time to <= {}ms or increase `target_duration`.",
                                seq.name, target_ms
                            ),
                        )
                        .with_expected(format!("<= {target_ms}ms"))
                        .with_found(format!("{valid_end}ms")),
                    );
                }
            }

            windows.push((seq.name.clone(), valid_start, valid_end, seq.range.span.clone()));

            let seq_duration_ms = valid_end - valid_start;
            let mut shots = Vec::new();
            let mut shot_windows: Vec<(String, u64, u64, Span)> = Vec::new();
            let mut seq_props = BTreeMap::new();

            for &stmt_id in &seq.body {
                let stmt = self.ast.stmt(stmt_id);
                match &stmt.kind {
                    StmtKind::Property(prop) => {
                        self.check_prop(prop);
                        seq_props.insert(prop.key.clone(), self.format_expr(prop.value));
                    }
                    StmtKind::Shot { name, range, body } => {
                        let s_start = self.expect_duration_ms(range.start, &format!("{name}.start"));
                        let s_end = self.expect_duration_ms(range.end, &format!("{name}.end"));

                        if let (Some(ss), Some(se)) = (s_start, s_end) {
                            match check_timeline_window(
                                ss,
                                se,
                                &format!("shot.{}.{}", seq.name, name),
                                &range.span,
                            ) {
                                Ok(_) => {
                                    let ss_u = ss as u64;
                                    let se_u = se as u64;
                                    if se_u > seq_duration_ms {
                                        self.errors.push(
                                            Diagnostic::error(
                                                codes::E_TIMELINE_EXCEEDS_TARGET,
                                                range.span.clone(),
                                                format!("shot.{}.{}", seq.name, name),
                                                format!(
                                                    "Shot `{name}` ends at {se_u}ms which exceeds sequence `{}` duration ({seq_duration_ms}ms).",
                                                    seq.name
                                                ),
                                            )
                                            .with_expected(format!("<= {seq_duration_ms}ms"))
                                            .with_found(format!("{se_u}ms")),
                                        );
                                    }
                                    shot_windows.push((name.clone(), ss_u, se_u, range.span.clone()));

                                    let mut spec = BTreeMap::new();
                                    match body {
                                        ShotBody::Expr(expr_id) => {
                                            self.check_expr_calls(*expr_id);
                                            spec.insert("expr".to_string(), self.format_expr(*expr_id));
                                        }
                                        ShotBody::Block(props) => {
                                            self.check_prop_list(props);
                                            for p in props {
                                                spec.insert(p.key.clone(), self.format_expr(p.value));
                                            }
                                        }
                                    }
                                    shots.push(CheckedShot {
                                        name: name.clone(),
                                        start_ms: ss_u,
                                        end_ms: se_u,
                                        spec,
                                    });
                                }
                                Err(diag) => self.errors.push(diag),
                            }
                        }
                    }
                    _ => {}
                }
            }

            // Check sibling shot overlaps & gaps inside this sequence.
            shot_windows.sort_by_key(|(_, s, e, _)| (*s, *e));
            for pair in shot_windows.windows(2) {
                let (prev_name, _, prev_end, _) = &pair[0];
                let (curr_name, curr_start, _, curr_span) = &pair[1];
                if curr_start < prev_end {
                    self.errors.push(
                        Diagnostic::error(
                            codes::E_TIMELINE_OVERLAP,
                            curr_span.clone(),
                            format!("shot.{}.{}", seq.name, curr_name),
                            format!(
                                "Shift `{curr_name}` start time to >= {prev_end}ms so it does not overlap `{prev_name}`."
                            ),
                        )
                        .with_expected(format!(">= {prev_end}ms"))
                        .with_found(format!("{curr_start}ms")),
                    );
                } else if self.opts.strict_shot_gaps && curr_start > prev_end {
                    self.errors.push(
                        Diagnostic::error(
                            codes::E_TIMELINE_GAP,
                            curr_span.clone(),
                            format!("shot.{}.{}", seq.name, curr_name),
                            format!(
                                "Align `{curr_name}` start time to {prev_end}ms or extend `{prev_name}` to {curr_start}ms to eliminate timeline gap."
                            ),
                        )
                        .with_expected(format!("{prev_end}ms"))
                        .with_found(format!("{curr_start}ms")),
                    );
                }
            }

            checked.push(CheckedSequence {
                name: seq.name.clone(),
                start_ms: valid_start,
                end_ms: valid_end,
                from_ref: seq.from_expr.map(|id| self.format_expr(id)),
                shots,
                props: seq_props,
            });
        }

        // Check overlaps between sibling sequences.
        windows.sort_by_key(|(_, s, e, _)| (*s, *e));
        for pair in windows.windows(2) {
            let (prev_name, _, prev_end, _) = &pair[0];
            let (curr_name, curr_start, _, curr_span) = &pair[1];
            if curr_start < prev_end {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_TIMELINE_OVERLAP,
                        curr_span.clone(),
                        format!("sequence.{curr_name}"),
                        format!(
                            "Start sequence `{curr_name}` at >= {prev_end}ms so it does not overlap `{prev_name}`."
                        ),
                    )
                    .with_expected(format!(">= {prev_end}ms"))
                    .with_found(format!("{curr_start}ms")),
                );
            }
        }

        checked
    }

    fn check_prop_list(&mut self, props: &[Prop]) {
        for p in props {
            self.check_prop(p);
        }
    }

    fn check_prop(&mut self, prop: &Prop) {
        self.check_named_domain_value(&prop.key, prop.value, &prop.span);
        self.check_expr_calls(prop.value);
    }

    fn check_arg_list(&mut self, args: &[Arg]) {
        for arg in args {
            if let Some(name) = &arg.name {
                self.check_named_domain_value(name, arg.value, &arg.span);
            }
            self.check_expr_calls(arg.value);
        }
    }

    fn check_expr_calls(&mut self, expr_id: ExprId) {
        let expr = self.ast.expr(expr_id).clone();
        match expr.kind {
            ExprKind::Call { callee, args } => {
                self.check_expr_calls(callee);
                self.check_arg_list(&args);
            }
            ExprKind::Array(elems) => {
                for el in elems {
                    self.check_expr_calls(el);
                }
            }
            ExprKind::Range { start, end } => {
                self.check_expr_calls(start);
                self.check_expr_calls(end);
                // If both are durations, verify range ordering
                if let (
                    ExprKind::Physical(ps),
                    ExprKind::Physical(pe),
                ) = (&self.ast.expr(start).kind, &self.ast.expr(end).kind)
                {
                    if ps.unit.is_duration() && pe.unit.is_duration() {
                        if let (Some(s_ms), Some(e_ms)) = (ps.to_ms(), pe.to_ms()) {
                            if let Err(diag) =
                                check_timeline_window(s_ms, e_ms, "range", &expr.span)
                            {
                                self.errors.push(diag);
                            }
                        }
                    }
                }
            }
            ExprKind::BlockValue { base, props } => {
                self.check_expr_calls(base);
                self.check_prop_list(&props);
            }
            ExprKind::Member { object, .. } => self.check_expr_calls(object),
            ExprKind::Index { object, index } => {
                self.check_expr_calls(object);
                self.check_expr_calls(index);
            }
            _ => {}
        }
    }

    fn check_named_domain_value(&mut self, key: &str, expr_id: ExprId, span: &Span) {
        let expr = self.ast.expr(expr_id);
        match key {
            "lens" | "focal_length" => {
                self.require_unit(key, expr, &[UnitKind::LengthMm], "e.g. `35mm` or `85mm`", span);
            }
            "fps" => {
                self.require_unit(key, expr, &[UnitKind::Fps], "e.g. `24fps` or `60fps`", span);
            }
            "target_duration" | "target" | "duration" => {
                self.require_unit(
                    key,
                    expr,
                    &[UnitKind::DurationMs, UnitKind::DurationS],
                    "e.g. `90s` or `450ms`",
                    span,
                );
            }
            "temp" | "color_temp" => {
                self.require_unit(key, expr, &[UnitKind::Kelvin], "e.g. `4800K` or `5600K`", span);
            }
            "loudness" => {
                self.require_unit(key, expr, &[UnitKind::LoudnessLufs], "e.g. `-14LUFS`", span);
            }
            "true_peak" | "peak" => {
                self.require_unit(key, expr, &[UnitKind::TruePeakDbtp], "e.g. `-1.0dBTP`", span);
            }
            "exposure" => {
                self.require_unit(key, expr, &[UnitKind::ExposureEv], "e.g. `+1.5EV`", span);
            }
            "aperture" => {
                self.require_unit(key, expr, &[UnitKind::ApertureF], "e.g. `f/1.8`", span);
            }
            "height" => {
                self.require_unit(
                    key,
                    expr,
                    &[UnitKind::LengthM, UnitKind::LengthCm, UnitKind::LengthMm],
                    "e.g. `1.6m` or `188cm`",
                    span,
                );
            }
            "speed" => {
                self.require_unit(key, expr, &[UnitKind::SpeedMps], "e.g. `4.5m/s`", span);
            }
            "angle" | "shutter_angle" => {
                self.require_unit(key, expr, &[UnitKind::AngleDeg], "e.g. `180deg`", span);
            }
            "sample_rate" => {
                self.require_unit(
                    key,
                    expr,
                    &[UnitKind::FrequencyKhz, UnitKind::FrequencyHz],
                    "e.g. `48kHz`",
                    span,
                );
            }
            "stabilization" | "lead_room" => {
                if let ExprKind::Number(n) = expr.kind {
                    if !(0.0..=1.0).contains(&n) {
                        self.errors.push(
                            Diagnostic::error(
                                codes::E_OUT_OF_RANGE_VALUE,
                                expr.span.clone(),
                                format!("param.{key}"),
                                format!("Set `{key}` to a normalized float between 0.0 and 1.0."),
                            )
                            .with_expected("0.0..=1.0")
                            .with_found(format!("{n}")),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    fn require_unit(
        &mut self,
        key: &str,
        expr: &ExprNode,
        allowed: &[UnitKind],
        example: &str,
        _parent_span: &Span,
    ) {
        let allowed_str = allowed
            .iter()
            .map(|u| u.symbol())
            .collect::<Vec<_>>()
            .join(" | ");
        match &expr.kind {
            ExprKind::Physical(pv) if allowed.contains(&pv.unit) => {}
            ExprKind::Physical(pv) => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_INVALID_PHYSICAL_UNIT,
                        expr.span.clone(),
                        format!("unit.{key}"),
                        format!("Change `{key}` to use unit `{allowed_str}` ({example})."),
                    )
                    .with_expected(allowed_str)
                    .with_found(pv.to_string()),
                );
            }
            ExprKind::Number(n) => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_INVALID_PHYSICAL_UNIT,
                        expr.span.clone(),
                        format!("unit.{key}"),
                        format!("Attach a mandatory physical unit `{allowed_str}` to `{key}` ({example})."),
                    )
                    .with_expected(allowed_str)
                    .with_found(format!("{n} (unitless)")),
                );
            }
            _ => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_INVALID_PHYSICAL_UNIT,
                        expr.span.clone(),
                        format!("unit.{key}"),
                        format!("Provide a physical literal with unit `{allowed_str}` ({example})."),
                    )
                    .with_expected(allowed_str),
                );
            }
        }
    }

    fn validate_physical_bounds(&mut self, pv: &PhysicalValue, entity: &str, span: &Span) {
        let invalid = match pv.unit {
            UnitKind::Fps => !(pv.value > 0.0 && pv.value <= 240.0),
            UnitKind::LengthMm => pv.value <= 0.0,
            UnitKind::ApertureF => !(pv.value > 0.0 && pv.value <= 64.0),
            UnitKind::Kelvin => !(1000.0..=20000.0).contains(&pv.value),
            UnitKind::LoudnessLufs => !(-70.0..=0.0).contains(&pv.value),
            UnitKind::TruePeakDbtp => pv.value > 0.0,
            UnitKind::ExposureEv => !(-12.0..=12.0).contains(&pv.value),
            UnitKind::FrequencyKhz | UnitKind::FrequencyHz => pv.value <= 0.0,
            _ => false,
        };
        if invalid {
            self.errors.push(
                Diagnostic::error(
                    codes::E_OUT_OF_RANGE_VALUE,
                    span.clone(),
                    format!("{entity}.{}", pv.unit.symbol()),
                    format!("Use a physically realistic value for unit `{}`.", pv.unit.symbol()),
                )
                .with_found(pv.to_string()),
            );
        }
    }

    fn check_fidelity_props(&mut self, props: &[Prop], span: &Span, owner: &str) {
        let mut mode: Option<String> = None;
        let mut keep_facts: Option<bool> = None;
        for p in props {
            if p.key == "mode" || p.key == "fidelity" {
                mode = Some(self.format_expr(p.value));
            }
            if p.key == "keep_facts" {
                if let ExprKind::Bool(b) = self.ast.expr(p.value).kind {
                    keep_facts = Some(b);
                }
            }
        }
        if let (Some(m), Some(false)) = (mode, keep_facts) {
            if m == "Editorial_FactLock" || m == "Strict_Doc" {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_FIDELITY_VIOLATION,
                        span.clone(),
                        format!("{owner}.fidelity"),
                        format!(
                            "Set `keep_facts: true` when using `{m}`, or switch fidelity to `Stylized_Cinema` / `Cinema_Reinvent`."
                        ),
                    )
                    .with_expected("keep_facts: true")
                    .with_found("keep_facts: false"),
                );
            }
        }
    }

    fn expect_duration_ms(&mut self, expr_id: ExprId, entity: &str) -> Option<i64> {
        let expr = self.ast.expr(expr_id);
        if let ExprKind::Physical(pv) = &expr.kind {
            if let Some(ms) = pv.to_ms() {
                return Some(ms);
            }
        }
        self.errors.push(
            Diagnostic::error(
                codes::E_INVALID_PHYSICAL_UNIT,
                expr.span.clone(),
                entity,
                "Timeline bounds must use a duration physical unit (`s` or `ms`, e.g. `0.0s .. 14.0s`).",
            )
            .with_expected("ms | s")
            .with_found(self.format_expr(expr_id)),
        );
        None
    }

    fn extract_fps_arg(&self, args: &[Arg]) -> Option<f64> {
        for arg in args {
            if arg.name.as_deref() == Some("fps") {
                if let ExprKind::Physical(pv) = &self.ast.expr(arg.value).kind {
                    if pv.unit == UnitKind::Fps {
                        return Some(pv.value);
                    }
                }
            }
        }
        None
    }

    fn extract_duration_arg(&self, args: &[Arg], key: &str) -> Option<u64> {
        for arg in args {
            if arg.name.as_deref() == Some(key) {
                if let ExprKind::Physical(pv) = &self.ast.expr(arg.value).kind {
                    if let Some(ms) = pv.to_ms() {
                        if ms > 0 {
                            return Some(ms as u64);
                        }
                    }
                }
            }
        }
        None
    }

    fn extract_aspect_arg(&self, args: &[Arg], key: &str) -> Option<AspectRatio> {
        for arg in args {
            if arg.name.as_deref() == Some(key) {
                if let ExprKind::AspectRatio(ar) = &self.ast.expr(arg.value).kind {
                    return Some(ar.clone());
                }
            }
        }
        None
    }

    fn extract_ident_or_str_arg(&self, args: &[Arg], key: &str) -> Option<String> {
        for arg in args {
            if arg.name.as_deref() == Some(key) {
                return Some(self.format_expr(arg.value));
            }
        }
        None
    }

    fn extract_target(&self, prop: &Prop) -> CheckedTarget {
        let mut aspect = "16:9".to_string();
        let mut resolution = None;
        let mut framing = None;

        if let ExprKind::Call { args, .. } = &self.ast.expr(prop.value).kind {
            for arg in args {
                match arg.name.as_deref() {
                    Some("aspect") => {
                        if let ExprKind::AspectRatio(ar) = &self.ast.expr(arg.value).kind {
                            aspect = ar.raw.clone();
                        }
                    }
                    Some("res") | Some("resolution") => {
                        if let ExprKind::Resolution(Resolution { width, height }) =
                            &self.ast.expr(arg.value).kind
                        {
                            resolution = Some(format!("{width}x{height}"));
                        }
                    }
                    Some("framing") => {
                        framing = Some(self.format_expr(arg.value));
                    }
                    _ => {}
                }
            }
        }
        CheckedTarget {
            name: prop.key.clone(),
            aspect,
            resolution,
            framing,
        }
    }

    fn extract_source(&self, name: &str, init: ExprId, config: &[Prop]) -> CheckedSource {
        let mut kind = "ingest".to_string();
        let mut uri = None;
        if let ExprKind::Call { callee, args } = &self.ast.expr(init).kind {
            kind = self.format_expr(*callee);
            if let Some(first) = args.first() {
                if let ExprKind::StringLit(s) = &self.ast.expr(first.value).kind {
                    uri = Some(s.clone());
                }
            }
            for arg in args {
                if arg.name.as_deref() == Some("article") {
                    if let ExprKind::StringLit(s) = &self.ast.expr(arg.value).kind {
                        uri = Some(s.clone());
                    }
                }
            }
        }
        let cfg = self.props_to_map(config);
        let mode = cfg.get("mode").cloned();
        CheckedSource {
            name: name.to_string(),
            kind,
            uri,
            mode,
            source_range_ms: None,
            config: cfg,
        }
    }

    fn extract_adapt_window(&self, name: &str, init: ExprId, config: &[Prop]) -> CheckedSource {
        let mut source_range_ms = None;
        let kind = self.format_expr(init);
        if let ExprKind::Call { args, .. } = &self.ast.expr(init).kind {
            if let Some(first) = args.first() {
                if let ExprKind::Range { start, end } = &self.ast.expr(first.value).kind {
                    if let (ExprKind::Physical(ps), ExprKind::Physical(pe)) =
                        (&self.ast.expr(*start).kind, &self.ast.expr(*end).kind)
                    {
                        if let (Some(s), Some(e)) = (ps.to_ms(), pe.to_ms()) {
                            if s >= 0 && e > s {
                                source_range_ms = Some((s as u64, e as u64));
                            }
                        }
                    }
                }
            }
        }
        CheckedSource {
            name: name.to_string(),
            kind: "adapt_window".to_string(),
            uri: Some(kind),
            mode: Some("Wayang_Marathon_Slice".to_string()),
            source_range_ms,
            config: self.props_to_map(config),
        }
    }

    fn extract_dramaturgy(&self, name: &str, init: ExprId, config: &[Prop]) -> CheckedDramaturgy {
        let cfg = self.props_to_map(config);
        let fidelity = cfg.get("fidelity").cloned();
        let keep_facts = config.iter().find_map(|p| {
            if p.key == "keep_facts" {
                if let ExprKind::Bool(b) = self.ast.expr(p.value).kind {
                    return Some(b);
                }
            }
            None
        });
        CheckedDramaturgy {
            name: name.to_string(),
            source_ref: self.format_expr(init),
            fidelity,
            keep_facts,
            config: cfg,
        }
    }

    fn lower_canon(&self, c: &CanonDecl) -> CheckedCanon {
        CheckedCanon {
            name: c.name.clone(),
            from_path: c.from_path.clone(),
            props: self.props_to_map(&c.props),
        }
    }

    fn merge_canon_decl(&mut self, canon: CheckedCanon) {
        if let Some(existing) = self.canon_decls.iter_mut().find(|c| c.name == canon.name) {
            *existing = canon;
        } else {
            self.canon_decls.push(canon);
        }
    }

    fn extract_entity_list(ast: &SceneAst, props: &[Prop]) -> Vec<(String, Span)> {
        let mut out = Vec::new();
        for p in props {
            if p.key != "lock_entity" {
                continue;
            }
            let expr = ast.expr(p.value);
            match &expr.kind {
                ExprKind::Array(elems) => {
                    for &el in elems {
                        let e = ast.expr(el);
                        match &e.kind {
                            ExprKind::Ident(s) | ExprKind::StringLit(s) => {
                                out.push((s.clone(), e.span.clone()));
                            }
                            _ => {}
                        }
                    }
                }
                ExprKind::Ident(s) | ExprKind::StringLit(s) => {
                    out.push((s.clone(), expr.span.clone()));
                }
                _ => {}
            }
        }
        out
    }

    fn resolve_module_import(
        &mut self,
        path: &[String],
        span: &Span,
        local_canon_names: &BTreeSet<String>,
    ) {
        let Some(target_name) = path.last().or_else(|| path.first()) else {
            return;
        };
        if local_canon_names.contains(target_name) {
            return;
        }
        let search_dir = self.opts.base_dir.clone().or_else(|| {
            Path::new(&self.ast.file)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
        });

        let mut found = false;
        if let Some(dir) = search_dir {
            if let Ok(read_dir) = std::fs::read_dir(&dir) {
                let mut candidates: Vec<PathBuf> = read_dir
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("kino"))
                    .collect();
                candidates.sort();

                for candidate in candidates {
                    let canon_key =
                        std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
                    if self.visited_canon_files.contains(&canon_key) {
                        continue;
                    }
                    let Ok(raw) = std::fs::read_to_string(&candidate) else {
                        continue;
                    };
                    let Ok(ext_ast) =
                        kino_lexer_parser::parse_source(candidate.display().to_string(), &raw)
                    else {
                        continue;
                    };
                    for ext_item in &ext_ast.items {
                        if let TopLevelItem::Canon(ext_c) = ext_item {
                            if ext_c.name == *target_name {
                                let entities: BTreeSet<String> =
                                    Self::extract_entity_list(&ext_ast, &ext_c.props)
                                        .into_iter()
                                        .map(|(n, _)| n)
                                        .collect();
                                let mut props = BTreeMap::new();
                                for p in &ext_c.props {
                                    props.insert(
                                        p.key.clone(),
                                        Self::format_expr_in(&ext_ast, p.value),
                                    );
                                }
                                let checked = CheckedCanon {
                                    name: ext_c.name.clone(),
                                    from_path: Some(candidate.display().to_string()),
                                    props,
                                };
                                self.imported_canon_entities
                                    .entry(ext_c.name.clone())
                                    .or_default()
                                    .extend(entities);
                                self.merge_canon_decl(checked);
                                self.visited_canon_files.insert(canon_key.clone());
                                found = true;
                            }
                        }
                    }
                    if found {
                        break;
                    }
                }
            }
        }

        if !found && self.opts.strict_canon_files {
            self.errors.push(
                Diagnostic::error(
                    codes::E_MISSING_CANON_FILE,
                    span.clone(),
                    format!("import.{target_name}"),
                    format!(
                        "Create a sibling `.kino` file declaring `canon {target_name} {{ ... }}` in the project directory."
                    ),
                )
                .with_found(path.join("."))
                .with_message(format!(
                    "Could not resolve imported canon `{}` from sibling `.kino` files.",
                    path.join(".")
                )),
            );
        }
    }

    fn process_canon_decl(&mut self, c: &CanonDecl) {
        let local_canon = self.lower_canon(c);
        self.merge_canon_decl(local_canon);

        let Some(from_path) = c.from_path.clone() else {
            return;
        };
        let full_path = self.resolve_path(&from_path);
        let owner = format!("canon.{}.from", c.name);
        let Some((ext_canons, allowed_entities)) =
            self.load_external_canon_file(&full_path, &from_path, &c.span, &owner)
        else {
            return;
        };

        for ext in ext_canons {
            self.merge_canon_decl(ext);
        }

        if !allowed_entities.is_empty() {
            let requested = Self::extract_entity_list(self.ast, &c.props);
            let allowed_csv = allowed_entities
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            for (entity, entity_span) in requested {
                if !allowed_entities.contains(&entity) {
                    self.errors.push(
                        Diagnostic::error(
                            codes::E_UNKNOWN_CANON_ENTITY,
                            entity_span,
                            format!("canon.{}.lock_entity", c.name),
                            format!(
                                "Replace `{entity}` with one of the entities declared in `{from_path}` ({allowed_csv}), or add `{entity}` to that canon file."
                            ),
                        )
                        .with_expected(allowed_csv.clone())
                        .with_found(entity.clone())
                        .with_message(format!(
                            "Entity `{entity}` is not declared in external canon `{from_path}`."
                        )),
                    );
                }
            }
        }
    }

    fn load_external_canon_file(
        &mut self,
        full_path: &Path,
        rel_display: &str,
        span: &Span,
        owner: &str,
    ) -> Option<(Vec<CheckedCanon>, BTreeSet<String>)> {
        if !full_path.exists() {
            if self.opts.strict_canon_files {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_MISSING_CANON_FILE,
                        span.clone(),
                        owner,
                        format!(
                            "Ensure external canon file `{rel_display}` exists relative to the `.kino` script."
                        ),
                    )
                    .with_found(rel_display.to_string())
                    .with_message(format!("Missing external canon file `{rel_display}`.")),
                );
            }
            return None;
        }

        let canon_key = std::fs::canonicalize(full_path).unwrap_or_else(|_| full_path.to_path_buf());
        if self.visited_canon_files.contains(&canon_key) {
            return None;
        }
        self.visited_canon_files.insert(canon_key);

        let raw = match std::fs::read_to_string(full_path) {
            Ok(s) => s,
            Err(err) => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_MISSING_CANON_FILE,
                        span.clone(),
                        owner,
                        format!("Ensure `{rel_display}` is readable."),
                    )
                    .with_message(format!("Failed to read canon file `{rel_display}`: {err}")),
                );
                return None;
            }
        };

        let ext_ast = match kino_lexer_parser::parse_source(full_path.display().to_string(), &raw) {
            Ok(a) => a,
            Err(mut parse_errs) => {
                self.errors.append(&mut parse_errs);
                return None;
            }
        };

        for expr in &ext_ast.exprs {
            if let ExprKind::Physical(pv) = &expr.kind {
                self.validate_physical_bounds(pv, "canon.literal", &expr.span);
            }
        }

        let mut ext_canons = Vec::new();
        let mut allowed_entities = BTreeSet::new();
        for item in &ext_ast.items {
            if let TopLevelItem::Canon(ext_c) = item {
                for (ent, _) in Self::extract_entity_list(&ext_ast, &ext_c.props) {
                    allowed_entities.insert(ent);
                }
                let mut props = BTreeMap::new();
                for p in &ext_c.props {
                    props.insert(p.key.clone(), Self::format_expr_in(&ext_ast, p.value));
                }
                ext_canons.push(CheckedCanon {
                    name: ext_c.name.clone(),
                    from_path: Some(rel_display.to_string()),
                    props,
                });
            }
        }
        Some((ext_canons, allowed_entities))
    }

    fn props_to_map(&self, props: &[Prop]) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for p in props {
            map.insert(p.key.clone(), self.format_expr(p.value));
        }
        map
    }

    fn resolve_path(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        if p.is_absolute() {
            return p.to_path_buf();
        }
        if let Some(base) = &self.opts.base_dir {
            base.join(p)
        } else if let Some(parent) = Path::new(&self.ast.file).parent() {
            if !parent.as_os_str().is_empty() {
                parent.join(p)
            } else {
                p.to_path_buf()
            }
        } else {
            p.to_path_buf()
        }
    }

    fn format_expr(&self, id: ExprId) -> String {
        Self::format_expr_in(self.ast, id)
    }

    fn format_expr_in(ast: &SceneAst, id: ExprId) -> String {
        match &ast.expr(id).kind {
            ExprKind::Ident(s) => s.clone(),
            ExprKind::StringLit(s) => s.clone(),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Number(n) => format!("{n}"),
            ExprKind::Physical(pv) => pv.to_string(),
            ExprKind::AspectRatio(ar) => ar.raw.clone(),
            ExprKind::Resolution(r) => r.to_string(),
            ExprKind::Array(elems) => {
                let inner = elems
                    .iter()
                    .map(|e| Self::format_expr_in(ast, *e))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{inner}]")
            }
            ExprKind::Range { start, end } => {
                format!(
                    "{}..{}",
                    Self::format_expr_in(ast, *start),
                    Self::format_expr_in(ast, *end)
                )
            }
            ExprKind::Call { callee, args } => {
                let inner = args
                    .iter()
                    .map(|a| match &a.name {
                        Some(n) => format!("{n}: {}", Self::format_expr_in(ast, a.value)),
                        None => Self::format_expr_in(ast, a.value),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}({inner})", Self::format_expr_in(ast, *callee))
            }
            ExprKind::Member { object, field } => {
                format!("{}.{field}", Self::format_expr_in(ast, *object))
            }
            ExprKind::Index { object, index } => {
                format!(
                    "{}[{}]",
                    Self::format_expr_in(ast, *object),
                    Self::format_expr_in(ast, *index)
                )
            }
            ExprKind::BlockValue { base, props } => {
                let inner = props
                    .iter()
                    .map(|p| format!("{}: {}", p.key, Self::format_expr_in(ast, p.value)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} {{ {inner} }}", Self::format_expr_in(ast, *base))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_lexer_parser::parse_source;

    #[test]
    fn catches_continuity_mismatch_without_transition() {
        let prev = EpisodeState {
            episode_id: "ep_001".into(),
            armor_state: "Damaged_Cracked".into(),
            lighting_mood: "Night_Storm".into(),
            timeline_end_ms: 90_000,
            custom_props: BTreeMap::new(),
            source_plan_hash: None,
        };
        let src = r#"
import state from "ep_001.kino_state" as PrevState
episode Clip_002 (target_duration: 90s, fps: 24fps) requires continuity(PrevState) {
    state {
        armor_state: "Pristine",
        lighting_mood: "Night_Storm"
    }
    sequence Opening [0.0s .. 10.0s] {
        camera: VirtualRig(lens: 35mm)
    }
}
"#;
        let ast = parse_source("ep_002.kino", src).expect("parse");
        let opts = CheckOptions {
            prev_state_override: Some(prev),
            strict_shot_gaps: true,
            base_dir: None,
            strict_canon_files: false,
        };
        let errs = check_ast(&ast, &opts).expect_err("should fail continuity");
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_CONTINUITY_MISMATCH
                && e.expected_from_prev_state.as_deref() == Some("Damaged_Cracked")
                && e.found_in_current.as_deref() == Some("Pristine")));
    }

    #[test]
    fn accepts_continuity_change_with_explicit_transition() {
        let prev = EpisodeState {
            episode_id: "ep_001".into(),
            armor_state: "Damaged_Cracked".into(),
            lighting_mood: "Night_Storm".into(),
            timeline_end_ms: 90_000,
            custom_props: BTreeMap::new(),
            source_plan_hash: None,
        };
        let src = r#"
import state from "ep_001.kino_state" as PrevState
episode Clip_002 (target_duration: 90s, fps: 24fps) requires continuity(PrevState) {
    transition armor_state from "Damaged_Cracked" to "Reforged_Gold" reason "Pandawa armory forge scene"
    state {
        armor_state: "Reforged_Gold",
        lighting_mood: "Night_Storm"
    }
    sequence Opening [0.0s .. 10.0s] {
        camera: VirtualRig(lens: 35mm)
    }
}
"#;
        let ast = parse_source("ep_002.kino", src).expect("parse");
        let opts = CheckOptions {
            prev_state_override: Some(prev),
            strict_shot_gaps: true,
            base_dir: None,
            strict_canon_files: false,
        };
        let checked = check_ast(&ast, &opts).expect("transition should satisfy continuity");
        assert_eq!(checked.next_state.armor_state, "Reforged_Gold");
    }

    #[test]
    fn catches_invalid_timeline_range_and_overlap() {
        let src = r#"
film "BrokenTimeline" (fps: 24fps) {
    sequence Reversed [10.0s .. 5.0s] {
        camera: VirtualRig(lens: 35mm)
    }
    sequence A [0.0s .. 8.0s] {
        shot S1 [0.0s .. 5.0s]: camera(24mm, f/4.0);
        shot S2 [4.0s .. 8.0s]: camera(50mm, f/1.8);
    }
}
"#;
        let ast = parse_source("broken.kino", src).expect("parse");
        let errs = check_ast(&ast, &CheckOptions::default()).expect_err("should catch timeline bugs");
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_INVALID_TIMELINE_RANGE));
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_TIMELINE_OVERLAP));
    }

    #[test]
    fn catches_unitless_and_wrong_physical_unit() {
        let src = r#"
film "BadUnits" (fps: 24) {
    sequence S [0.0s .. 10.0s] {
        camera: VirtualRig(lens: 35K),
        lighting: Relight(temp: 500K),
        audio: narrate("hi", loudness: +6LUFS)
    }
}
"#;
        let ast = parse_source("bad_units.kino", src).expect("parse");
        let errs = check_ast(&ast, &CheckOptions::default()).expect_err("should catch bad units");
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_INVALID_PHYSICAL_UNIT && e.entity == "unit.fps"));
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_INVALID_PHYSICAL_UNIT && e.entity == "unit.lens"));
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_OUT_OF_RANGE_VALUE));
    }

    #[test]
    fn catches_editorial_fidelity_violation() {
        let src = r#"
film "News" (format: 9:16, fps: 24fps) {
    source Brief = ingest_editorial(article: "news.md") {
        mode: Editorial_FactLock,
        keep_facts: false
    }
    sequence Opening [0.0s .. 10.0s] {
        voiceover: narrate("Headline", loudness: -14LUFS)
    }
}
"#;
        let ast = parse_source("news.kino", src).expect("parse");
        let errs = check_ast(&ast, &CheckOptions::default()).expect_err("should catch fidelity violation");
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_FIDELITY_VIOLATION));
    }

    #[test]
    fn resolves_external_canon_file_and_reflects_updates_in_canon_decls() {
        let dir = std::env::temp_dir().join("kino_typecheck_canon_ok");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let canon_file = dir.join("world_canon.kino");
        std::fs::write(
            &canon_file,
            r#"
canon WorldVault {
    style_family: Dark_Myth_Gritty_Fantasy,
    lock_entity: [BaruKlinting, DesaPathok]
}
"#,
        )
        .unwrap();

        let src = r#"
film "Legend" (format: 2.39:1, fps: 24fps) {
    canon Assets from "world_canon.kino" {
        lock_entity: [BaruKlinting]
    }
    sequence S [0.0s .. 5.0s] {
        shot A [0.0s .. 5.0s]: camera(35mm, f/2.0);
    }
}
"#;
        let opts = CheckOptions {
            base_dir: Some(dir.clone()),
            prev_state_override: None,
            strict_shot_gaps: true,
            strict_canon_files: true,
        };
        let ast = parse_source(dir.join("legend.kino").display().to_string(), src).unwrap();
        let checked_v1 = check_ast(&ast, &opts).expect("valid cross-file canon");
        assert!(checked_v1.canon_decls.iter().any(|c| c.name == "WorldVault"));
        let json_v1 = serde_json::to_string(&checked_v1.canon_decls).unwrap();

        // Mutating external canon file must mutate canon_decls (and thus canon_hash in kino-dag)
        std::fs::write(
            &canon_file,
            r#"
canon WorldVault {
    style_family: Hollywood_LiveAction,
    lock_entity: [BaruKlinting, DesaPathok]
}
"#,
        )
        .unwrap();
        let checked_v2 = check_ast(&ast, &opts).expect("updated cross-file canon");
        let json_v2 = serde_json::to_string(&checked_v2.canon_decls).unwrap();
        assert_ne!(json_v1, json_v2, "external canon changes must propagate into canon_decls");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unknown_canon_entity() {
        let dir = std::env::temp_dir().join("kino_typecheck_canon_bad_entity");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(
            dir.join("vault.kino"),
            r#"canon Vault { lock_entity: [Alpha, Beta] }"#,
        )
        .unwrap();

        let src = r#"
film "Bad" (fps: 24fps) {
    canon Assets from "vault.kino" {
        lock_entity: [Alpha, UnknownHero]
    }
    sequence S [0.0s .. 5.0s] {
        shot A [0.0s .. 5.0s]: camera(35mm, f/2.0);
    }
}
"#;
        let ast = parse_source(dir.join("bad.kino").display().to_string(), src).unwrap();
        let opts = CheckOptions::with_base_dir(&dir);
        let errs = check_ast(&ast, &opts).expect_err("should reject unknown canon entity");
        assert!(errs
            .iter()
            .any(|e| e.error_code == codes::E_UNKNOWN_CANON_ENTITY));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn strict_canon_reports_missing_file_and_missing_import() {
        let dir = std::env::temp_dir().join("kino_typecheck_canon_missing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let src = r#"
import Missing_Universe.*
film "Missing" (fps: 24fps) {
    canon Assets from "does_not_exist.kino" {
        lock_entity: [Hero]
    }
    sequence S [0.0s .. 5.0s] {
        shot A [0.0s .. 5.0s]: camera(35mm, f/2.0);
    }
}
"#;
        let ast = parse_source(dir.join("missing.kino").display().to_string(), src).unwrap();
        let opts = CheckOptions {
            base_dir: Some(dir.clone()),
            prev_state_override: None,
            strict_shot_gaps: true,
            strict_canon_files: true,
        };
        let errs = check_ast(&ast, &opts).expect_err("should emit E_MISSING_CANON_FILE");
        let missing_count = errs
            .iter()
            .filter(|e| e.error_code == codes::E_MISSING_CANON_FILE)
            .count();
        assert_eq!(missing_count, 2, "expected missing import and missing canon file errors");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_sibling_module_import_for_bharatayuddha() {
        let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("examples");
        let src = r#"
import Bharatayuddha_Universe.*
film "ImportTest" (fps: 24fps) {
    sequence S [0.0s .. 5.0s] {
        shot A [0.0s .. 5.0s]: camera(35mm, f/2.0);
    }
}
"#;
        let ast = parse_source(
            examples_dir.join("import_test.kino").display().to_string(),
            src,
        )
        .unwrap();
        let opts = CheckOptions {
            base_dir: Some(examples_dir),
            prev_state_override: None,
            strict_shot_gaps: true,
            strict_canon_files: true,
        };
        let checked = check_ast(&ast, &opts).expect("sibling canon_mahabharata.kino should resolve");
        assert!(checked
            .canon_decls
            .iter()
            .any(|c| c.name == "Bharatayuddha_Universe"));
    }
}
