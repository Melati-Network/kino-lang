use crate::manifest::{PrevizManifest, PrevizShot, TargetFramingSpec};
use std::fmt::Write;

/// Render a deterministic, dark-studio SVG storyboard contact sheet comparing all shots
/// across every configured target aspect ratio (`2.39:1`, `16:9`, `9:16`) with rule-of-thirds
/// and safe-zone overlays.
pub fn render_storyboard_svg(manifest: &PrevizManifest) -> String {
    let pad = 28.0_f64;
    let header_h = 88.0_f64;
    let col_w = 340.0_f64;
    let card_h = 252.0_f64;
    let gap = 20.0_f64;

    let cols = manifest.targets.len().max(1);
    let rows = manifest.shots.len().max(1);

    let total_w = pad * 2.0 + (cols as f64) * col_w + ((cols - 1) as f64) * gap;
    let total_h = header_h + pad + (rows as f64) * card_h + ((rows - 1) as f64) * gap + pad;

    let mut s = String::with_capacity(8192);
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{total_w:.0}" height="{total_h:.0}" viewBox="0 0 {total_w:.0} {total_h:.0}">"##
    );
    let _ = writeln!(
        s,
        r##"  <rect width="100%" height="100%" fill="#0b0e14"/>"##
    );

    // Header bar
    let short_hash = &manifest.plan_hash[..manifest.plan_hash.len().min(12)];
    let _ = writeln!(
        s,
        r##"  <rect x="0" y="0" width="{total_w:.0}" height="{header_h:.0}" fill="#111622"/>"##
    );
    let _ = writeln!(
        s,
        r##"  <line x1="0" y1="{header_h:.0}" x2="{total_w:.0}" y2="{header_h:.0}" stroke="#243047" stroke-width="1"/>"##
    );
    let _ = writeln!(
        s,
        r##"  <text x="{pad:.0}" y="36" fill="#f8fafc" font-family="ui-sans-serif, system-ui, sans-serif" font-size="20" font-weight="700">KINO PREVIZ STORYBOARD — {}</text>"##,
        xml_escape(&manifest.project_id)
    );
    let _ = writeln!(
        s,
        r##"  <text x="{pad:.0}" y="62" fill="#94a3b8" font-family="ui-monospace, monospace" font-size="12">plan_hash={} · {:.0}fps · {} · duration={:.1}s ({} frames) · {} shot(s) × {} target(s)</text>"##,
        short_hash,
        manifest.fps,
        xml_escape(&manifest.color_space),
        manifest.total_duration_ms as f64 / 1000.0,
        manifest.total_frames,
        manifest.shots.len(),
        manifest.targets.len()
    );

    for (r_idx, shot) in manifest.shots.iter().enumerate() {
        let y = header_h + pad + (r_idx as f64) * (card_h + gap);
        for (c_idx, target) in manifest.targets.iter().enumerate() {
            let x = pad + (c_idx as f64) * (col_w + gap);
            render_card(&mut s, x, y, col_w, card_h, shot, target);
        }
    }

    let _ = writeln!(s, "</svg>");
    s
}

fn render_card(
    s: &mut String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    shot: &PrevizShot,
    target: &TargetFramingSpec,
) {
    let _ = writeln!(
        s,
        r##"  <g transform="translate({x:.1},{y:.1})">"##
    );
    let _ = writeln!(
        s,
        r##"    <rect width="{w:.1}" height="{h:.1}" rx="10" fill="#141a26" stroke="#263248" stroke-width="1"/>"##
    );

    // Card title row
    let _ = writeln!(
        s,
        r##"    <text x="14" y="24" fill="#f1f5f9" font-family="ui-sans-serif, system-ui, sans-serif" font-size="13" font-weight="600">{} · {}</text>"##,
        xml_escape(&shot.label),
        xml_escape(&target.aspect_raw)
    );
    let _ = writeln!(
        s,
        r##"    <text x="{:.1}" y="24" text-anchor="end" fill="#64748b" font-family="ui-monospace, monospace" font-size="11">{:.1}s–{:.1}s (F{}–F{})</text>"##,
        w - 14.0,
        shot.start_ms as f64 / 1000.0,
        shot.end_ms as f64 / 1000.0,
        shot.start_frame,
        shot.end_frame
    );

    // Viewport container box (fits target aspect cleanly inside 312x168)
    let box_x = 14.0;
    let box_y = 36.0;
    let box_w = w - 28.0;
    let box_h = 166.0;
    let _ = writeln!(
        s,
        r##"    <rect x="{box_x:.1}" y="{box_y:.1}" width="{box_w:.1}" height="{box_h:.1}" rx="4" fill="#07090e"/>"##
    );

    let (vp_w, vp_h) = fit_aspect(box_w - 8.0, box_h - 8.0, target.aspect_ratio);
    let vp_x = box_x + (box_w - vp_w) / 2.0;
    let vp_y = box_y + (box_h - vp_h) / 2.0;

    // Ambient Kelvin tint fill + border
    let _ = writeln!(
        s,
        r##"    <rect x="{vp_x:.1}" y="{vp_y:.1}" width="{vp_w:.1}" height="{vp_h:.1}" fill="{}" fill-opacity="0.16" stroke="#38bdf8" stroke-opacity="0.55" stroke-width="1"/>"##,
        shot.tint_hex
    );

    // Horizon & perspective floor grid (steepness reflects focal length)
    let horizon_y = vp_y + vp_h * (0.48 - ((shot.camera_height_m - 1.5) * 0.06)).clamp(0.32, 0.65);
    let cx = vp_x + vp_w * 0.5;
    let _ = writeln!(
        s,
        r##"    <line x1="{vp_x:.1}" y1="{horizon_y:.1}" x2="{:.1}" y2="{horizon_y:.1}" stroke="#475569" stroke-width="0.8"/>"##,
        vp_x + vp_w
    );
    let spread = (50.0 / shot.focal_mm.max(16.0)).clamp(0.45, 2.0);
    for step in -2..=2 {
        let bx = cx + (step as f64) * (vp_w * 0.24 * spread);
        let bx_clamped = bx.clamp(vp_x, vp_x + vp_w);
        let _ = writeln!(
            s,
            r##"    <line x1="{cx:.1}" y1="{horizon_y:.1}" x2="{bx_clamped:.1}" y2="{:.1}" stroke="#334155" stroke-width="0.7" stroke-opacity="0.7"/>"##,
            vp_y + vp_h
        );
    }

    // Rule-of-thirds guides
    for frac in [1.0 / 3.0, 2.0 / 3.0] {
        let gx = vp_x + vp_w * frac;
        let gy = vp_y + vp_h * frac;
        let _ = writeln!(
            s,
            r##"    <line x1="{gx:.1}" y1="{vp_y:.1}" x2="{gx:.1}" y2="{:.1}" stroke="#94a3b8" stroke-opacity="0.25" stroke-dasharray="3,3" stroke-width="0.7"/>"##,
            vp_y + vp_h
        );
        let _ = writeln!(
            s,
            r##"    <line x1="{vp_x:.1}" y1="{gy:.1}" x2="{:.1}" y2="{gy:.1}" stroke="#94a3b8" stroke-opacity="0.25" stroke-dasharray="3,3" stroke-width="0.7"/>"##,
            vp_x + vp_w
        );
    }

    // Subject silhouette marker scaled by focal length
    let subj_scale = (shot.focal_mm / 42.0).clamp(0.55, 1.55);
    let subj_x = vp_x + vp_w * (if target.aspect_ratio >= 2.0 { 0.36 } else { 0.5 });
    let head_r = (vp_h * 0.085 * subj_scale).min(vp_h * 0.18);
    let head_y = horizon_y - head_r * 0.3;
    let body_w = head_r * 2.4;
    let body_h = (vp_y + vp_h - (head_y + head_r)).max(6.0).min(vp_h * 0.42);
    let _ = writeln!(
        s,
        r##"    <circle cx="{subj_x:.1}" cy="{head_y:.1}" r="{head_r:.1}" fill="{}" fill-opacity="0.85"/>"##,
        shot.tint_hex
    );
    let _ = writeln!(
        s,
        r##"    <rect x="{:.1}" y="{:.1}" width="{body_w:.1}" height="{body_h:.1}" rx="6" fill="{}" fill-opacity="0.45"/>"##,
        subj_x - body_w / 2.0,
        head_y + head_r + 2.0,
        shot.tint_hex
    );

    // Safe-zone overlay
    let sz_x = vp_x + vp_w * target.safe_zone.x;
    let sz_y = vp_y + vp_h * target.safe_zone.y;
    let sz_w = vp_w * target.safe_zone.width;
    let sz_h = vp_h * target.safe_zone.height;
    let _ = writeln!(
        s,
        r##"    <rect x="{sz_x:.1}" y="{sz_y:.1}" width="{sz_w:.1}" height="{sz_h:.1}" fill="none" stroke="#22d3ee" stroke-opacity="0.8" stroke-dasharray="4,2" stroke-width="1"/>"##
    );

    // Metadata footer
    let _ = writeln!(
        s,
        r##"    <circle cx="20" cy="222" r="5" fill="{}"/>"##,
        shot.tint_hex
    );
    let _ = writeln!(
        s,
        r##"    <text x="32" y="226" fill="#cbd5e1" font-family="ui-monospace, monospace" font-size="11">{:.0}mm f/{:.1} · {} · {:.0}K · {:.0}LUFS</text>"##,
        shot.focal_mm,
        shot.aperture_f,
        xml_escape(&shot.rig_move),
        shot.kelvin,
        shot.loudness_lufs
    );
    let _ = writeln!(
        s,
        r##"    <text x="14" y="242" fill="#64748b" font-family="ui-monospace, monospace" font-size="10">target:{} ({}x{}) · shader:{}</text>"##,
        xml_escape(&target.name),
        target.width,
        target.height,
        &shot.shader_hash[..shot.shader_hash.len().min(8)]
    );

    let _ = writeln!(s, "  </g>");
}

fn fit_aspect(max_w: f64, max_h: f64, aspect: f64) -> (f64, f64) {
    let h_from_w = max_w / aspect;
    if h_from_w <= max_h {
        (max_w, h_from_w)
    } else {
        (max_h * aspect, max_h)
    }
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
