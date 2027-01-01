use kino_diagnostic::{Diagnostic, Span};
use kino_lexer_parser::ast::*;
use kino_lexer_parser::parse_source;
use kino_lexer_parser::token::{PhysicalValue, UnitKind};

/// Format a `.kino` source string into KINO's canonical, minimal-token style.
///
/// Guarantees comment preservation, idempotency (`format_source(format_source(x)) == format_source(x)`),
/// and semantic/hash preservation across `kino-dag`.
pub fn format_source(file: &str, source: &str) -> Result<String, Vec<Diagnostic>> {
    let ast = parse_source(file, source)?;
    Ok(format_ast(&ast))
}

/// Format a parsed `SceneAst` into canonical `.kino` source text.
pub fn format_ast(ast: &SceneAst) -> String {
    let mut f = Formatter::new(ast);
    f.format_module();
    f.out
}

struct Formatter<'a> {
    ast: &'a SceneAst,
    out: String,
    indent: usize,
    comment_idx: usize,
}

impl<'a> Formatter<'a> {
    fn new(ast: &'a SceneAst) -> Self {
        Self {
            ast,
            out: String::new(),
            indent: 0,
            comment_idx: 0,
        }
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn top_level_span(item: &TopLevelItem) -> &Span {
        match item {
            TopLevelItem::Import(ImportDecl::Module { span, .. })
            | TopLevelItem::Import(ImportDecl::State { span, .. }) => span,
            TopLevelItem::Canon(c) => &c.span,
            TopLevelItem::Localization(l) => &l.span,
            TopLevelItem::MasterTargets(m) => &m.span,
            TopLevelItem::Film(f) => &f.span,
            TopLevelItem::Episode(e) => &e.span,
            TopLevelItem::Sequence(s) => &s.span,
        }
    }

    fn emit_comments_before(&mut self, line: usize, col: usize) {
        while let Some(c) = self.ast.comments.get(self.comment_idx) {
            if (c.span.line, c.span.col) < (line, col) {
                self.push_indent();
                self.out.push_str(c.text.trim_end());
                self.out.push('\n');
                self.comment_idx += 1;
            } else {
                break;
            }
        }
    }

    fn emit_trailing_comment_on_line(&mut self, line: usize) {
        if let Some(c) = self.ast.comments.get(self.comment_idx) {
            if c.span.line == line {
                self.out.push(' ');
                self.out.push_str(c.text.trim_end());
                self.comment_idx += 1;
            }
        }
    }

    fn emit_comments_before_close(&mut self, close_span: &Span) {
        if let Some(end_line) = close_span.end_line {
            let end_col = close_span.end_col.unwrap_or(usize::MAX);
            self.emit_comments_before(end_line, end_col);
        }
    }

    fn emit_remaining_comments(&mut self) {
        while let Some(c) = self.ast.comments.get(self.comment_idx) {
            self.out.push_str(c.text.trim_end());
            self.out.push('\n');
            self.comment_idx += 1;
        }
    }

    fn format_module(&mut self) {
        let mut prev_was_import = false;
        for (idx, item) in self.ast.items.iter().enumerate() {
            let is_import = matches!(item, TopLevelItem::Import(_));
            if idx > 0 && !(prev_was_import && is_import) {
                self.out.push('\n');
            }
            let span = Self::top_level_span(item);
            self.emit_comments_before(span.line, span.col);
            self.format_top_level(item);
            prev_was_import = is_import;
        }
        self.emit_remaining_comments();
    }

    fn format_top_level(&mut self, item: &TopLevelItem) {
        match item {
            TopLevelItem::Import(imp) => self.format_import(imp),
            TopLevelItem::Canon(c) => self.format_canon(c),
            TopLevelItem::Localization(l) => {
                self.push_indent();
                self.out.push_str("localization ");
                self.out.push_str(&l.name);
                self.out.push(' ');
                self.format_prop_block(&l.props, &l.span);
                self.emit_trailing_comment_on_line(l.span.end_line.unwrap_or(l.span.line));
                self.out.push('\n');
            }
            TopLevelItem::MasterTargets(m) => {
                self.push_indent();
                self.out.push_str("master_targets ");
                self.out.push_str(&m.name);
                self.out.push(' ');
                self.format_prop_block(&m.props, &m.span);
                self.emit_trailing_comment_on_line(m.span.end_line.unwrap_or(m.span.line));
                self.out.push('\n');
            }
            TopLevelItem::Film(film) => self.format_film(film),
            TopLevelItem::Episode(ep) => self.format_episode(ep),
            TopLevelItem::Sequence(seq) => {
                self.format_sequence(seq);
                self.emit_trailing_comment_on_line(seq.span.end_line.unwrap_or(seq.span.line));
                self.out.push('\n');
            }
        }
    }

    fn format_import(&mut self, imp: &ImportDecl) {
        self.push_indent();
        let end_line = match imp {
            ImportDecl::Module {
                path,
                wildcard,
                span,
            } => {
                self.out.push_str("import ");
                self.out.push_str(&path.join("."));
                if *wildcard {
                    self.out.push_str(".*");
                }
                span.end_line.unwrap_or(span.line)
            }
            ImportDecl::State { path, alias, span } => {
                self.out.push_str("import state from ");
                self.push_string(path);
                self.out.push_str(" as ");
                self.out.push_str(alias);
                span.end_line.unwrap_or(span.line)
            }
        };
        self.emit_trailing_comment_on_line(end_line);
        self.out.push('\n');
    }

    fn format_canon(&mut self, c: &CanonDecl) {
        self.push_indent();
        self.out.push_str("canon ");
        self.out.push_str(&c.name);
        if let Some(from) = &c.from_path {
            self.out.push_str(" from ");
            self.push_string(from);
        }
        self.out.push(' ');
        self.format_prop_block(&c.props, &c.span);
        self.emit_trailing_comment_on_line(c.span.end_line.unwrap_or(c.span.line));
        self.out.push('\n');
    }

    fn format_film(&mut self, film: &FilmDecl) {
        self.push_indent();
        self.out.push_str("film ");
        self.push_string(&film.title);
        if !film.params.is_empty() {
            self.out.push(' ');
            self.format_args(&film.params);
        }
        self.out.push(' ');
        self.format_stmt_block(&film.body, &film.span);
        self.emit_trailing_comment_on_line(film.span.end_line.unwrap_or(film.span.line));
        self.out.push('\n');
    }

    fn format_episode(&mut self, ep: &EpisodeDecl) {
        self.push_indent();
        self.out.push_str("episode ");
        self.out.push_str(&ep.name);
        if !ep.params.is_empty() {
            self.out.push(' ');
            self.format_args(&ep.params);
        }
        if let Some(cont) = &ep.requires_continuity {
            self.out.push_str(" requires continuity(");
            self.out.push_str(cont);
            self.out.push(')');
        }
        self.out.push(' ');
        self.format_stmt_block(&ep.body, &ep.span);
        self.emit_trailing_comment_on_line(ep.span.end_line.unwrap_or(ep.span.line));
        self.out.push('\n');
    }

    fn format_sequence(&mut self, seq: &SequenceDecl) {
        self.push_indent();
        self.out.push_str("sequence ");
        self.out.push_str(&seq.name);
        self.out.push(' ');
        self.format_time_range(&seq.range);
        if let Some(from_expr) = seq.from_expr {
            self.out.push_str(" from ");
            self.format_expr(from_expr);
        }
        self.out.push(' ');
        self.format_stmt_block(&seq.body, &seq.span);
    }

    fn format_time_range(&mut self, range: &TimeRange) {
        self.out.push('[');
        self.format_expr(range.start);
        self.out.push_str(" .. ");
        self.format_expr(range.end);
        self.out.push(']');
    }

    fn format_stmt_block(&mut self, stmts: &[StmtId], owner_span: &Span) {
        self.out.push_str("{\n");
        self.indent += 1;
        for (i, &stmt_id) in stmts.iter().enumerate() {
            let stmt = self.ast.stmt(stmt_id);
            let is_block_stmt = !matches!(stmt.kind, StmtKind::Property(_) | StmtKind::Shot { .. });
            if i > 0 && is_block_stmt {
                let prev = self.ast.stmt(stmts[i - 1]);
                let prev_is_transition = matches!(prev.kind, StmtKind::Transition { .. });
                let curr_is_transition = matches!(stmt.kind, StmtKind::Transition { .. });
                if !(prev_is_transition && curr_is_transition) {
                    self.out.push('\n');
                }
            }
            self.emit_comments_before(stmt.span.line, stmt.span.col);
            let next_is_prop = stmts
                .get(i + 1)
                .is_some_and(|id| matches!(self.ast.stmt(*id).kind, StmtKind::Property(_)));
            self.format_stmt(stmt, next_is_prop);
        }
        self.emit_comments_before_close(owner_span);
        self.indent -= 1;
        self.push_indent();
        self.out.push('}');
    }

    fn format_stmt(&mut self, stmt: &StmtNode, trailing_comma_if_prop: bool) {
        let end_line = stmt.span.end_line.unwrap_or(stmt.span.line);
        match &stmt.kind {
            StmtKind::Source { name, init, config } => {
                self.push_indent();
                self.out.push_str("source ");
                self.out.push_str(name);
                self.out.push_str(" = ");
                self.format_expr(*init);
                if !config.is_empty() {
                    self.out.push(' ');
                    self.format_prop_block(config, &stmt.span);
                }
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::Dramaturgy { name, init, config } => {
                self.push_indent();
                self.out.push_str("dramaturgy ");
                self.out.push_str(name);
                self.out.push_str(" = ");
                self.format_expr(*init);
                if !config.is_empty() {
                    self.out.push(' ');
                    self.format_prop_block(config, &stmt.span);
                }
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::AdaptWindow { name, init, config } => {
                self.push_indent();
                self.out.push_str("adapt_window ");
                self.out.push_str(name);
                self.out.push_str(" = ");
                self.format_expr(*init);
                if !config.is_empty() {
                    self.out.push(' ');
                    self.format_prop_block(config, &stmt.span);
                }
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::Canon(c) => self.format_canon(c),
            StmtKind::Sequence(seq) => {
                self.format_sequence(seq);
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::Shot { name, range, body } => {
                self.push_indent();
                self.out.push_str("shot ");
                self.out.push_str(name);
                self.out.push(' ');
                self.format_time_range(range);
                match body {
                    ShotBody::Expr(expr_id) => {
                        self.out.push_str(": ");
                        self.format_expr(*expr_id);
                        self.out.push(';');
                        self.emit_trailing_comment_on_line(end_line);
                        self.out.push('\n');
                    }
                    ShotBody::Block(props) => {
                        self.out.push(' ');
                        self.format_prop_block(props, &stmt.span);
                        self.emit_trailing_comment_on_line(end_line);
                        self.out.push('\n');
                    }
                }
            }
            StmtKind::State { props } => {
                self.push_indent();
                self.out.push_str("state ");
                self.format_prop_block(props, &stmt.span);
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::Transition {
                entity,
                from_val,
                to_val,
                reason,
            } => {
                self.push_indent();
                self.out.push_str("transition ");
                self.out.push_str(entity);
                self.out.push_str(" from ");
                self.push_string(from_val);
                self.out.push_str(" to ");
                self.push_string(to_val);
                if let Some(r) = reason {
                    self.out.push_str(" reason ");
                    self.push_string(r);
                }
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::ExportState { path } => {
                self.push_indent();
                self.out.push_str("export state -> ");
                self.push_string(path);
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
            StmtKind::Property(prop) => {
                self.push_indent();
                self.out.push_str(&prop.key);
                self.out.push_str(": ");
                self.format_expr(prop.value);
                if trailing_comma_if_prop {
                    self.out.push(',');
                }
                self.emit_trailing_comment_on_line(end_line);
                self.out.push('\n');
            }
        }
    }

    fn format_prop_block(&mut self, props: &[Prop], owner_span: &Span) {
        self.out.push_str("{\n");
        self.indent += 1;
        for (i, prop) in props.iter().enumerate() {
            self.emit_comments_before(prop.span.line, prop.span.col);
            self.push_indent();
            self.out.push_str(&prop.key);
            self.out.push_str(": ");
            self.format_expr(prop.value);
            if i + 1 < props.len() {
                self.out.push(',');
            }
            self.emit_trailing_comment_on_line(prop.span.end_line.unwrap_or(prop.span.line));
            self.out.push('\n');
        }
        self.emit_comments_before_close(owner_span);
        self.indent -= 1;
        self.push_indent();
        self.out.push('}');
    }

    fn format_args(&mut self, args: &[Arg]) {
        self.out.push('(');
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            if let Some(name) = &arg.name {
                self.out.push_str(name);
                self.out.push_str(": ");
            }
            self.format_expr(arg.value);
        }
        self.out.push(')');
    }

    fn format_expr(&mut self, id: ExprId) {
        let expr_span = self.ast.expr(id).span.clone();
        match &self.ast.expr(id).kind {
            ExprKind::Ident(s) => self.out.push_str(s),
            ExprKind::StringLit(s) => self.push_string(s),
            ExprKind::Bool(b) => self.out.push_str(if *b { "true" } else { "false" }),
            ExprKind::Number(n) => self.push_number(*n),
            ExprKind::Physical(pv) => self.push_physical(pv),
            ExprKind::AspectRatio(ar) => self.out.push_str(&ar.raw),
            ExprKind::Resolution(r) => self.out.push_str(&format!("{}x{}", r.width, r.height)),
            ExprKind::Array(elems) => {
                self.out.push('[');
                for (i, &el) in elems.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.format_expr(el);
                }
                self.out.push(']');
            }
            ExprKind::Range { start, end } => {
                self.format_expr(*start);
                self.out.push_str(" .. ");
                self.format_expr(*end);
            }
            ExprKind::Call { callee, args } => {
                self.format_expr(*callee);
                self.format_args(args);
            }
            ExprKind::Member { object, field } => {
                self.format_expr(*object);
                self.out.push('.');
                self.out.push_str(field);
            }
            ExprKind::Index { object, index } => {
                self.format_expr(*object);
                self.out.push('[');
                self.format_expr(*index);
                self.out.push(']');
            }
            ExprKind::BlockValue { base, props } => {
                self.format_expr(*base);
                self.out.push(' ');
                self.format_prop_block(props, &expr_span);
            }
        }
    }

    fn push_string(&mut self, s: &str) {
        self.out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\t' => self.out.push_str("\\t"),
                '\r' => self.out.push_str("\\r"),
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }

    fn push_number(&mut self, n: f64) {
        if n.fract() == 0.0 && n.abs() < 1e15 {
            self.out.push_str(&format!("{}", n as i64));
        } else {
            self.out.push_str(&format!("{n}"));
        }
    }

    fn push_physical(&mut self, pv: &PhysicalValue) {
        match pv.unit {
            UnitKind::ApertureF => {
                self.out.push_str("f/");
                self.push_number(pv.value);
            }
            UnitKind::ExposureEv if pv.value > 0.0 => {
                self.out.push('+');
                self.push_number(pv.value);
                self.out.push_str("EV");
            }
            _ => {
                self.push_number(pv.value);
                self.out.push_str(pv.unit.symbol());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_dag::build_render_plan;
    use kino_typecheck::{check_ast, CheckOptions};

    #[test]
    fn formatter_is_idempotent_and_preserves_plan_hash() {
        let messy = r#"
master_targets Dual{cinema_wide:Target(aspect:2.39:1,res:4096x1716),mobile_short:Target(aspect:9:16,res:1080x1920)}
film "Messy" (format:16:9,fps:24fps,color:ACEScg){
source Raw=ingest_video("raw.mp4"){mode:Amateur_Footage}
sequence Climax [0.0s..12.0s] from Raw{
lighting:Relight(mood:"neon",temp:4800K),audio:[dialogue_clean(-14LUFS)]
shot Wide [0.0s..6.0s]: camera(24mm,f/4.0);
shot Close [6.0s..12.0s]: camera(85mm,f/1.8);
}
}
"#;
        let pass1 = format_source("messy.kino", messy).expect("first format");
        let pass2 = format_source("messy.kino", &pass1).expect("second format");
        assert_eq!(pass1, pass2, "formatter must be strictly idempotent");

        let plan_orig = build_render_plan(
            &check_ast(
                &parse_source("messy.kino", messy).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );
        let plan_fmt = build_render_plan(
            &check_ast(
                &parse_source("messy.kino", &pass1).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );
        assert_eq!(
            plan_orig.plan_hash, plan_fmt.plan_hash,
            "formatting must not alter semantic RenderPlan hash"
        );
    }

    #[test]
    fn formatter_preserves_comments_idempotently_and_keeps_plan_hash() {
        let commented = r#"// File header comment
/* Block comment explaining dual-release */
master_targets Dual{
    // Wide theatrical master
    cinema_wide:Target(aspect:2.39:1,res:4096x1716), // anamorphic
    mobile_short:Target(aspect:9:16,res:1080x1920)
    // End of targets
}

// Primary film declaration
film "Commented" (format:16:9,fps:24fps,color:ACEScg){
    source Raw=ingest_video("raw.mp4"){mode:Amateur_Footage} // camera roll
    // Main action sequence
    sequence Climax [0.0s..12.0s] from Raw{
        lighting:Relight(mood:"neon",temp:4800K), // cool storm key
        audio:[dialogue_clean(-14LUFS)]
        shot Wide [0.0s..6.0s]: camera(24mm,f/4.0); // establishing
        shot Close [6.0s..12.0s]: camera(85mm,f/1.8);
        // Closing beat note
    }
}
// EOF note
"#;
        let pass1 = format_source("commented.kino", commented).expect("first format");
        let pass2 = format_source("commented.kino", &pass1).expect("second format");
        assert_eq!(pass1, pass2, "commented formatting must be strictly idempotent");

        for expected in [
            "// File header comment",
            "/* Block comment explaining dual-release */",
            "// Wide theatrical master",
            "// anamorphic",
            "// End of targets",
            "// Primary film declaration",
            "// camera roll",
            "// Main action sequence",
            "// cool storm key",
            "// establishing",
            "// Closing beat note",
            "// EOF note",
        ] {
            assert!(
                pass1.contains(expected),
                "Expected comment `{expected}` in formatted output:\n{pass1}"
            );
        }

        let plan_orig = build_render_plan(
            &check_ast(
                &parse_source("commented.kino", commented).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );
        let plan_fmt = build_render_plan(
            &check_ast(
                &parse_source("commented.kino", &pass1).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );
        assert_eq!(
            plan_orig.plan_hash, plan_fmt.plan_hash,
            "preserving comments must not alter RenderPlan hash"
        );
    }

    #[test]
    fn all_example_files_format_idempotently_and_keep_header_comments() {
        let examples_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("examples");
        let mut checked_any = false;
        for entry in std::fs::read_dir(&examples_dir).expect("read examples dir") {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("kino") {
                continue;
            }
            checked_any = true;
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let src = std::fs::read_to_string(&path).unwrap();
            let pass1 = format_source(&name, &src).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let pass2 = format_source(&name, &pass1).unwrap_or_else(|e| panic!("{name} pass2: {e:?}"));
            assert_eq!(pass1, pass2, "Example `{name}` is not idempotently formatted");
            if let Some(first_line) = src.lines().find(|l| l.trim_start().starts_with("//")) {
                assert!(
                    pass1.contains(first_line.trim()),
                    "Example `{name}` lost header comment `{first_line}`"
                );
            }
        }
        assert!(checked_any, "Expected at least one example .kino file");
    }
}
