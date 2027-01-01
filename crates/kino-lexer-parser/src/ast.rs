use crate::token::{AspectRatio, PhysicalValue, Resolution};
use kino_diagnostic::Span;
use serde::{Deserialize, Serialize};

/// Arena index for expressions in `SceneAst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExprId(pub usize);

/// Arena index for statements in `SceneAst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StmtId(pub usize);

/// A source comment (`// ...` or `/* ... */`) captured by the lexer for formatting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub text: String,
    pub span: Span,
}

/// Flat, arena-allocated AST representing a compiled `.kino` source file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneAst {
    pub file: String,
    pub items: Vec<TopLevelItem>,
    pub stmts: Vec<StmtNode>,
    pub exprs: Vec<ExprNode>,
    #[serde(default)]
    pub comments: Vec<Comment>,
}

impl SceneAst {
    pub fn new(file: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            items: Vec::new(),
            stmts: Vec::new(),
            exprs: Vec::new(),
            comments: Vec::new(),
        }
    }

    pub fn alloc_expr(&mut self, node: ExprNode) -> ExprId {
        let id = ExprId(self.exprs.len());
        self.exprs.push(node);
        id
    }

    pub fn alloc_stmt(&mut self, node: StmtNode) -> StmtId {
        let id = StmtId(self.stmts.len());
        self.stmts.push(node);
        id
    }

    pub fn expr(&self, id: ExprId) -> &ExprNode {
        &self.exprs[id.0]
    }

    pub fn stmt(&self, id: StmtId) -> &StmtNode {
        &self.stmts[id.0]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TopLevelItem {
    Import(ImportDecl),
    Canon(CanonDecl),
    Localization(LocalizationDecl),
    MasterTargets(MasterTargetsDecl),
    Film(FilmDecl),
    Episode(EpisodeDecl),
    Sequence(SequenceDecl),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ImportDecl {
    Module {
        path: Vec<String>,
        wildcard: bool,
        span: Span,
    },
    State {
        path: String,
        alias: String,
        span: Span,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonDecl {
    pub name: String,
    pub from_path: Option<String>,
    pub props: Vec<Prop>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalizationDecl {
    pub name: String,
    pub props: Vec<Prop>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterTargetsDecl {
    pub name: String,
    pub props: Vec<Prop>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilmDecl {
    pub title: String,
    pub params: Vec<Arg>,
    pub body: Vec<StmtId>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeDecl {
    pub name: String,
    pub params: Vec<Arg>,
    pub requires_continuity: Option<String>,
    pub body: Vec<StmtId>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceDecl {
    pub name: String,
    pub range: TimeRange,
    pub from_expr: Option<ExprId>,
    pub body: Vec<StmtId>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: ExprId,
    pub end: ExprId,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StmtNode {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StmtKind {
    Source {
        name: String,
        init: ExprId,
        config: Vec<Prop>,
    },
    Dramaturgy {
        name: String,
        init: ExprId,
        config: Vec<Prop>,
    },
    AdaptWindow {
        name: String,
        init: ExprId,
        config: Vec<Prop>,
    },
    Canon(CanonDecl),
    Sequence(SequenceDecl),
    Shot {
        name: String,
        range: TimeRange,
        body: ShotBody,
    },
    State {
        props: Vec<Prop>,
    },
    Transition {
        entity: String,
        from_val: String,
        to_val: String,
        reason: Option<String>,
    },
    ExportState {
        path: String,
    },
    Property(Prop),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ShotBody {
    Expr(ExprId),
    Block(Vec<Prop>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prop {
    pub key: String,
    pub value: ExprId,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Arg {
    pub name: Option<String>,
    pub value: ExprId,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExprNode {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ExprKind {
    Ident(String),
    StringLit(String),
    Bool(bool),
    Number(f64),
    Physical(PhysicalValue),
    AspectRatio(AspectRatio),
    Resolution(Resolution),
    Array(Vec<ExprId>),
    Range {
        start: ExprId,
        end: ExprId,
    },
    Call {
        callee: ExprId,
        args: Vec<Arg>,
    },
    Member {
        object: ExprId,
        field: String,
    },
    Index {
        object: ExprId,
        index: ExprId,
    },
    BlockValue {
        base: ExprId,
        props: Vec<Prop>,
    },
}
