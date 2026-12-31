use kino_diagnostic::Span;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Physical unit kinds supported natively by KINO's type system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    // Optics & length
    LengthMm,
    LengthCm,
    LengthM,
    ApertureF,
    AngleDeg,
    // Time & rhythm
    DurationMs,
    DurationS,
    Fps,
    // Motion
    SpeedMps,
    // Light & color
    Kelvin,
    ExposureEv,
    // Audio
    LoudnessLufs,
    TruePeakDbtp,
    FrequencyKhz,
    FrequencyHz,
}

impl UnitKind {
    pub fn symbol(&self) -> &'static str {
        match self {
            UnitKind::LengthMm => "mm",
            UnitKind::LengthCm => "cm",
            UnitKind::LengthM => "m",
            UnitKind::ApertureF => "f/",
            UnitKind::AngleDeg => "deg",
            UnitKind::DurationMs => "ms",
            UnitKind::DurationS => "s",
            UnitKind::Fps => "fps",
            UnitKind::SpeedMps => "m/s",
            UnitKind::Kelvin => "K",
            UnitKind::ExposureEv => "EV",
            UnitKind::LoudnessLufs => "LUFS",
            UnitKind::TruePeakDbtp => "dBTP",
            UnitKind::FrequencyKhz => "kHz",
            UnitKind::FrequencyHz => "Hz",
        }
    }

    pub fn is_duration(&self) -> bool {
        matches!(self, UnitKind::DurationMs | UnitKind::DurationS)
    }

    pub fn is_length(&self) -> bool {
        matches!(
            self,
            UnitKind::LengthMm | UnitKind::LengthCm | UnitKind::LengthM
        )
    }
}

impl fmt::Display for UnitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

/// Physical value pairing a numeric magnitude with a mandatory physical unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalValue {
    pub value: f64,
    pub unit: UnitKind,
}

impl PhysicalValue {
    pub fn new(value: f64, unit: UnitKind) -> Self {
        Self { value, unit }
    }

    /// Convert duration values (`ms` or `s`) into integer milliseconds.
    pub fn to_ms(&self) -> Option<i64> {
        match self.unit {
            UnitKind::DurationMs => Some(self.value.round() as i64),
            UnitKind::DurationS => Some((self.value * 1000.0).round() as i64),
            _ => None,
        }
    }
}

impl fmt::Display for PhysicalValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.unit {
            UnitKind::ApertureF => write!(f, "f/{}", self.value),
            _ => write!(f, "{}{}", self.value, self.unit.symbol()),
        }
    }
}

/// Aspect ratio literal, e.g. `16:9`, `9:16`, `2.39:1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AspectRatio {
    pub width: f64,
    pub height: f64,
    pub raw: String,
}

/// Pixel resolution literal, e.g. `4096x1716`, `1080x1920`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    KwImport,
    KwFrom,
    KwAs,
    KwState,
    KwCanon,
    KwLocalization,
    KwMasterTargets,
    KwFilm,
    KwEpisode,
    KwRequires,
    KwContinuity,
    KwSource,
    KwDramaturgy,
    KwAdaptWindow,
    KwSequence,
    KwShot,
    KwTransition,
    KwTo,
    KwReason,
    KwExport,
    KwTrue,
    KwFalse,

    // Identifiers & Literals
    Ident(String),
    StringLit(String),
    Number(f64),
    Physical(PhysicalValue),
    AspectRatio(AspectRatio),
    Resolution(Resolution),

    // Delimiters & Punctuation
    LBrace,    // {
    RBrace,    // }
    LParen,    // (
    RParen,    // )
    LBracket,  // [
    RBracket,  // ]
    Colon,     // :
    Comma,     // ,
    Semicolon, // ;
    Equals,    // =
    Dot,       // .
    DotDot,    // ..
    Arrow,     // ->
    Star,      // *

    Eof,
}

impl TokenKind {
    pub fn keyword_from_ident(ident: &str) -> Option<TokenKind> {
        match ident {
            "import" => Some(TokenKind::KwImport),
            "from" => Some(TokenKind::KwFrom),
            "as" => Some(TokenKind::KwAs),
            "state" => Some(TokenKind::KwState),
            "canon" => Some(TokenKind::KwCanon),
            "localization" => Some(TokenKind::KwLocalization),
            "master_targets" => Some(TokenKind::KwMasterTargets),
            "film" => Some(TokenKind::KwFilm),
            "episode" => Some(TokenKind::KwEpisode),
            "requires" => Some(TokenKind::KwRequires),
            "continuity" => Some(TokenKind::KwContinuity),
            "source" => Some(TokenKind::KwSource),
            "dramaturgy" => Some(TokenKind::KwDramaturgy),
            "adapt_window" => Some(TokenKind::KwAdaptWindow),
            "sequence" => Some(TokenKind::KwSequence),
            "shot" => Some(TokenKind::KwShot),
            "transition" => Some(TokenKind::KwTransition),
            "to" => Some(TokenKind::KwTo),
            "reason" => Some(TokenKind::KwReason),
            "export" => Some(TokenKind::KwExport),
            "true" => Some(TokenKind::KwTrue),
            "false" => Some(TokenKind::KwFalse),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}
