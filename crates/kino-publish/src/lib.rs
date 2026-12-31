use kino_dag::RenderPlan;
use kino_diagnostic::{codes, Diagnostic, Span};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// Manifest returned by a GPU render worker alongside rendered `.mp4` artifacts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerArtifactManifest {
    pub episode_id: String,
    pub plan_hash: String,
    pub target_name: String,
    pub target_hash: String,
    pub artifact_path: String,
    pub artifact_sha256: String,
    #[serde(default)]
    pub language: Option<String>,
}

/// Entry persisted in `release_ledger.json` mapping `episode_id -> plan_hash -> platform_post_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseLedgerEntry {
    pub episode_id: String,
    pub plan_hash: String,
    pub target_name: String,
    pub artifact_sha256: String,
    pub language: Option<String>,
    pub platform_post_id: Option<String>,
    pub status: ReleaseStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseStatus {
    VerifiedQueued,
    Published,
}

/// Persistent ledger preventing duplicate uploads or version/language mismatches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseLedger {
    pub entries: BTreeMap<String, ReleaseLedgerEntry>,
}

impl ReleaseLedger {
    pub fn key(episode_id: &str, target_name: &str) -> String {
        format!("{episode_id}::{target_name}")
    }

    pub fn load_or_default(path: &Path) -> Result<Self, std::io::Error> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn check_not_duplicate(
        &self,
        manifest: &WorkerArtifactManifest,
        source_file: &str,
    ) -> Result<(), Diagnostic> {
        let key = Self::key(&manifest.episode_id, &manifest.target_name);
        if let Some(existing) = self.entries.get(&key) {
            if existing.plan_hash == manifest.plan_hash
                && existing.status == ReleaseStatus::Published
            {
                return Err(Diagnostic::error(
                    codes::E_DUPLICATE_PUBLISH,
                    Span::new(source_file, 1, 1),
                    format!("publish.{}.{}", manifest.episode_id, manifest.target_name),
                    "This exact plan_hash and target has already been published. Update the `.kino` script or skip re-uploading.",
                )
                .with_found(&manifest.plan_hash));
            }
        }
        Ok(())
    }

    pub fn record_verified(&mut self, manifest: &WorkerArtifactManifest) {
        let key = Self::key(&manifest.episode_id, &manifest.target_name);
        self.entries.insert(
            key,
            ReleaseLedgerEntry {
                episode_id: manifest.episode_id.clone(),
                plan_hash: manifest.plan_hash.clone(),
                target_name: manifest.target_name.clone(),
                artifact_sha256: manifest.artifact_sha256.clone(),
                language: manifest.language.clone(),
                platform_post_id: None,
                status: ReleaseStatus::VerifiedQueued,
            },
        );
    }

    pub fn mark_published(
        &mut self,
        episode_id: &str,
        target_name: &str,
        platform_post_id: impl Into<String>,
    ) -> bool {
        let key = Self::key(episode_id, target_name);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.platform_post_id = Some(platform_post_id.into());
            entry.status = ReleaseStatus::Published;
            true
        } else {
            false
        }
    }
}

/// Computes SHA-256 hex digest of an arbitrary file on disk (e.g., rendered `.mp4`).
pub fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// Strict lockstep verification: rejects any worker artifact whose `plan_hash`,
/// `target_name`, `target_hash`, or `episode_id` does not match the compiled `RenderPlan`.
pub fn verify_lockstep(
    plan: &RenderPlan,
    manifest: &WorkerArtifactManifest,
) -> Result<(), Diagnostic> {
    let span = Span::new(&plan.source_file, 1, 1);

    if manifest.plan_hash != plan.plan_hash {
        return Err(Diagnostic::error(
            codes::E_LOCKSTEP_HASH_MISMATCH,
            span,
            format!("publish.{}.plan_hash", plan.project_id),
            "Re-render on the GPU worker using the latest `render_plan.json` before publishing.",
        )
        .with_expected(&plan.plan_hash)
        .with_found(&manifest.plan_hash)
        .with_message(
            "Strict lockstep rejected artifact: worker plan_hash does not match compiled RenderPlan.",
        ));
    }

    if manifest.episode_id != plan.project_id {
        return Err(Diagnostic::error(
            codes::E_LOCKSTEP_HASH_MISMATCH,
            span,
            format!("publish.{}.episode_id", plan.project_id),
            "Verify that the worker manifest belongs to the same episode/film as the RenderPlan.",
        )
        .with_expected(&plan.project_id)
        .with_found(&manifest.episode_id));
    }

    let Some(target) = plan.targets.iter().find(|t| t.name == manifest.target_name) else {
        return Err(Diagnostic::error(
            codes::E_LOCKSTEP_HASH_MISMATCH,
            span,
            format!("publish.{}.target", plan.project_id),
            "Ensure `target_name` matches one of the `targets` declared in `render_plan.json`.",
        )
        .with_found(&manifest.target_name));
    };

    if manifest.target_hash != target.target_hash {
        return Err(Diagnostic::error(
            codes::E_LOCKSTEP_HASH_MISMATCH,
            span,
            format!("publish.{}.{}.target_hash", plan.project_id, target.name),
            "Re-encode this render target from the matching RenderPlan.",
        )
        .with_expected(&target.target_hash)
        .with_found(&manifest.target_hash));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kino_dag::build_render_plan;
    use kino_lexer_parser::parse_source;
    use kino_typecheck::{check_ast, CheckOptions};

    fn sample_plan() -> RenderPlan {
        let src = r#"
master_targets Dual {
    mobile_short: Target(aspect: 9:16, res: 1080x1920, framing: DynamicSubjectTrack)
}
film "LockstepFilm" (fps: 24fps) {
    sequence S [0.0s .. 10.0s] {
        camera: VirtualRig(lens: 35mm)
    }
}
"#;
        let ast = parse_source("lockstep.kino", src).unwrap();
        let checked = check_ast(&ast, &CheckOptions::default()).unwrap();
        build_render_plan(&checked)
    }

    #[test]
    fn accepts_matching_worker_manifest() {
        let plan = sample_plan();
        let target = &plan.targets[0];
        let manifest = WorkerArtifactManifest {
            episode_id: plan.project_id.clone(),
            plan_hash: plan.plan_hash.clone(),
            target_name: target.name.clone(),
            target_hash: target.target_hash.clone(),
            artifact_path: "out/lockstep_9x16.mp4".into(),
            artifact_sha256: "deadbeef".into(),
            language: Some("en-US".into()),
        };
        verify_lockstep(&plan, &manifest).expect("matching manifest should pass lockstep");
    }

    #[test]
    fn rejects_stale_plan_hash() {
        let plan = sample_plan();
        let target = &plan.targets[0];
        let manifest = WorkerArtifactManifest {
            episode_id: plan.project_id.clone(),
            plan_hash: "0000stale_hash".into(),
            target_name: target.name.clone(),
            target_hash: target.target_hash.clone(),
            artifact_path: "out/stale.mp4".into(),
            artifact_sha256: "deadbeef".into(),
            language: Some("en-US".into()),
        };
        let err = verify_lockstep(&plan, &manifest).expect_err("stale hash must be rejected");
        assert_eq!(err.error_code, codes::E_LOCKSTEP_HASH_MISMATCH);
    }

    #[test]
    fn rejects_duplicate_published_plan_hash() {
        let plan = sample_plan();
        let target = &plan.targets[0];
        let manifest = WorkerArtifactManifest {
            episode_id: plan.project_id.clone(),
            plan_hash: plan.plan_hash.clone(),
            target_name: target.name.clone(),
            target_hash: target.target_hash.clone(),
            artifact_path: "out/lockstep_9x16.mp4".into(),
            artifact_sha256: "deadbeef".into(),
            language: Some("en-US".into()),
        };
        let mut ledger = ReleaseLedger::default();
        ledger.record_verified(&manifest);
        assert!(ledger.mark_published(&manifest.episode_id, &manifest.target_name, "yt_post_99"));

        let err = ledger
            .check_not_duplicate(&manifest, "lockstep.kino")
            .expect_err("duplicate published plan_hash must be rejected");
        assert_eq!(err.error_code, codes::E_DUPLICATE_PUBLISH);
    }
}
