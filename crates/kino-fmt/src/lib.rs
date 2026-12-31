use kino_diagnostic::Diagnostic;
use kino_lexer_parser::ast::*;
use kino_lexer_parser::parse_source;
use kino_lexer_parser::token::{PhysicalValue, UnitKind};

/// Format a `.kino` source string into KINO's canonical, minimal-token style.
///
/// Guarantees idempotency (`format_source(format_source(x)) == format_source(x)`)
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
}

impl<'a> Formatter<'a> {
    fn new(ast: &'a SceneAst) -> Self {
        Self {
            ast,
            out: String::new(),
            indent: 0,
        }
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn format_module(&mut self) {
        let mut prev_was_import = false;
        for (idx, item) in self.ast.items.iter().enumerate() {
            let is_import = matches!(item, TopLevelItem::Import(_));
            if idx > 0 && !(prev_was_import && is_import) {
                self.out.push('\n');
            }
            self.format_top_level(item);
            prev_was_import = is_import;
        }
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
                self.format_prop_block(&l.props);
                self.out.push('\n');
            }
            TopLevelItem::MasterTargets(m) => {
                self.push_indent();
                self.out.push_str("master_targets ");
                self.out.push_str(&m.name);
                self.out.push(' ');
                self.format_prop_block(&m.props);
                self.out.push('\n');
            }
            TopLevelItem::Film(film) => self.format_film(film),
            TopLevelItem::Episode(ep) => self.format_episode(ep),
            TopLevelItem::Sequence(seq) => {
                self.format_sequence(seq);
                self.out.push('\n');
            }
        }
    }

    fn format_import(&mut self, imp: &ImportDecl) {
        self.push_indent();
        match imp {
            ImportDecl::Module { path, wildcard, .. } => {
                self.out.push_str("import ");
                self.out.push_str(&path.join("."));
                if *wildcard {
                    self.out.push_str(".*");
                }
            }
            ImportDecl::State { path, alias, .. } => {
                self.out.push_str("import state from ");
                self.push_string(path);
                self.out.push_str(" as ");
                self.out.push_str(alias);
            }
        }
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
        self.format_prop_block(&c.props);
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
        self.format_stmt_block(&film.body);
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
        self.format_stmt_block(&ep.body);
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
        self.format_stmt_block(&seq.body);
    }

    fn format_time_range(&mut self, range: &TimeRange) {
        self.out.push('[');
        self.format_expr(range.start);
        self.out.push_str(" .. ");
        self.format_expr(range.end);
        self.out.push(']');
    }

    fn format_stmt_block(&mut self, stmts: &[StmtId]) {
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
            let next_is_prop = stmts
                .get(i + 1)
                .is_some_and(|id| matches!(self.ast.stmt(*id).kind, StmtKind::Property(_)));
            self.format_stmt(stmt, next_is_prop);
        }
        self.indent -= 1;
        self.push_indent();
        self.out.push('}');
    }

    fn format_stmt(&mut self, stmt: &StmtNode, trailing_comma_if_prop: bool) {
        match &stmt.kind {
            StmtKind::Source { name, init, config } => {
                self.push_indent();
                self.out.push_str("source ");
                self.out.push_str(name);
                self.out.push_str(" = ");
                self.format_expr(*init);
                if !config.is_empty() {
                    self.out.push(' ');
                    self.format_prop_block(config);
                }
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
                    self.format_prop_block(config);
                }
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
                    self.format_prop_block(config);
                }
                self.out.push('\n');
            }
            StmtKind::Canon(c) => self.format_canon(c),
            StmtKind::Sequence(seq) => {
                self.format_sequence(seq);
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
                        self.out.push_str(";\n");
                    }
                    ShotBody::Block(props) => {
                        self.out.push(' ');
                        self.format_prop_block(props);
                        self.out.push('\n');
                    }
                }
            }
            StmtKind::State { props } => {
                self.push_indent();
                self.out.push_str("state ");
                self.format_prop_block(props);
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
                self.out.push('\n');
            }
            StmtKind::ExportState { path } => {
                self.push_indent();
                self.out.push_str("export state -> ");
                self.push_string(path);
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
                self.out.push('\n');
            }
        }
    }

    fn format_prop_block(&mut self, props: &[Prop]) {
        self.out.push_str("{\n");
        self.indent += 1;
        for (i, prop) in props.iter().enumerate() {
            self.push_indent();
            self.out.push_str(&prop.key);
            self.out.push_str(": ");
            self.format_expr(prop.value);
            if i + 1 < props.len() {
                self.out.push(',');
            }
            self.out.push('\n');
        }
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
                self.format_prop_block(props);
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
}
