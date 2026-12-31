use kino_typecheck::{
    CheckedLocalization, CheckedModule, CheckedTarget, EpisodeState, ProjectKind,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

pub const SCHEMA_VERSION: &str = "1.0";
pub const COMPILER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DagNodeKind {
    Ingest,
    Dramaturgy,
    CameraPass,
    ShaderPass,
    AudioPass,
    Composite,
    MasterTimeline,
    EncodeTarget,
}

/// A single content-addressed node inside KINO's deterministic Render DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DagNode {
    pub id: String,
    pub kind: DagNodeKind,
    pub deps: Vec<String>,
    pub content_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    pub params: BTreeMap<String, String>,
}

/// Render output target specification (e.g., `2.39:1`, `16:9`, `9:16`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderTargetPlan {
    pub name: String,
    pub aspect: String,
    pub resolution: Option<String>,
    pub framing: Option<String>,
    pub node_id: String,
    pub target_hash: String,
}

/// Non-destructive provenance entry mapping generated cinema segments back to source material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditLedgerEntry {
    pub output_node: String,
    pub sequence: String,
    pub output_start_ms: u64,
    pub output_end_ms: u64,
    pub source_ref: Option<String>,
    pub source_uri: Option<String>,
    pub source_range_ms: Option<(u64, u64)>,
    pub fidelity: Option<String>,
}

/// Deterministic intermediate representation (`render_plan.json`) shared across
/// local previz, remote GPU workers, and `kino-publish` lockstep verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderPlan {
    pub schema_version: String,
    pub compiler_version: String,
    pub plan_hash: String,
    pub source_file: String,
    pub project_id: String,
    pub project_kind: ProjectKind,
    pub fps: f64,
    pub color_space: String,
    pub fidelity: Option<String>,
    pub canon_hash: String,
    pub prev_state_hash: Option<String>,
    pub export_state_path: Option<String>,
    pub next_state_snapshot: EpisodeState,
    pub localization: Option<CheckedLocalization>,
    pub targets: Vec<RenderTargetPlan>,
    pub nodes: Vec<DagNode>,
    pub edit_ledger: Vec<EditLedgerEntry>,
}

impl RenderPlan {
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = self
            .to_json_pretty()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, std::io::Error> {
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn node_by_id(&self, id: &str) -> Option<&DagNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

/// Lower a type-checked KINO module into a deterministic, Merkle-hashed `RenderPlan`.
pub fn build_render_plan(module: &CheckedModule) -> RenderPlan {
    let canon_hash = hash_json(&module.canon_decls);
    let prev_state_hash = module.prev_state.as_ref().map(hash_json);

    let mut nodes: Vec<DagNode> = Vec::new();
    let mut node_hashes: BTreeMap<String, String> = BTreeMap::new();
    let mut source_node_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut dramaturgy_node_ids: BTreeMap<String, String> = BTreeMap::new();

    // 1. Ingest nodes
    for src in &module.sources {
        let id = format!("ingest:{}", src.name);
        let mut params = src.config.clone();
        params.insert("kind".into(), src.kind.clone());
        if let Some(uri) = &src.uri {
            params.insert("uri".into(), uri.clone());
        }
        if let Some((s, e)) = src.source_range_ms {
            params.insert("source_range_ms".into(), format!("{s}..{e}"));
        }
        let content_hash = hash_node(DagNodeKind::Ingest, &id, &[], &params, None, None);
        node_hashes.insert(id.clone(), content_hash.clone());
        source_node_ids.insert(src.name.clone(), id.clone());
        nodes.push(DagNode {
            id,
            kind: DagNodeKind::Ingest,
            deps: Vec::new(),
            content_hash,
            start_ms: src.source_range_ms.map(|(s, _)| s),
            end_ms: src.source_range_ms.map(|(_, e)| e),
            params,
        });
    }

    // 2. Dramaturgy nodes
    for d in &module.dramaturgy {
        let id = format!("dramaturgy:{}", d.name);
        let mut deps: Vec<String> = source_node_ids.values().cloned().collect();
        deps.sort();
        let dep_hashes = collect_dep_hashes(&deps, &node_hashes);

        let mut params = d.config.clone();
        params.insert("source_ref".into(), d.source_ref.clone());
        let content_hash = hash_node(DagNodeKind::Dramaturgy, &id, &dep_hashes, &params, None, None);
        node_hashes.insert(id.clone(), content_hash.clone());
        dramaturgy_node_ids.insert(d.name.clone(), id.clone());
        nodes.push(DagNode {
            id,
            kind: DagNodeKind::Dramaturgy,
            deps,
            content_hash,
            start_ms: None,
            end_ms: None,
            params,
        });
    }

    // 3. Sequences & Shots -> split into CameraPass, ShaderPass, AudioPass, Composite
    let mut composite_ids: Vec<String> = Vec::new();
    let mut edit_ledger: Vec<EditLedgerEntry> = Vec::new();

    for seq in &module.sequences {
        let upstream_deps = resolve_sequence_deps(
            seq.from_ref.as_deref(),
            &source_node_ids,
            &dramaturgy_node_ids,
        );

        let primary_source = module.sources.first();

        if seq.shots.is_empty() {
            // Sequence-level passes (e.g., amateur dramatization or editorial sequence)
            let prefix = format!("seq:{}", seq.name);
            let comp_id = emit_pass_group(
                &prefix,
                seq.start_ms,
                seq.end_ms,
                &seq.props,
                &upstream_deps,
                &canon_hash,
                &module.color_space,
                module.fps,
                &mut nodes,
                &mut node_hashes,
            );
            composite_ids.push(comp_id.clone());
            edit_ledger.push(EditLedgerEntry {
                output_node: comp_id,
                sequence: seq.name.clone(),
                output_start_ms: seq.start_ms,
                output_end_ms: seq.end_ms,
                source_ref: seq.from_ref.clone(),
                source_uri: primary_source.and_then(|s| s.uri.clone()),
                source_range_ms: primary_source.and_then(|s| s.source_range_ms),
                fidelity: module.fidelity.clone(),
            });
        } else {
            for shot in &seq.shots {
                let abs_start = seq.start_ms + shot.start_ms;
                let abs_end = seq.start_ms + shot.end_ms;
                let mut merged_props = seq.props.clone();
                for (k, v) in &shot.spec {
                    merged_props.insert(k.clone(), v.clone());
                }
                let prefix = format!("shot:{}:{}", seq.name, shot.name);
                let comp_id = emit_pass_group(
                    &prefix,
                    abs_start,
                    abs_end,
                    &merged_props,
                    &upstream_deps,
                    &canon_hash,
                    &module.color_space,
                    module.fps,
                    &mut nodes,
                    &mut node_hashes,
                );
                composite_ids.push(comp_id.clone());
                edit_ledger.push(EditLedgerEntry {
                    output_node: comp_id,
                    sequence: seq.name.clone(),
                    output_start_ms: abs_start,
                    output_end_ms: abs_end,
                    source_ref: seq.from_ref.clone(),
                    source_uri: primary_source.and_then(|s| s.uri.clone()),
                    source_range_ms: primary_source.and_then(|s| s.source_range_ms),
                    fidelity: module.fidelity.clone(),
                });
            }
        }
    }

    // 4. Master Timeline node
    let master_id = "master:timeline".to_string();
    let mut master_params = BTreeMap::new();
    master_params.insert("fps".into(), format!("{}", module.fps));
    master_params.insert("color_space".into(), module.color_space.clone());
    if let Some(prev_h) = &prev_state_hash {
        master_params.insert("prev_state_hash".into(), prev_h.clone());
    }
    let master_dep_hashes = collect_dep_hashes(&composite_ids, &node_hashes);
    let master_hash = hash_node(
        DagNodeKind::MasterTimeline,
        &master_id,
        &master_dep_hashes,
        &master_params,
        Some(0),
        Some(module.next_state.timeline_end_ms),
    );
    node_hashes.insert(master_id.clone(), master_hash.clone());
    nodes.push(DagNode {
        id: master_id.clone(),
        kind: DagNodeKind::MasterTimeline,
        deps: composite_ids,
        content_hash: master_hash,
        start_ms: Some(0),
        end_ms: Some(module.next_state.timeline_end_ms),
        params: master_params,
    });

    // 5. Render Targets (`9:16`, `16:9`, `2.39:1`)
    let raw_targets: Vec<CheckedTarget> = if module.targets.is_empty() {
        vec![CheckedTarget {
            name: "default_16x9".into(),
            aspect: "16:9".into(),
            resolution: Some("1920x1080".into()),
            framing: Some("Standard_Center".into()),
        }]
    } else {
        module.targets.clone()
    };

    let loc_hash = module.localization.as_ref().map(hash_json);
    let mut targets: Vec<RenderTargetPlan> = Vec::new();
    let mut target_hashes: Vec<String> = Vec::new();

    for t in &raw_targets {
        let node_id = format!("target:{}", t.name);
        let mut params = BTreeMap::new();
        params.insert("aspect".into(), t.aspect.clone());
        if let Some(res) = &t.resolution {
            params.insert("resolution".into(), res.clone());
        }
        if let Some(framing) = &t.framing {
            params.insert("framing".into(), framing.clone());
        }
        if let Some(lh) = &loc_hash {
            params.insert("localization_hash".into(), lh.clone());
        }
        let deps = vec![master_id.clone()];
        let dep_hashes = collect_dep_hashes(&deps, &node_hashes);
        let target_hash = hash_node(
            DagNodeKind::EncodeTarget,
            &node_id,
            &dep_hashes,
            &params,
            Some(0),
            Some(module.next_state.timeline_end_ms),
        );
        node_hashes.insert(node_id.clone(), target_hash.clone());
        target_hashes.push(target_hash.clone());
        nodes.push(DagNode {
            id: node_id.clone(),
            kind: DagNodeKind::EncodeTarget,
            deps,
            content_hash: target_hash.clone(),
            start_ms: Some(0),
            end_ms: Some(module.next_state.timeline_end_ms),
            params,
        });
        targets.push(RenderTargetPlan {
            name: t.name.clone(),
            aspect: t.aspect.clone(),
            resolution: t.resolution.clone(),
            framing: t.framing.clone(),
            node_id,
            target_hash,
        });
    }

    // 6. Compute deterministic root plan_hash (Merkle root)
    #[derive(Serialize)]
    struct PlanRoot<'a> {
        schema_version: &'a str,
        project_id: &'a str,
        fps_milli: u64,
        color_space: &'a str,
        canon_hash: &'a str,
        prev_state_hash: &'a Option<String>,
        target_hashes: &'a [String],
        edit_ledger: &'a [EditLedgerEntry],
    }

    let plan_hash = hash_json(&PlanRoot {
        schema_version: SCHEMA_VERSION,
        project_id: &module.project_id,
        fps_milli: (module.fps * 1000.0).round() as u64,
        color_space: &module.color_space,
        canon_hash: &canon_hash,
        prev_state_hash: &prev_state_hash,
        target_hashes: &target_hashes,
        edit_ledger: &edit_ledger,
    });

    let mut next_state_snapshot = module.next_state.clone();
    next_state_snapshot.source_plan_hash = Some(plan_hash.clone());

    RenderPlan {
        schema_version: SCHEMA_VERSION.to_string(),
        compiler_version: COMPILER_VERSION.to_string(),
        plan_hash,
        source_file: module.file.clone(),
        project_id: module.project_id.clone(),
        project_kind: module.kind,
        fps: module.fps,
        color_space: module.color_space.clone(),
        fidelity: module.fidelity.clone(),
        canon_hash,
        prev_state_hash,
        export_state_path: module.export_state_path.clone(),
        next_state_snapshot,
        localization: module.localization.clone(),
        targets,
        nodes,
        edit_ledger,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_pass_group(
    prefix: &str,
    start_ms: u64,
    end_ms: u64,
    props: &BTreeMap<String, String>,
    upstream_deps: &[String],
    canon_hash: &str,
    color_space: &str,
    fps: f64,
    nodes: &mut Vec<DagNode>,
    node_hashes: &mut BTreeMap<String, String>,
) -> String {
    let mut camera_params = BTreeMap::new();
    let mut shader_params = BTreeMap::new();
    let mut audio_params = BTreeMap::new();

    camera_params.insert("canon_hash".into(), canon_hash.to_string());
    camera_params.insert("fps".into(), format!("{fps}"));
    shader_params.insert("color_space".into(), color_space.to_string());

    for (k, v) in props {
        match k.as_str() {
            "lighting" | "relight" | "color" | "shader" | "grade" | "mood" | "temp"
            | "exposure" | "overlay_policy" => {
                shader_params.insert(k.clone(), v.clone());
            }
            "audio" | "voiceover" | "score" | "sfx" | "loudness" | "dialogue" => {
                audio_params.insert(k.clone(), v.clone());
            }
            _ => {
                camera_params.insert(k.clone(), v.clone());
            }
        }
    }

    let upstream_hashes = collect_dep_hashes(upstream_deps, node_hashes);

    // Camera / Geometry pass
    let cam_id = format!("{prefix}:camera");
    let cam_hash = hash_node(
        DagNodeKind::CameraPass,
        &cam_id,
        &upstream_hashes,
        &camera_params,
        Some(start_ms),
        Some(end_ms),
    );
    node_hashes.insert(cam_id.clone(), cam_hash.clone());
    nodes.push(DagNode {
        id: cam_id.clone(),
        kind: DagNodeKind::CameraPass,
        deps: upstream_deps.to_vec(),
        content_hash: cam_hash,
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
        params: camera_params,
    });

    // Shader / Lighting pass (depends on camera pass)
    let shader_id = format!("{prefix}:shader");
    let shader_deps = vec![cam_id.clone()];
    let shader_dep_hashes = collect_dep_hashes(&shader_deps, node_hashes);
    let shader_hash = hash_node(
        DagNodeKind::ShaderPass,
        &shader_id,
        &shader_dep_hashes,
        &shader_params,
        Some(start_ms),
        Some(end_ms),
    );
    node_hashes.insert(shader_id.clone(), shader_hash.clone());
    nodes.push(DagNode {
        id: shader_id.clone(),
        kind: DagNodeKind::ShaderPass,
        deps: shader_deps,
        content_hash: shader_hash,
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
        params: shader_params,
    });

    // Audio pass (depends only on upstream ingest/dramaturgy — decoupled from lighting/shader!)
    let audio_id = format!("{prefix}:audio");
    let audio_hash = hash_node(
        DagNodeKind::AudioPass,
        &audio_id,
        &upstream_hashes,
        &audio_params,
        Some(start_ms),
        Some(end_ms),
    );
    node_hashes.insert(audio_id.clone(), audio_hash.clone());
    nodes.push(DagNode {
        id: audio_id.clone(),
        kind: DagNodeKind::AudioPass,
        deps: upstream_deps.to_vec(),
        content_hash: audio_hash,
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
        params: audio_params,
    });

    // Composite pass (merges shader + audio)
    let comp_id = format!("{prefix}:composite");
    let comp_deps = vec![shader_id, audio_id];
    let comp_dep_hashes = collect_dep_hashes(&comp_deps, node_hashes);
    let comp_params = BTreeMap::new();
    let comp_hash = hash_node(
        DagNodeKind::Composite,
        &comp_id,
        &comp_dep_hashes,
        &comp_params,
        Some(start_ms),
        Some(end_ms),
    );
    node_hashes.insert(comp_id.clone(), comp_hash.clone());
    nodes.push(DagNode {
        id: comp_id.clone(),
        kind: DagNodeKind::Composite,
        deps: comp_deps,
        content_hash: comp_hash,
        start_ms: Some(start_ms),
        end_ms: Some(end_ms),
        params: comp_params,
    });

    comp_id
}

fn resolve_sequence_deps(
    from_ref: Option<&str>,
    source_nodes: &BTreeMap<String, String>,
    dramaturgy_nodes: &BTreeMap<String, String>,
) -> Vec<String> {
    if let Some(r) = from_ref {
        let root_ident = r.split('.').next().unwrap_or(r);
        if let Some(id) = dramaturgy_nodes.get(root_ident) {
            return vec![id.clone()];
        }
        if let Some(id) = source_nodes.get(root_ident) {
            return vec![id.clone()];
        }
    }
    let mut all: Vec<String> = source_nodes.values().cloned().collect();
    all.sort();
    all
}

fn collect_dep_hashes(deps: &[String], map: &BTreeMap<String, String>) -> Vec<String> {
    deps.iter()
        .map(|d| map.get(d).cloned().unwrap_or_default())
        .collect()
}

fn hash_node(
    kind: DagNodeKind,
    id: &str,
    dep_hashes: &[String],
    params: &BTreeMap<String, String>,
    start_ms: Option<u64>,
    end_ms: Option<u64>,
) -> String {
    #[derive(Serialize)]
    struct NodePayload<'a> {
        kind: DagNodeKind,
        id: &'a str,
        dep_hashes: &'a [String],
        params: &'a BTreeMap<String, String>,
        start_ms: Option<u64>,
        end_ms: Option<u64>,
    }
    hash_json(&NodePayload {
        kind,
        id,
        dep_hashes,
        params,
        start_ms,
        end_ms,
    })
}

pub fn hash_json<T: Serialize>(val: &T) -> String {
    let bytes = serde_json::to_vec(val).expect("canonical JSON serialization must succeed");
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeDiffStatus {
    Reused,
    Invalidated,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeDiffEntry {
    pub id: String,
    pub kind: DagNodeKind,
    pub status: NodeDiffStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_hash: Option<String>,
}

/// Cache invalidation summary comparing two `RenderPlan` revisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanDiff {
    pub base_plan_hash: String,
    pub next_plan_hash: String,
    pub root_changed: bool,
    pub reused_count: usize,
    pub invalidated_count: usize,
    pub added_count: usize,
    pub removed_count: usize,
    pub cache_hit_ratio: f64,
    pub nodes: Vec<NodeDiffEntry>,
}

/// Compare two `RenderPlan` manifests to identify reusable cached DAG nodes vs invalidated passes.
pub fn diff_plans(base: &RenderPlan, next: &RenderPlan) -> PlanDiff {
    let base_map: BTreeMap<&str, &DagNode> =
        base.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let next_map: BTreeMap<&str, &DagNode> =
        next.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let mut entries = Vec::new();
    let mut reused_count = 0usize;
    let mut invalidated_count = 0usize;
    let mut added_count = 0usize;
    let mut removed_count = 0usize;

    for node in &next.nodes {
        match base_map.get(node.id.as_str()) {
            Some(prev) if prev.content_hash == node.content_hash => {
                reused_count += 1;
                entries.push(NodeDiffEntry {
                    id: node.id.clone(),
                    kind: node.kind,
                    status: NodeDiffStatus::Reused,
                    old_hash: Some(prev.content_hash.clone()),
                    new_hash: Some(node.content_hash.clone()),
                });
            }
            Some(prev) => {
                invalidated_count += 1;
                entries.push(NodeDiffEntry {
                    id: node.id.clone(),
                    kind: node.kind,
                    status: NodeDiffStatus::Invalidated,
                    old_hash: Some(prev.content_hash.clone()),
                    new_hash: Some(node.content_hash.clone()),
                });
            }
            None => {
                added_count += 1;
                entries.push(NodeDiffEntry {
                    id: node.id.clone(),
                    kind: node.kind,
                    status: NodeDiffStatus::Added,
                    old_hash: None,
                    new_hash: Some(node.content_hash.clone()),
                });
            }
        }
    }

    for node in &base.nodes {
        if !next_map.contains_key(node.id.as_str()) {
            removed_count += 1;
            entries.push(NodeDiffEntry {
                id: node.id.clone(),
                kind: node.kind,
                status: NodeDiffStatus::Removed,
                old_hash: Some(node.content_hash.clone()),
                new_hash: None,
            });
        }
    }

    let total_next = next.nodes.len();
    let cache_hit_ratio = if total_next == 0 {
        1.0
    } else {
        reused_count as f64 / total_next as f64
    };

    PlanDiff {
        base_plan_hash: base.plan_hash.clone(),
        next_plan_hash: next.plan_hash.clone(),
        root_changed: base.plan_hash != next.plan_hash,
        reused_count,
        invalidated_count,
        added_count,
        removed_count,
        cache_hit_ratio,
        nodes: entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_lexer_parser::parse_source;
    use kino_typecheck::{check_ast, CheckOptions};

    #[test]
    fn plan_hashes_are_completely_deterministic() {
        let src = r#"
master_targets DualRelease {
    cinema_wide: Target(aspect: 2.39:1, res: 4096x1716, framing: Anamorphic_RuleOfThirds),
    mobile_short: Target(aspect: 9:16, res: 1080x1920, framing: DynamicSubjectTrack(lead_room: 0.15))
}
film "DeterminismTest" (format: 16:9, fps: 24fps, color: ACEScg) {
    source Raw = ingest_video("raw.mp4") { mode: Amateur_Footage }
    sequence Climax [0.0s .. 10.0s] from Raw {
        camera: VirtualRig(lens: 35mm),
        lighting: Relight(mood: "neon_rain", temp: 4800K),
        audio: [dialogue_clean(-14LUFS)]
    }
}
"#;
        let ast1 = parse_source("det.kino", src).unwrap();
        let ast2 = parse_source("det.kino", src).unwrap();
        let m1 = check_ast(&ast1, &CheckOptions::default()).unwrap();
        let m2 = check_ast(&ast2, &CheckOptions::default()).unwrap();
        let p1 = build_render_plan(&m1);
        let p2 = build_render_plan(&m2);

        assert_eq!(p1.plan_hash, p2.plan_hash);
        assert_eq!(p1.nodes, p2.nodes);
        assert_eq!(p1.targets.len(), 2);
        assert_eq!(p1.targets[0].aspect, "2.39:1");
        assert_eq!(p1.targets[1].aspect, "9:16");
    }

    #[test]
    fn lighting_change_only_invalidates_shader_and_downstream_not_ingest_or_audio() {
        let make_src = |temp: &str| {
            format!(
                r#"
film "CacheTest" (format: 16:9, fps: 24fps, color: ACEScg) {{
    source Raw = ingest_video("wayang_4h.mp4") {{ mode: Wayang_Marathon }}
    sequence Scene1 [0.0s .. 20.0s] from Raw {{
        camera: VirtualRig(lens: 50mm),
        lighting: Relight(mood: "storm", temp: {temp}),
        audio: [dialogue_clean(-14LUFS)]
    }}
}}
"#
            )
        };

        let p_a = build_render_plan(
            &check_ast(
                &parse_source("c.kino", &make_src("4800K")).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );
        let p_b = build_render_plan(
            &check_ast(
                &parse_source("c.kino", &make_src("3200K")).unwrap(),
                &CheckOptions::default(),
            )
            .unwrap(),
        );

        // Ingest, camera, and audio passes MUST keep identical hashes!
        assert_eq!(
            p_a.node_by_id("ingest:Raw").unwrap().content_hash,
            p_b.node_by_id("ingest:Raw").unwrap().content_hash
        );
        assert_eq!(
            p_a.node_by_id("seq:Scene1:camera").unwrap().content_hash,
            p_b.node_by_id("seq:Scene1:camera").unwrap().content_hash
        );
        assert_eq!(
            p_a.node_by_id("seq:Scene1:audio").unwrap().content_hash,
            p_b.node_by_id("seq:Scene1:audio").unwrap().content_hash
        );

        // Shader, composite, and root plan hash MUST change!
        assert_ne!(
            p_a.node_by_id("seq:Scene1:shader").unwrap().content_hash,
            p_b.node_by_id("seq:Scene1:shader").unwrap().content_hash
        );
        assert_ne!(
            p_a.node_by_id("seq:Scene1:composite").unwrap().content_hash,
            p_b.node_by_id("seq:Scene1:composite").unwrap().content_hash
        );
        assert_ne!(p_a.plan_hash, p_b.plan_hash);

        let diff = diff_plans(&p_a, &p_b);
        assert!(diff.root_changed);
        assert_eq!(diff.reused_count, 3); // ingest:Raw, seq:Scene1:camera, seq:Scene1:audio
        assert_eq!(diff.invalidated_count, 4); // shader, composite, master, target
        assert_eq!(diff.added_count, 0);
        assert_eq!(diff.removed_count, 0);
        assert!(diff.cache_hit_ratio > 0.40 && diff.cache_hit_ratio < 0.45);
    }
}
