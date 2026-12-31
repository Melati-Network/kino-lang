pub mod html_player;
pub mod manifest;
pub mod optics;
pub mod svg;

pub use html_player::render_previz_html;
pub use manifest::{build_previz_manifest, PrevizManifest, PrevizShot, TargetFramingSpec};
pub use optics::{
    compute_fov_deg, compute_reframing_crop, compute_safe_zone, kelvin_to_hex, parse_aspect_ratio,
    NormRect,
};
pub use svg::render_storyboard_svg;

use kino_dag::RenderPlan;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Paths of all files written by `write_previz_bundle`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrevizBundle {
    pub manifest_path: PathBuf,
    pub storyboard_svg_path: PathBuf,
    pub html_player_path: PathBuf,
    pub manifest: PrevizManifest,
}

/// Generate and write a full headless previz bundle (`previz_manifest.json`, `storyboard.svg`,
/// and `previz_player.html`) into `out_dir`.
pub fn write_previz_bundle(
    plan: &RenderPlan,
    out_dir: &Path,
) -> Result<PrevizBundle, std::io::Error> {
    std::fs::create_dir_all(out_dir)?;
    let manifest = build_previz_manifest(plan);

    let manifest_path = out_dir.join("previz_manifest.json");
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&manifest_path, manifest_json)?;

    let storyboard_svg_path = out_dir.join("storyboard.svg");
    let svg = render_storyboard_svg(&manifest);
    std::fs::write(&storyboard_svg_path, svg)?;

    let html_player_path = out_dir.join("previz_player.html");
    let html = render_previz_html(&manifest);
    std::fs::write(&html_player_path, html)?;

    Ok(PrevizBundle {
        manifest_path,
        storyboard_svg_path,
        html_player_path,
        manifest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_dag::build_render_plan;
    use kino_lexer_parser::parse_source;
    use kino_typecheck::{check_ast, CheckOptions};

    #[test]
    fn optics_fov_and_safe_zones_behave_physically() {
        let (hfov_wide, _) = compute_fov_deg(24.0, 16.0 / 9.0);
        let (hfov_tele, _) = compute_fov_deg(85.0, 16.0 / 9.0);
        assert!(hfov_wide > 70.0 && hfov_wide < 75.0);
        assert!(hfov_tele > 22.0 && hfov_tele < 26.0);
        assert!(hfov_wide > hfov_tele);

        let mobile_sz = compute_safe_zone(9.0 / 16.0);
        let cinema_sz = compute_safe_zone(2.39);
        // Mobile vertical safe zone reserves extra bottom/top UI space compared to cinema
        assert!(mobile_sz.height < cinema_sz.height);
        assert!(mobile_sz.y > cinema_sz.y);

        let warm = kelvin_to_hex(3200.0);
        let cool = kelvin_to_hex(9000.0);
        assert!(warm.starts_with("#ff"));
        assert!(cool.ends_with("ff"));
    }

    #[test]
    fn builds_deterministic_previz_manifest_svg_and_html() {
        let src = r#"
master_targets DualRelease {
    cinema_wide: Target(aspect: 2.39:1, res: 4096x1716, framing: Anamorphic_RuleOfThirds),
    mobile_short: Target(aspect: 9:16, res: 1080x1920, framing: DynamicSubjectTrack(lead_room: 0.15))
}
episode PrevizEp (target_duration: 30s, fps: 24fps, color: ACEScg) {
    sequence Duel [0.0s .. 14.0s] {
        lighting: Relight(mood: "crimson_dawn", temp: 3600K),
        audio: [dialogue_clean(-14LUFS)]
        shot Wide_Anchor [0.0s .. 4.0s]: camera(24mm, f/4.0, rig: Crane_Slow);
        shot Hero_Low [4.0s .. 9.0s]: camera(50mm, f/1.8, rig: Dolly_In, height: 0.7m);
        shot OTS_Reply [9.0s .. 14.0s]: camera(85mm, f/2.0, rig: Shoulder_Sway(0.05));
    }
}
"#;
        let ast = parse_source("previz.kino", src).unwrap();
        let checked = check_ast(&ast, &CheckOptions::default()).unwrap();
        let plan = build_render_plan(&checked);

        let manifest = build_previz_manifest(&plan);
        assert_eq!(manifest.targets.len(), 2);
        assert_eq!(manifest.shots.len(), 3);
        assert_eq!(manifest.shots[0].focal_mm, 24.0);
        assert_eq!(manifest.shots[1].rig_move, "Dolly_In");
        assert_eq!(manifest.shots[1].camera_height_m, 0.7);
        assert_eq!(manifest.shots[2].focal_mm, 85.0);
        assert_eq!(manifest.shots[2].kelvin, 3600.0);

        let svg1 = render_storyboard_svg(&manifest);
        let svg2 = render_storyboard_svg(&manifest);
        assert_eq!(svg1, svg2);
        assert!(svg1.contains("Wide_Anchor"));
        assert!(svg1.contains("2.39:1"));
        assert!(svg1.contains("9:16"));

        let html = render_previz_html(&manifest);
        assert!(html.contains("KINO PREVIZ"));
        assert!(html.contains("Hero_Low"));
        assert!(html.contains(&plan.plan_hash));
    }
}
