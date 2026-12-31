use crate::optics::{
    compute_fov_deg, compute_reframing_crop, compute_safe_zone, extract_aperture,
    extract_first_number_with_unit, extract_mood, extract_rig_move, kelvin_to_hex,
    parse_aspect_ratio, round2, NormRect,
};
use kino_dag::{DagNodeKind, RenderPlan};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetFramingSpec {
    pub name: String,
    pub aspect_raw: String,
    pub aspect_ratio: f64,
    pub width: u32,
    pub height: u32,
    pub framing: String,
    pub crop_box: NormRect,
    pub safe_zone: NormRect,
    pub target_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrevizShot {
    pub id: String,
    pub label: String,
    pub sequence: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub start_frame: u64,
    pub end_frame: u64,
    pub focal_mm: f64,
    pub aperture_f: f64,
    pub hfov_16x9_deg: f64,
    pub vfov_16x9_deg: f64,
    pub rig_move: String,
    pub camera_height_m: f64,
    pub kelvin: f64,
    pub tint_hex: String,
    pub lighting_mood: String,
    pub loudness_lufs: f64,
    pub camera_hash: String,
    pub shader_hash: String,
    pub audio_hash: String,
    pub composite_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrevizManifest {
    pub schema_version: String,
    pub plan_hash: String,
    pub project_id: String,
    pub fps: f64,
    pub color_space: String,
    pub total_duration_ms: u64,
    pub total_frames: u64,
    pub targets: Vec<TargetFramingSpec>,
    pub shots: Vec<PrevizShot>,
}

pub fn build_previz_manifest(plan: &RenderPlan) -> PrevizManifest {
    let node_map: BTreeMap<&str, _> = plan.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut targets = Vec::new();
    for t in &plan.targets {
        let (aw, ah) = parse_aspect_ratio(&t.aspect);
        let ratio = aw / ah;
        let (width, height) = t
            .resolution
            .as_deref()
            .and_then(parse_resolution)
            .unwrap_or_else(|| default_resolution(ratio));
        let framing = t
            .framing
            .clone()
            .unwrap_or_else(|| "Standard_Center".to_string());
        let lead_room = extract_lead_room(&framing).unwrap_or(0.0);

        targets.push(TargetFramingSpec {
            name: t.name.clone(),
            aspect_raw: t.aspect.clone(),
            aspect_ratio: round2(ratio),
            width,
            height,
            framing,
            crop_box: compute_reframing_crop(ratio, lead_room),
            safe_zone: compute_safe_zone(ratio),
            target_hash: t.target_hash.clone(),
        });
    }

    let mut shots = Vec::new();
    for comp in plan.nodes.iter().filter(|n| n.kind == DagNodeKind::Composite) {
        let prefix = comp
            .id
            .strip_suffix(":composite")
            .unwrap_or(comp.id.as_str());
        let cam_node = node_map.get(format!("{prefix}:camera").as_str()).copied();
        let shader_node = node_map.get(format!("{prefix}:shader").as_str()).copied();
        let audio_node = node_map.get(format!("{prefix}:audio").as_str()).copied();

        let cam_text = cam_node
            .map(|n| join_params(&n.params))
            .unwrap_or_default();
        let shader_text = shader_node
            .map(|n| join_params(&n.params))
            .unwrap_or_default();
        let audio_text = audio_node
            .map(|n| join_params(&n.params))
            .unwrap_or_default();

        let focal_mm = extract_first_number_with_unit(&cam_text, "mm").unwrap_or(35.0);
        let aperture_f = extract_aperture(&cam_text).unwrap_or(2.8);
        let camera_height_m = extract_first_number_with_unit(&cam_text, "m")
            .or_else(|| extract_first_number_with_unit(&cam_text, "cm").map(|c| c / 100.0))
            .unwrap_or(1.6);
        let rig_move = extract_rig_move(&cam_text);
        let kelvin = extract_first_number_with_unit(&shader_text, "K").unwrap_or(5600.0);
        let lighting_mood =
            extract_mood(&shader_text).unwrap_or_else(|| "neutral_daylight".to_string());
        let loudness_lufs = extract_first_number_with_unit(&audio_text, "LUFS").unwrap_or(-14.0);

        let (hfov, vfov) = compute_fov_deg(focal_mm, 16.0 / 9.0);
        let start_ms = comp.start_ms.unwrap_or(0);
        let end_ms = comp.end_ms.unwrap_or(start_ms + 1000);
        let start_frame = ((start_ms as f64 / 1000.0) * plan.fps).round() as u64;
        let end_frame = ((end_ms as f64 / 1000.0) * plan.fps).round() as u64;

        let (sequence, label) = parse_prefix_label(prefix);

        shots.push(PrevizShot {
            id: prefix.to_string(),
            label,
            sequence,
            start_ms,
            end_ms,
            start_frame,
            end_frame,
            focal_mm,
            aperture_f,
            hfov_16x9_deg: hfov,
            vfov_16x9_deg: vfov,
            rig_move,
            camera_height_m: round2(camera_height_m),
            kelvin,
            tint_hex: kelvin_to_hex(kelvin),
            lighting_mood,
            loudness_lufs,
            camera_hash: cam_node.map(|n| n.content_hash.clone()).unwrap_or_default(),
            shader_hash: shader_node
                .map(|n| n.content_hash.clone())
                .unwrap_or_default(),
            audio_hash: audio_node
                .map(|n| n.content_hash.clone())
                .unwrap_or_default(),
            composite_hash: comp.content_hash.clone(),
        });
    }

    shots.sort_by_key(|s| (s.start_ms, s.end_ms));

    let total_duration_ms = shots
        .iter()
        .map(|s| s.end_ms)
        .max()
        .unwrap_or(plan.next_state_snapshot.timeline_end_ms);
    let total_frames = ((total_duration_ms as f64 / 1000.0) * plan.fps).round() as u64;

    PrevizManifest {
        schema_version: "1.0".to_string(),
        plan_hash: plan.plan_hash.clone(),
        project_id: plan.project_id.clone(),
        fps: plan.fps,
        color_space: plan.color_space.clone(),
        total_duration_ms,
        total_frames,
        targets,
        shots,
    }
}

fn join_params(params: &BTreeMap<String, String>) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn parse_prefix_label(prefix: &str) -> (String, String) {
    let parts: Vec<&str> = prefix.split(':').collect();
    match parts.as_slice() {
        ["shot", seq, shot] => ((*seq).to_string(), (*shot).to_string()),
        ["seq", seq] => ((*seq).to_string(), (*seq).to_string()),
        _ => ("Main".to_string(), prefix.to_string()),
    }
}

fn parse_resolution(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.split('x');
    let w = parts.next()?.parse::<u32>().ok()?;
    let h = parts.next()?.parse::<u32>().ok()?;
    Some((w, h))
}

fn default_resolution(ratio: f64) -> (u32, u32) {
    if ratio < 0.8 {
        (1080, 1920)
    } else if ratio >= 2.0 {
        (4096, 1716)
    } else {
        (1920, 1080)
    }
}

fn extract_lead_room(framing: &str) -> Option<f64> {
    let idx = framing.find("lead_room:")?;
    let rest = framing[idx + 10..].trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}
