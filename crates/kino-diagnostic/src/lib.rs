use serde::{Deserialize, Serialize};
use std::fmt;

/// Standard KINO compiler diagnostic error codes for AI self-healing loops.
pub mod codes {
    pub const E_LEX_ERROR: &str = "E_LEX_ERROR";
    pub const E_PARSE_ERROR: &str = "E_PARSE_ERROR";
    pub const E_CONTINUITY_MISMATCH: &str = "E_CONTINUITY_MISMATCH";
    pub const E_INVALID_TIMELINE_RANGE: &str = "E_INVALID_TIMELINE_RANGE";
    pub const E_TIMELINE_OVERLAP: &str = "E_TIMELINE_OVERLAP";
    pub const E_TIMELINE_GAP: &str = "E_TIMELINE_GAP";
    pub const E_TIMELINE_EXCEEDS_TARGET: &str = "E_TIMELINE_EXCEEDS_TARGET";
    pub const E_INVALID_PHYSICAL_UNIT: &str = "E_INVALID_PHYSICAL_UNIT";
    pub const E_OUT_OF_RANGE_VALUE: &str = "E_OUT_OF_RANGE_VALUE";
    pub const E_FIDELITY_VIOLATION: &str = "E_FIDELITY_VIOLATION";
    pub const E_MISSING_STATE_FILE: &str = "E_MISSING_STATE_FILE";
    pub const E_INVALID_STATE_FILE: &str = "E_INVALID_STATE_FILE";
    pub const E_LOCKSTEP_HASH_MISMATCH: &str = "E_LOCKSTEP_HASH_MISMATCH";
    pub const E_DUPLICATE_PUBLISH: &str = "E_DUPLICATE_PUBLISH";
    pub const E_MISSING_CANON_FILE: &str = "E_MISSING_CANON_FILE";
    pub const E_UNKNOWN_CANON_ENTITY: &str = "E_UNKNOWN_CANON_ENTITY";
}

/// Source location span (1-indexed line and column).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub file: String,
    pub line: usize,
    pub col: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_col: Option<usize>,
}

impl Span {
    pub fn new(file: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            file: file.into(),
            line,
            col,
            end_line: None,
            end_col: None,
        }
    }

    pub fn with_end(
        file: impl Into<String>,
        line: usize,
        col: usize,
        end_line: usize,
        end_col: usize,
    ) -> Self {
        Self {
            file: file.into(),
            line,
            col,
            end_line: Some(end_line),
            end_col: Some(end_col),
        }
    }

    pub fn merge(&self, other: &Span) -> Span {
        Span {
            file: self.file.clone(),
            line: self.line,
            col: self.col,
            end_line: other.end_line.or(Some(other.line)),
            end_col: other.end_col.or(Some(other.col)),
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.col)
    }
}

/// Top-level compilation status emitted for autonomous AI self-healing loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CompileStatus {
    Ok,
    CompileError,
}

/// Structured, deterministic compiler diagnostic matching KINO v2.0-unified spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub status: CompileStatus,
    pub error_code: String,
    pub file: String,
    pub span: Span,
    pub entity: String,
    pub expected_from_prev_state: Option<String>,
    pub found_in_current: Option<String>,
    pub auto_fix_hint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Diagnostic {
    pub fn error(
        error_code: impl Into<String>,
        span: Span,
        entity: impl Into<String>,
        auto_fix_hint: impl Into<String>,
    ) -> Self {
        let file = span.file.clone();
        Self {
            status: CompileStatus::CompileError,
            error_code: error_code.into(),
            file,
            span,
            entity: entity.into(),
            expected_from_prev_state: None,
            found_in_current: None,
            auto_fix_hint: auto_fix_hint.into(),
            message: None,
        }
    }

    pub fn with_expected(mut self, expected: impl Into<String>) -> Self {
        self.expected_from_prev_state = Some(expected.into());
        self
    }

    pub fn with_found(mut self, found: impl Into<String>) -> Self {
        self.found_in_current = Some(found.into());
        self
    }

    pub fn with_message(mut self, msg: impl Into<String>) -> Self {
        self.message = Some(msg.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} ({})",
            self.error_code, self.span, self.entity
        )?;
        if let Some(msg) = &self.message {
            write!(f, ": {msg}")?;
        }
        if let (Some(exp), Some(found)) =
            (&self.expected_from_prev_state, &self.found_in_current)
        {
            write!(f, " [expected: {exp}, found: {found}]")?;
        }
        write!(f, "\n  hint: {}", self.auto_fix_hint)
    }
}

/// Aggregated check report returned by `kino check --format json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub status: CompileStatus,
    pub file: String,
    pub error_count: usize,
    pub diagnostics: Vec<Diagnostic>,
}

impl DiagnosticReport {
    pub fn ok(file: impl Into<String>) -> Self {
        Self {
            status: CompileStatus::Ok,
            file: file.into(),
            error_count: 0,
            diagnostics: Vec::new(),
        }
    }

    pub fn from_diagnostics(file: impl Into<String>, diagnostics: Vec<Diagnostic>) -> Self {
        let error_count = diagnostics.len();
        let status = if error_count == 0 {
            CompileStatus::Ok
        } else {
            CompileStatus::CompileError
        };
        Self {
            status,
            file: file.into(),
            error_count,
            diagnostics,
        }
    }

    pub fn is_ok(&self) -> bool {
        self.status == CompileStatus::Ok
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_compile_status_screaming_snake_case() {
        let diag = Diagnostic::error(
            codes::E_CONTINUITY_MISMATCH,
            Span::new("ep_002.kino", 12, 5),
            "ep_002.armor_state",
            "Inherit armor_state from PrevState or add explicit transition.",
        )
        .with_expected("Damaged_Cracked")
        .with_found("Pristine");

        let json = serde_json::to_string(&diag).expect("serialize diagnostic");
        assert!(json.contains("\"status\":\"COMPILE_ERROR\""));
        assert!(json.contains("\"error_code\":\"E_CONTINUITY_MISMATCH\""));
        assert!(json.contains("\"expected_from_prev_state\":\"Damaged_Cracked\""));
        assert!(json.contains("\"found_in_current\":\"Pristine\""));
    }

    #[test]
    fn report_ok_when_empty() {
        let report = DiagnosticReport::from_diagnostics("ep_001.kino", vec![]);
        assert!(report.is_ok());
        assert_eq!(report.status, CompileStatus::Ok);
        assert_eq!(report.error_count, 0);
    }
}
