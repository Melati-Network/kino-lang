use crate::ast::*;
use crate::token::{Token, TokenKind};
use kino_diagnostic::{codes, Diagnostic, Span};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    ast: SceneAst,
    errors: Vec<Diagnostic>,
}

impl Parser {
    pub fn new(file: impl Into<String>, tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            ast: SceneAst::new(file),
            errors: Vec::new(),
        }
    }

    pub fn parse(mut self) -> Result<SceneAst, Vec<Diagnostic>> {
        while !self.is_eof() {
            match self.parse_top_level_item() {
                Some(item) => self.ast.items.push(item),
                None => self.synchronize_top_level(),
            }
        }
        if self.errors.is_empty() {
            Ok(self.ast)
        } else {
            Err(self.errors)
        }
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("tokens always ends with Eof"))
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1)
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, expected_desc: &str) -> Option<Token> {
        if self.check(kind) {
            Some(self.bump())
        } else {
            let tok = self.peek().clone();
            self.error(
                tok.span,
                "parser.expect",
                format!("Expected {expected_desc}, found {:?}", tok.kind),
                format!("Insert {expected_desc} at this location."),
            );
            None
        }
    }

    fn error(
        &mut self,
        span: Span,
        entity: impl Into<String>,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.errors
            .push(Diagnostic::error(codes::E_PARSE_ERROR, span, entity, hint).with_message(message));
    }

    fn expect_ident_or_key(&mut self, context: &str) -> Option<(String, Span)> {
        let tok = self.peek().clone();
        let name = match &tok.kind {
            TokenKind::Ident(s) => Some(s.clone()),
            TokenKind::KwFrom => Some("from".to_string()),
            TokenKind::KwAs => Some("as".to_string()),
            TokenKind::KwState => Some("state".to_string()),
            TokenKind::KwCanon => Some("canon".to_string()),
            TokenKind::KwLocalization => Some("localization".to_string()),
            TokenKind::KwMasterTargets => Some("master_targets".to_string()),
            TokenKind::KwFilm => Some("film".to_string()),
            TokenKind::KwEpisode => Some("episode".to_string()),
            TokenKind::KwRequires => Some("requires".to_string()),
            TokenKind::KwContinuity => Some("continuity".to_string()),
            TokenKind::KwSource => Some("source".to_string()),
            TokenKind::KwDramaturgy => Some("dramaturgy".to_string()),
            TokenKind::KwAdaptWindow => Some("adapt_window".to_string()),
            TokenKind::KwSequence => Some("sequence".to_string()),
            TokenKind::KwShot => Some("shot".to_string()),
            TokenKind::KwTransition => Some("transition".to_string()),
            TokenKind::KwTo => Some("to".to_string()),
            TokenKind::KwReason => Some("reason".to_string()),
            TokenKind::KwExport => Some("export".to_string()),
            _ => None,
        };
        if let Some(n) = name {
            self.bump();
            Some((n, tok.span))
        } else {
            self.error(
                tok.span,
                context,
                format!("Expected identifier, found {:?}", tok.kind),
                "Provide a valid KINO identifier (letters, digits, underscores).",
            );
            None
        }
    }

    fn expect_string(&mut self, context: &str) -> Option<(String, Span)> {
        let tok = self.peek().clone();
        if let TokenKind::StringLit(s) = tok.kind {
            self.bump();
            Some((s, tok.span))
        } else {
            self.error(
                tok.span,
                context,
                format!("Expected string literal, found {:?}", tok.kind),
                "Wrap the value in double quotes, e.g. \"value\".",
            );
            None
        }
    }

    fn synchronize_top_level(&mut self) {
        while !self.is_eof() {
            match self.peek().kind {
                TokenKind::KwImport
                | TokenKind::KwCanon
                | TokenKind::KwLocalization
                | TokenKind::KwMasterTargets
                | TokenKind::KwFilm
                | TokenKind::KwEpisode
                | TokenKind::KwSequence => break,
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn parse_top_level_item(&mut self) -> Option<TopLevelItem> {
        match self.peek().kind {
            TokenKind::KwImport => self.parse_import().map(TopLevelItem::Import),
            TokenKind::KwCanon => self.parse_canon().map(TopLevelItem::Canon),
            TokenKind::KwLocalization => self.parse_localization().map(TopLevelItem::Localization),
            TokenKind::KwMasterTargets => {
                self.parse_master_targets().map(TopLevelItem::MasterTargets)
            }
            TokenKind::KwFilm => self.parse_film().map(TopLevelItem::Film),
            TokenKind::KwEpisode => self.parse_episode().map(TopLevelItem::Episode),
            TokenKind::KwSequence => self.parse_sequence().map(TopLevelItem::Sequence),
            _ => {
                let tok = self.bump();
                self.error(
                    tok.span,
                    "parser.top_level",
                    format!("Unexpected top-level token {:?}", tok.kind),
                    "Top-level declarations must start with `import`, `canon`, `localization`, `master_targets`, `film`, `episode`, or `sequence`.",
                );
                None
            }
        }
    }

    fn parse_import(&mut self) -> Option<ImportDecl> {
        let start = self.expect(&TokenKind::KwImport, "`import`")?.span;
        if self.eat(&TokenKind::KwState) {
            self.expect(&TokenKind::KwFrom, "`from`")?;
            let (path, _) = self.expect_string("import.state.path")?;
            self.expect(&TokenKind::KwAs, "`as`")?;
            let (alias, end_span) = self.expect_ident_or_key("import.state.alias")?;
            self.eat(&TokenKind::Semicolon);
            return Some(ImportDecl::State {
                path,
                alias,
                span: start.merge(&end_span),
            });
        }

        let (first, mut end_span) = self.expect_ident_or_key("import.module")?;
        let mut path = vec![first];
        let mut wildcard = false;
        while self.eat(&TokenKind::Dot) {
            if self.eat(&TokenKind::Star) {
                wildcard = true;
                end_span = self.tokens[self.pos - 1].span.clone();
                break;
            }
            let (seg, seg_span) = self.expect_ident_or_key("import.module.segment")?;
            end_span = seg_span;
            path.push(seg);
        }
        self.eat(&TokenKind::Semicolon);
        Some(ImportDecl::Module {
            path,
            wildcard,
            span: start.merge(&end_span),
        })
    }

    fn parse_canon(&mut self) -> Option<CanonDecl> {
        let start = self.expect(&TokenKind::KwCanon, "`canon`")?.span;
        let (name, _) = self.expect_ident_or_key("canon.name")?;
        let from_path = if self.eat(&TokenKind::KwFrom) {
            Some(self.expect_string("canon.from")?.0)
        } else {
            None
        };
        let (props, end_span) = self.parse_prop_block("canon")?;
        Some(CanonDecl {
            name,
            from_path,
            props,
            span: start.merge(&end_span),
        })
    }

    fn parse_localization(&mut self) -> Option<LocalizationDecl> {
        let start = self
            .expect(&TokenKind::KwLocalization, "`localization`")?
            .span;
        let (name, _) = self.expect_ident_or_key("localization.name")?;
        let (props, end_span) = self.parse_prop_block("localization")?;
        Some(LocalizationDecl {
            name,
            props,
            span: start.merge(&end_span),
        })
    }

    fn parse_master_targets(&mut self) -> Option<MasterTargetsDecl> {
        let start = self
            .expect(&TokenKind::KwMasterTargets, "`master_targets`")?
            .span;
        let (name, _) = self.expect_ident_or_key("master_targets.name")?;
        let (props, end_span) = self.parse_prop_block("master_targets")?;
        Some(MasterTargetsDecl {
            name,
            props,
            span: start.merge(&end_span),
        })
    }

    fn parse_film(&mut self) -> Option<FilmDecl> {
        let start = self.expect(&TokenKind::KwFilm, "`film`")?.span;
        let (title, _) = self.expect_string("film.title")?;
        let params = if self.check(&TokenKind::LParen) {
            self.parse_arg_list()?
        } else {
            Vec::new()
        };
        let (body, end_span) = self.parse_stmt_block()?;
        Some(FilmDecl {
            title,
            params,
            body,
            span: start.merge(&end_span),
        })
    }

    fn parse_episode(&mut self) -> Option<EpisodeDecl> {
        let start = self.expect(&TokenKind::KwEpisode, "`episode`")?.span;
        let (name, _) = self.expect_ident_or_key("episode.name")?;
        let params = if self.check(&TokenKind::LParen) {
            self.parse_arg_list()?
        } else {
            Vec::new()
        };
        let requires_continuity = if self.eat(&TokenKind::KwRequires) {
            self.expect(&TokenKind::KwContinuity, "`continuity`")?;
            self.expect(&TokenKind::LParen, "`(`")?;
            let (state_ident, _) = self.expect_ident_or_key("episode.continuity")?;
            self.expect(&TokenKind::RParen, "`)`")?;
            Some(state_ident)
        } else {
            None
        };
        let (body, end_span) = self.parse_stmt_block()?;
        Some(EpisodeDecl {
            name,
            params,
            requires_continuity,
            body,
            span: start.merge(&end_span),
        })
    }

    fn parse_sequence(&mut self) -> Option<SequenceDecl> {
        let start = self.expect(&TokenKind::KwSequence, "`sequence`")?.span;
        let (name, _) = self.expect_ident_or_key("sequence.name")?;
        let range = self.parse_time_range()?;
        let from_expr = if self.eat(&TokenKind::KwFrom) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        let (body, end_span) = self.parse_stmt_block()?;
        Some(SequenceDecl {
            name,
            range,
            from_expr,
            body,
            span: start.merge(&end_span),
        })
    }

    fn parse_time_range(&mut self) -> Option<TimeRange> {
        let lbr = self.expect(&TokenKind::LBracket, "`[`")?.span;
        let start = self.parse_primary_or_postfix_expr()?;
        self.expect(&TokenKind::DotDot, "`..`")?;
        let end = self.parse_primary_or_postfix_expr()?;
        let rbr = self.expect(&TokenKind::RBracket, "`]`")?.span;
        Some(TimeRange {
            start,
            end,
            span: lbr.merge(&rbr),
        })
    }

    fn parse_stmt_block(&mut self) -> Option<(Vec<StmtId>, Span)> {
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        while !self.is_eof() && !self.check(&TokenKind::RBrace) {
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            } else {
                // Synchronize within block
                while !self.is_eof()
                    && !self.check(&TokenKind::RBrace)
                    && !self.check(&TokenKind::Semicolon)
                    && !self.check(&TokenKind::Comma)
                {
                    self.bump();
                }
                self.eat(&TokenKind::Semicolon);
                self.eat(&TokenKind::Comma);
            }
            // Optional separators between statements/properties
            self.eat(&TokenKind::Comma);
            self.eat(&TokenKind::Semicolon);
        }
        let rbrace = self.expect(&TokenKind::RBrace, "`}`")?.span;
        Some((stmts, rbrace))
    }

    fn parse_stmt(&mut self) -> Option<StmtId> {
        let span_start = self.peek().span.clone();
        // Check if it is a property `<key>: <value>` first when peek_next is Colon
        if self
            .peek_next()
            .is_some_and(|t| matches!(t.kind, TokenKind::Colon))
        {
            let prop = self.parse_prop()?;
            let span = prop.span.clone();
            return Some(self.ast.alloc_stmt(StmtNode {
                kind: StmtKind::Property(prop),
                span,
            }));
        }

        match self.peek().kind {
            TokenKind::KwSource => {
                self.bump();
                let (name, _) = self.expect_ident_or_key("source.name")?;
                self.expect(&TokenKind::Equals, "`=`")?;
                let init = self.parse_expr()?;
                let (config, end_span) = if self.check(&TokenKind::LBrace) {
                    self.parse_prop_block("source")?
                } else {
                    (Vec::new(), self.ast.expr(init).span.clone())
                };
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Source { name, init, config },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwDramaturgy => {
                self.bump();
                let (name, _) = self.expect_ident_or_key("dramaturgy.name")?;
                self.expect(&TokenKind::Equals, "`=`")?;
                let init = self.parse_expr()?;
                let (config, end_span) = if self.check(&TokenKind::LBrace) {
                    self.parse_prop_block("dramaturgy")?
                } else {
                    (Vec::new(), self.ast.expr(init).span.clone())
                };
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Dramaturgy { name, init, config },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwAdaptWindow => {
                self.bump();
                let (name, _) = self.expect_ident_or_key("adapt_window.name")?;
                self.expect(&TokenKind::Equals, "`=`")?;
                let init = self.parse_expr()?;
                let (config, end_span) = if self.check(&TokenKind::LBrace) {
                    self.parse_prop_block("adapt_window")?
                } else {
                    (Vec::new(), self.ast.expr(init).span.clone())
                };
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::AdaptWindow { name, init, config },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwCanon => {
                let canon = self.parse_canon()?;
                let span = canon.span.clone();
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Canon(canon),
                    span,
                }))
            }
            TokenKind::KwSequence => {
                let seq = self.parse_sequence()?;
                let span = seq.span.clone();
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Sequence(seq),
                    span,
                }))
            }
            TokenKind::KwShot => {
                self.bump();
                let (name, _) = self.expect_ident_or_key("shot.name")?;
                let range = self.parse_time_range()?;
                let (body, end_span) = if self.eat(&TokenKind::Colon) {
                    let expr = self.parse_expr()?;
                    let end = self.ast.expr(expr).span.clone();
                    (ShotBody::Expr(expr), end)
                } else {
                    let (props, end) = self.parse_prop_block("shot")?;
                    (ShotBody::Block(props), end)
                };
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Shot { name, range, body },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwState => {
                self.bump();
                let (props, end_span) = self.parse_prop_block("state")?;
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::State { props },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwTransition => {
                self.bump();
                let (entity, _) = self.expect_ident_or_key("transition.entity")?;
                self.expect(&TokenKind::KwFrom, "`from`")?;
                let (from_val, _) = self.expect_string("transition.from")?;
                self.expect(&TokenKind::KwTo, "`to`")?;
                let (to_val, mut end_span) = self.expect_string("transition.to")?;
                let reason = if self.eat(&TokenKind::KwReason) {
                    let (r, r_span) = self.expect_string("transition.reason")?;
                    end_span = r_span;
                    Some(r)
                } else {
                    None
                };
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::Transition {
                        entity,
                        from_val,
                        to_val,
                        reason,
                    },
                    span: span_start.merge(&end_span),
                }))
            }
            TokenKind::KwExport => {
                self.bump();
                self.expect(&TokenKind::KwState, "`state`")?;
                self.expect(&TokenKind::Arrow, "`->`")?;
                let (path, end_span) = self.expect_string("export.state.path")?;
                Some(self.ast.alloc_stmt(StmtNode {
                    kind: StmtKind::ExportState { path },
                    span: span_start.merge(&end_span),
                }))
            }
            _ => {
                let tok = self.peek().clone();
                self.error(
                    tok.span,
                    "parser.stmt",
                    format!("Unexpected statement starting with {:?}", tok.kind),
                    "Expected a statement (`source`, `dramaturgy`, `adapt_window`, `canon`, `sequence`, `shot`, `state`, `transition`, `export state`) or property (`key: value`).",
                );
                None
            }
        }
    }

    fn parse_prop_block(&mut self, _ctx: &str) -> Option<(Vec<Prop>, Span)> {
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut props = Vec::new();
        while !self.is_eof() && !self.check(&TokenKind::RBrace) {
            if let Some(prop) = self.parse_prop() {
                props.push(prop);
            } else {
                while !self.is_eof()
                    && !self.check(&TokenKind::RBrace)
                    && !self.check(&TokenKind::Comma)
                    && !self.check(&TokenKind::Semicolon)
                {
                    self.bump();
                }
            }
            self.eat(&TokenKind::Comma);
            self.eat(&TokenKind::Semicolon);
        }
        let end = self.expect(&TokenKind::RBrace, "`}`")?.span;
        Some((props, end))
    }

    fn parse_prop(&mut self) -> Option<Prop> {
        let (key, key_span) = self.expect_ident_or_key("property.key")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let value = self.parse_expr()?;
        let end_span = self.ast.expr(value).span.clone();
        Some(Prop {
            key,
            value,
            span: key_span.merge(&end_span),
        })
    }

    fn parse_arg_list(&mut self) -> Option<Vec<Arg>> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.is_eof() && !self.check(&TokenKind::RParen) {
            let arg_start = self.peek().span.clone();
            let is_named = self
                .peek_next()
                .is_some_and(|t| matches!(t.kind, TokenKind::Colon))
                && !matches!(
                    self.peek().kind,
                    TokenKind::Number(_)
                        | TokenKind::Physical(_)
                        | TokenKind::AspectRatio(_)
                        | TokenKind::StringLit(_)
                );
            if is_named {
                let (name, _) = self.expect_ident_or_key("arg.name")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let value = self.parse_expr()?;
                let end = self.ast.expr(value).span.clone();
                args.push(Arg {
                    name: Some(name),
                    value,
                    span: arg_start.merge(&end),
                });
            } else {
                let value = self.parse_expr()?;
                let end = self.ast.expr(value).span.clone();
                args.push(Arg {
                    name: None,
                    value,
                    span: arg_start.merge(&end),
                });
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        Some(args)
    }

    fn parse_expr(&mut self) -> Option<ExprId> {
        let lhs = self.parse_primary_or_postfix_expr()?;
        if self.eat(&TokenKind::DotDot) {
            let rhs = self.parse_primary_or_postfix_expr()?;
            let span = self.ast.expr(lhs).span.merge(&self.ast.expr(rhs).span);
            return Some(self.ast.alloc_expr(ExprNode {
                kind: ExprKind::Range {
                    start: lhs,
                    end: rhs,
                },
                span,
            }));
        }
        Some(lhs)
    }

    fn parse_primary_or_postfix_expr(&mut self) -> Option<ExprId> {
        let mut expr = self.parse_primary_expr()?;
        loop {
            if self.check(&TokenKind::LParen) {
                let args = self.parse_arg_list()?;
                let end_span = self.tokens[self.pos - 1].span.clone();
                let span = self.ast.expr(expr).span.merge(&end_span);
                expr = self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Call { callee: expr, args },
                    span,
                });
            } else if self.eat(&TokenKind::Dot) {
                let (field, field_span) = self.expect_ident_or_key("expr.member")?;
                let span = self.ast.expr(expr).span.merge(&field_span);
                expr = self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Member {
                        object: expr,
                        field,
                    },
                    span,
                });
            } else if self.eat(&TokenKind::LBracket) {
                let index = self.parse_expr()?;
                let rbr = self.expect(&TokenKind::RBracket, "`]`")?.span;
                let span = self.ast.expr(expr).span.merge(&rbr);
                expr = self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Index {
                        object: expr,
                        index,
                    },
                    span,
                });
            } else if self.check(&TokenKind::LBrace)
                && matches!(self.ast.expr(expr).kind, ExprKind::StringLit(_))
            {
                // Supports `anchor_image: "pelabuhan_pagi.jpg" { depth_parallax: true, ... }`
                let (props, end_span) = self.parse_prop_block("block_value")?;
                let span = self.ast.expr(expr).span.merge(&end_span);
                expr = self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::BlockValue { base: expr, props },
                    span,
                });
            } else {
                break;
            }
        }
        Some(expr)
    }

    fn parse_primary_expr(&mut self) -> Option<ExprId> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::StringLit(s) => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::StringLit(s),
                    span: tok.span,
                }))
            }
            TokenKind::Number(n) => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Number(n),
                    span: tok.span,
                }))
            }
            TokenKind::Physical(pv) => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Physical(pv),
                    span: tok.span,
                }))
            }
            TokenKind::AspectRatio(ar) => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::AspectRatio(ar),
                    span: tok.span,
                }))
            }
            TokenKind::Resolution(res) => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Resolution(res),
                    span: tok.span,
                }))
            }
            TokenKind::KwTrue => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Bool(true),
                    span: tok.span,
                }))
            }
            TokenKind::KwFalse => {
                self.bump();
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Bool(false),
                    span: tok.span,
                }))
            }
            TokenKind::LBracket => {
                let start = self.bump().span;
                let mut elems = Vec::new();
                while !self.is_eof() && !self.check(&TokenKind::RBracket) {
                    if let Some(el) = self.parse_expr() {
                        elems.push(el);
                    } else {
                        break;
                    }
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let end = self.expect(&TokenKind::RBracket, "`]`")?.span;
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Array(elems),
                    span: start.merge(&end),
                }))
            }
            TokenKind::Ident(_)
            | TokenKind::KwState
            | TokenKind::KwSource
            | TokenKind::KwCanon
            | TokenKind::KwFilm
            | TokenKind::KwEpisode
            | TokenKind::KwSequence
            | TokenKind::KwShot => {
                let (name, span) = self.expect_ident_or_key("expr.ident")?;
                Some(self.ast.alloc_expr(ExprNode {
                    kind: ExprKind::Ident(name),
                    span,
                }))
            }
            _ => {
                self.error(
                    tok.span,
                    "parser.expr",
                    format!("Expected expression, found {:?}", tok.kind),
                    "Provide a valid literal, physical unit value, identifier, call, or array.",
                );
                None
            }
        }
    }
}
