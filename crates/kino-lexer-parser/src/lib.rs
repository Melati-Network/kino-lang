pub mod ast;
pub mod lexer;
pub mod parser;
pub mod token;

use ast::SceneAst;
use kino_diagnostic::Diagnostic;
use lexer::Lexer;
use parser::Parser;

/// Lex and parse a `.kino` source string into a flat arena `SceneAst`.
pub fn parse_source(file: impl Into<String>, source: &str) -> Result<SceneAst, Vec<Diagnostic>> {
    let file_str = file.into();
    let (tokens, comments) = Lexer::new(file_str.clone(), source).tokenize_with_comments()?;
    let mut ast = Parser::new(file_str, tokens).parse()?;
    ast.comments = comments;
    Ok(ast)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{StmtKind, TopLevelItem};
    use crate::token::UnitKind;

    #[test]
    fn parses_amateur_dramatize_example() {
        let src = r#"
film "Midnight_Storm_Footage" (format: 16:9, fps: 24fps, color: ACEScg) {
    source Raw = ingest_video("phone_capture_night.mp4") {
        mode: Amateur_Footage,
        extract: [transcript_with_emotion, motion_beats, audio_stems]
    }
    dramaturgy Plan = ai_script_from(Raw) {
        arc: ThreeAct_Short(target: 90s),
        fidelity: Stylized_Cinema,
        keep_facts: true,
        hook_at: 0.0s..3.0s
    }
    sequence Climax [35.0s..75.0s] from Plan {
        camera: VirtualRig(lens: 35mm, stabilization: 0.85, punch_in_on_beat: true),
        lighting: Relight(mood: "tense_neon_rain", temp: 4800K, preserve_subject_identity: strict),
        audio: [dialogue_clean(-14LUFS), tension_riser, impact_foley]
    }
}
"#;
        let ast = parse_source("amateur.kino", src).expect("should parse amateur film");
        assert_eq!(ast.items.len(), 1);
        match &ast.items[0] {
            TopLevelItem::Film(film) => {
                assert_eq!(film.title, "Midnight_Storm_Footage");
                assert_eq!(film.params.len(), 3);
                assert_eq!(film.body.len(), 3);
            }
            other => panic!("expected Film, got {other:?}"),
        }
    }

    #[test]
    fn parses_wayang_episode_with_continuity_and_localization() {
        let src = r#"
import Bharatayuddha_Universe.*
import state from "ep_045_fallen_ally.kino_state" as PrevState

localization Global_Export {
    source_transcript: "en",
    voice_mode: Dubbed("en-US", preserve_timbre: true),
    captions: BurnIn(lang: "en-US", style: "Cinema_Serif_Clean", safe_zone: Mobile_9x16),
    metadata_lang: "en-US"
}

master_targets DualRelease {
    cinema_wide: Target(aspect: 2.39:1, res: 4096x1716, framing: Anamorphic_RuleOfThirds),
    mobile_short: Target(aspect: 9:16, res: 1080x1920, framing: DynamicSubjectTrack(lead_room: 0.15))
}

episode Clip_046 (target_duration: 90s, fps: 24fps) requires continuity(PrevState) {
    adapt_window Segment = MasterStage.slice(02h14m10s .. 02h16m05s) {
        compress_pacing: Tight_Cinema(target: 90s, keep_all_dialogue: true)
    }
    sequence Duel_Coverage [0.0s .. 14.0s] {
        shot Wide_Anchor [0.0s .. 4.0s]: camera(24mm, f/4.0, rig: Crane_Slow);
        shot Hero_Low [4.0s .. 9.0s]: camera(50mm, f/1.8, rig: Dolly_In, height: 0.7m);
        shot OTS_Reply [9.0s .. 14.0s]: camera(85mm, f/2.0, rig: Shoulder_Sway(0.05));
    }
    export state -> "ep_046_bimas_vow.kino_state"
}
"#;
        let ast = parse_source("ep_046.kino", src).expect("should parse wayang episode");
        assert_eq!(ast.items.len(), 5);
        match &ast.items[4] {
            TopLevelItem::Episode(ep) => {
                assert_eq!(ep.name, "Clip_046");
                assert_eq!(ep.requires_continuity.as_deref(), Some("PrevState"));
                assert_eq!(ep.body.len(), 3);
                assert!(matches!(
                    ast.stmt(ep.body[2]).kind,
                    StmtKind::ExportState { .. }
                ));
            }
            other => panic!("expected Episode, got {other:?}"),
        }
    }

    #[test]
    fn lexes_physical_units_and_timecodes_accurately() {
        let src = r#"
film "Units" (fps: 24fps) {
    sequence S [0.0s .. 10.0s] {
        exposure: +1.5EV,
        loudness: -14LUFS,
        peak: -1.0dBTP,
        sample_rate: 48kHz,
        speed: 4.5m/s,
        height: 188cm,
        angle: 180deg,
        aperture: f/1.8,
        tc: 02h14m10s
    }
}
"#;
        let ast = parse_source("units.kino", src).expect("should parse all physical units");
        let has_speed = ast.exprs.iter().any(|e| {
            matches!(
                &e.kind,
                ast::ExprKind::Physical(pv) if pv.unit == UnitKind::SpeedMps && (pv.value - 4.5).abs() < 1e-9
            )
        });
        assert!(has_speed, "SpeedMps unit should be parsed");

        let expected_tc_ms = ((2 * 3600) + (14 * 60) + 10) * 1000;
        let has_tc = ast.exprs.iter().any(|e| {
            matches!(
                &e.kind,
                ast::ExprKind::Physical(pv) if pv.unit == UnitKind::DurationMs && pv.to_ms() == Some(expected_tc_ms)
            )
        });
        assert!(has_tc, "Timecode 02h14m10s should resolve to 8050000ms");
    }

    #[test]
    fn rejects_unknown_unit_with_lex_error() {
        let src = r#"film "Bad" (fps: 24fps) { sequence S [0s..5s] { lens: 35xyz } }"#;
        let errs = parse_source("bad.kino", src).expect_err("should fail on unknown unit");
        assert_eq!(errs[0].error_code, kino_diagnostic::codes::E_LEX_ERROR);
    }
}
