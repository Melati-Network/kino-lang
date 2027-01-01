use crate::ast::Comment;
use crate::token::{AspectRatio, PhysicalValue, Resolution, Token, TokenKind, UnitKind};
use kino_diagnostic::{codes, Diagnostic, Span};

pub struct Lexer<'a> {
    file: String,
    src: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
    errors: Vec<Diagnostic>,
    comments: Vec<Comment>,
}

impl<'a> Lexer<'a> {
    pub fn new(file: impl Into<String>, input: &'a str) -> Self {
        Self {
            file: file.into(),
            src: input.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            errors: Vec::new(),
            comments: Vec::new(),
        }
    }

    pub fn tokenize(self) -> Result<Vec<Token>, Vec<Diagnostic>> {
        self.tokenize_with_comments().map(|(tokens, _)| tokens)
    }

    pub fn tokenize_with_comments(mut self) -> Result<(Vec<Token>, Vec<Comment>), Vec<Diagnostic>> {
        let mut tokens = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.is_eof() {
                tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::new(&self.file, self.line, self.col),
                });
                break;
            }
            if let Some(tok) = self.next_token() {
                tokens.push(tok);
            }
        }
        if self.errors.is_empty() {
            Ok((tokens, self.comments))
        } else {
            Err(self.errors)
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.src.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let ch = self.peek()?;
        self.pos += 1;
        if ch == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(c) = self.peek() {
                if c.is_ascii_whitespace() {
                    self.bump();
                } else {
                    break;
                }
            }
            // Line comment `//`
            if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'/') {
                let start_line = self.line;
                let start_col = self.col;
                let mut bytes = Vec::new();
                let mut end_line = self.line;
                let mut end_col = self.col;
                while let Some(c) = self.peek() {
                    if c == b'\n' {
                        end_line = self.line;
                        end_col = self.col;
                        self.bump();
                        break;
                    }
                    bytes.push(c);
                    self.bump();
                    end_line = self.line;
                    end_col = self.col;
                }
                while bytes.last() == Some(&b'\r') {
                    bytes.pop();
                }
                let text = String::from_utf8_lossy(&bytes).into_owned();
                self.comments.push(Comment {
                    text,
                    span: Span::with_end(&self.file, start_line, start_col, end_line, end_col),
                });
                continue;
            }
            // Block comment `/* ... */`
            if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'*') {
                let start_line = self.line;
                let start_col = self.col;
                let mut bytes = Vec::new();
                bytes.push(self.bump().unwrap());
                bytes.push(self.bump().unwrap());
                let mut closed = false;
                while !self.is_eof() {
                    if self.peek() == Some(b'*') && self.peek_at(1) == Some(b'/') {
                        bytes.push(self.bump().unwrap());
                        bytes.push(self.bump().unwrap());
                        closed = true;
                        break;
                    }
                    bytes.push(self.bump().unwrap());
                }
                if closed {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    self.comments.push(Comment {
                        text,
                        span: Span::with_end(
                            &self.file,
                            start_line,
                            start_col,
                            self.line,
                            self.col,
                        ),
                    });
                } else {
                    self.errors.push(
                        Diagnostic::error(
                            codes::E_LEX_ERROR,
                            Span::new(&self.file, start_line, start_col),
                            "lexer.comment",
                            "Close the block comment with `*/`.",
                        )
                        .with_message("Unterminated block comment"),
                    );
                }
                continue;
            }
            break;
        }
    }

    fn next_token(&mut self) -> Option<Token> {
        let start_line = self.line;
        let start_col = self.col;
        let c = self.peek()?;

        // String literal
        if c == b'"' {
            return self.lex_string(start_line, start_col);
        }

        // Aperture literal: `f/1.8`, `f/4.0`
        if c == b'f'
            && self.peek_at(1) == Some(b'/')
            && self.peek_at(2).is_some_and(|d| d.is_ascii_digit())
        {
            return self.lex_aperture(start_line, start_col);
        }

        // Signed number or physical value: `-14LUFS`, `+1.5EV`, `-2m`
        if (c == b'-' || c == b'+') && self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
            return self.lex_number_or_unit(start_line, start_col);
        }

        // Unsigned number, physical value, timecode, aspect ratio, or resolution
        if c.is_ascii_digit() {
            return self.lex_number_or_unit(start_line, start_col);
        }

        // Identifiers & keywords
        if c.is_ascii_alphabetic() || c == b'_' {
            return Some(self.lex_ident_or_keyword(start_line, start_col));
        }

        // Multi-char punctuation
        if c == b'.' && self.peek_at(1) == Some(b'.') {
            self.bump();
            self.bump();
            return Some(Token {
                kind: TokenKind::DotDot,
                span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
            });
        }
        if c == b'-' && self.peek_at(1) == Some(b'>') {
            self.bump();
            self.bump();
            return Some(Token {
                kind: TokenKind::Arrow,
                span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
            });
        }

        // Single-char punctuation
        self.bump();
        let kind = match c {
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b':' => TokenKind::Colon,
            b',' => TokenKind::Comma,
            b';' => TokenKind::Semicolon,
            b'=' => TokenKind::Equals,
            b'.' => TokenKind::Dot,
            b'*' => TokenKind::Star,
            other => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::new(&self.file, start_line, start_col),
                        "lexer.char",
                        "Remove or replace the unexpected character with valid KINO syntax.",
                    )
                    .with_found(format!("'{}'", other as char))
                    .with_message(format!("Unexpected character '{}'", other as char)),
                );
                return None;
            }
        };

        Some(Token {
            kind,
            span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
        })
    }

    fn lex_string(&mut self, start_line: usize, start_col: usize) -> Option<Token> {
        self.bump(); // opening quote
        let mut buf = String::new();
        while let Some(c) = self.bump() {
            match c {
                b'"' => {
                    return Some(Token {
                        kind: TokenKind::StringLit(buf),
                        span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
                    });
                }
                b'\\' => {
                    if let Some(esc) = self.bump() {
                        match esc {
                            b'n' => buf.push('\n'),
                            b't' => buf.push('\t'),
                            b'r' => buf.push('\r'),
                            b'"' => buf.push('"'),
                            b'\\' => buf.push('\\'),
                            other => {
                                buf.push('\\');
                                buf.push(other as char);
                            }
                        }
                    }
                }
                other => buf.push(other as char),
            }
        }
        self.errors.push(
            Diagnostic::error(
                codes::E_LEX_ERROR,
                Span::new(&self.file, start_line, start_col),
                "lexer.string",
                "Close the string literal with a matching `\"`.",
            )
            .with_message("Unterminated string literal"),
        );
        None
    }

    fn lex_aperture(&mut self, start_line: usize, start_col: usize) -> Option<Token> {
        self.bump(); // 'f'
        self.bump(); // '/'
        let num_str = self.consume_number_digits();
        match num_str.parse::<f64>() {
            Ok(v) => Some(Token {
                kind: TokenKind::Physical(PhysicalValue::new(v, UnitKind::ApertureF)),
                span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
            }),
            Err(_) => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::new(&self.file, start_line, start_col),
                        "lexer.aperture",
                        "Use a valid numeric f-stop such as `f/1.8` or `f/4.0`.",
                    )
                    .with_found(format!("f/{num_str}")),
                );
                None
            }
        }
    }

    fn consume_number_digits(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                s.push(c as char);
                self.bump();
            } else {
                break;
            }
        }
        // Only consume decimal point if followed by an ASCII digit (so `0..10` stays a range!)
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
            s.push('.');
            self.bump();
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    s.push(c as char);
                    self.bump();
                } else {
                    break;
                }
            }
        }
        s
    }

    fn lex_number_or_unit(&mut self, start_line: usize, start_col: usize) -> Option<Token> {
        let mut num_str = String::new();
        let has_sign = matches!(self.peek(), Some(b'-' | b'+'));
        if has_sign {
            num_str.push(self.bump().unwrap() as char);
        }
        num_str.push_str(&self.consume_number_digits());

        // Compound timecode: e.g. `02h14m10s` or `01h05m`
        if !has_sign && !num_str.contains('.') && self.peek() == Some(b'h') {
            return self.lex_timecode(num_str, start_line, start_col);
        }

        // Aspect ratio: e.g. `16:9`, `9:16`, `2.39:1`
        if !has_sign
            && self.peek() == Some(b':')
            && self.peek_at(1).is_some_and(|d| d.is_ascii_digit())
        {
            self.bump(); // ':'
            let rhs_str = self.consume_number_digits();
            if let (Ok(w), Ok(h)) = (num_str.parse::<f64>(), rhs_str.parse::<f64>()) {
                let raw = format!("{num_str}:{rhs_str}");
                return Some(Token {
                    kind: TokenKind::AspectRatio(AspectRatio {
                        width: w,
                        height: h,
                        raw,
                    }),
                    span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
                });
            }
        }

        // Resolution: e.g. `4096x1716`, `1080x1920`
        if !has_sign
            && !num_str.contains('.')
            && self.peek() == Some(b'x')
            && self.peek_at(1).is_some_and(|d| d.is_ascii_digit())
        {
            self.bump(); // 'x'
            let rhs_str = self.consume_number_digits();
            if let (Ok(w), Ok(h)) = (num_str.parse::<u32>(), rhs_str.parse::<u32>()) {
                return Some(Token {
                    kind: TokenKind::Resolution(Resolution {
                        width: w,
                        height: h,
                    }),
                    span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
                });
            }
        }

        let value = match num_str.parse::<f64>() {
            Ok(v) => v,
            Err(_) => {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::new(&self.file, start_line, start_col),
                        "lexer.number",
                        "Write a valid numeric literal.",
                    )
                    .with_found(num_str),
                );
                return None;
            }
        };

        // Check for attached physical unit suffix (e.g., `mm`, `ms`, `s`, `fps`, `K`, `EV`, `LUFS`, `dBTP`, `m/s`, `cm`, `m`, `deg`, `kHz`, `Hz`)
        if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            let suffix = self.consume_unit_suffix();
            if let Some(unit) = parse_unit_suffix(&suffix) {
                return Some(Token {
                    kind: TokenKind::Physical(PhysicalValue::new(value, unit)),
                    span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
                });
            } else {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::with_end(&self.file, start_line, start_col, self.line, self.col),
                        "lexer.physical_unit",
                        "Use a valid KINO physical unit suffix: mm, cm, m, m/s, ms, s, fps, deg, K, EV, LUFS, dBTP, kHz, Hz, or f/<n>.",
                    )
                    .with_found(format!("{num_str}{suffix}"))
                    .with_message(format!("Unknown physical unit suffix '{suffix}'")),
                );
                return None;
            }
        }

        Some(Token {
            kind: TokenKind::Number(value),
            span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
        })
    }

    fn consume_unit_suffix(&mut self) -> String {
        let mut suffix = String::new();
        // Special-case `m/s`
        if self.peek() == Some(b'm')
            && self.peek_at(1) == Some(b'/')
            && self.peek_at(2) == Some(b's')
            && !self
                .peek_at(3)
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            self.bump();
            self.bump();
            self.bump();
            return "m/s".to_string();
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                suffix.push(c as char);
                self.bump();
            } else {
                break;
            }
        }
        suffix
    }

    fn lex_timecode(
        &mut self,
        hours_str: String,
        start_line: usize,
        start_col: usize,
    ) -> Option<Token> {
        self.bump(); // 'h'
        let hours: f64 = hours_str.parse().unwrap_or(0.0);
        let mut total_ms = hours * 3_600_000.0;

        if self.peek().is_some_and(|d| d.is_ascii_digit()) {
            let mins_str = self.consume_number_digits();
            if self.peek() == Some(b'm') {
                self.bump();
                let mins: f64 = mins_str.parse().unwrap_or(0.0);
                total_ms += mins * 60_000.0;
            } else {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::new(&self.file, start_line, start_col),
                        "lexer.timecode",
                        "Use canonical timecode format like `02h14m10s`.",
                    )
                    .with_message("Expected 'm' after minutes in timecode literal"),
                );
                return None;
            }
        }

        if self.peek().is_some_and(|d| d.is_ascii_digit()) {
            let secs_str = self.consume_number_digits();
            if self.peek() == Some(b's') {
                self.bump();
                let secs: f64 = secs_str.parse().unwrap_or(0.0);
                total_ms += secs * 1_000.0;
            } else {
                self.errors.push(
                    Diagnostic::error(
                        codes::E_LEX_ERROR,
                        Span::new(&self.file, start_line, start_col),
                        "lexer.timecode",
                        "Use canonical timecode format like `02h14m10s`.",
                    )
                    .with_message("Expected 's' after seconds in timecode literal"),
                );
                return None;
            }
        }

        Some(Token {
            kind: TokenKind::Physical(PhysicalValue::new(total_ms, UnitKind::DurationMs)),
            span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
        })
    }

    fn lex_ident_or_keyword(&mut self, start_line: usize, start_col: usize) -> Token {
        let mut ident = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                ident.push(c as char);
                self.bump();
            } else {
                break;
            }
        }
        let kind = TokenKind::keyword_from_ident(&ident).unwrap_or(TokenKind::Ident(ident));
        Token {
            kind,
            span: Span::with_end(&self.file, start_line, start_col, self.line, self.col),
        }
    }
}

fn parse_unit_suffix(s: &str) -> Option<UnitKind> {
    match s {
        "mm" => Some(UnitKind::LengthMm),
        "cm" => Some(UnitKind::LengthCm),
        "m" => Some(UnitKind::LengthM),
        "m/s" => Some(UnitKind::SpeedMps),
        "ms" => Some(UnitKind::DurationMs),
        "s" => Some(UnitKind::DurationS),
        "fps" => Some(UnitKind::Fps),
        "deg" => Some(UnitKind::AngleDeg),
        "K" => Some(UnitKind::Kelvin),
        "EV" => Some(UnitKind::ExposureEv),
        "LUFS" => Some(UnitKind::LoudnessLufs),
        "dBTP" => Some(UnitKind::TruePeakDbtp),
        "kHz" => Some(UnitKind::FrequencyKhz),
        "Hz" => Some(UnitKind::FrequencyHz),
        _ => None,
    }
}
