use std::path::PathBuf;
use std::process::Command;

fn kino_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kino"))
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn all_example_kino_files_pass_check_json() {
    let examples = [
        "examples/canon_mahabharata.kino",
        "examples/ep_001_pembuka.kino",
        "examples/ep_002_sumpah_bima.kino",
        "examples/amatir_dramatize.kino",
        "examples/editorial_news.kino",
        "examples/folklore_rawa_pening.kino",
    ];
    for rel in examples {
        let path = workspace_root().join(rel);
        let output = Command::new(kino_bin())
            .args(["check", path.to_str().unwrap(), "--format", "json"])
            .output()
            .expect("run kino check");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "Example `{rel}` failed check!\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout).expect("valid JSON diagnostic report");
        assert_eq!(parsed["status"], "OK", "Expected OK for {rel}");
        assert_eq!(parsed["error_count"], 0);
    }
}

#[test]
fn end_to_end_plan_and_lockstep_publish_flow() {
    let tmp = std::env::temp_dir().join("kino_cli_e2e_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let ep2 = workspace_root().join("examples/ep_002_sumpah_bima.kino");
    let plan_path = tmp.join("plan.json");

    let out = Command::new(kino_bin())
        .args([
            "plan",
            ep2.to_str().unwrap(),
            "--out",
            plan_path.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run kino plan");
    assert!(out.status.success(), "kino plan should succeed");

    let plan_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&plan_path).unwrap()).unwrap();
    let plan_hash = plan_json["plan_hash"].as_str().unwrap().to_string();
    let target0 = &plan_json["targets"][0];

    // Write matching worker artifact manifest
    let manifest_path = tmp.join("worker_manifest.json");
    let manifest = serde_json::json!({
        "episode_id": plan_json["project_id"],
        "plan_hash": plan_hash,
        "target_name": target0["name"],
        "target_hash": target0["target_hash"],
        "artifact_path": "out/ep_002_wide.mp4",
        "artifact_sha256": "abc123def456",
        "language": "en-US"
    });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();

    let ledger_path = tmp.join("release_ledger.json");
    let verify_ok = Command::new(kino_bin())
        .args([
            "verify-publish",
            "--plan",
            plan_path.to_str().unwrap(),
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--ledger",
            ledger_path.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run verify-publish");
    assert!(verify_ok.status.success(), "matching manifest must pass");
    assert!(ledger_path.exists(), "release ledger should be created");

    // Mutate plan_hash in worker manifest -> strict lockstep MUST fail
    let bad_manifest_path = tmp.join("bad_manifest.json");
    let bad_manifest = serde_json::json!({
        "episode_id": plan_json["project_id"],
        "plan_hash": "stale_mismatched_hash",
        "target_name": target0["name"],
        "target_hash": target0["target_hash"],
        "artifact_path": "out/ep_002_stale.mp4",
        "artifact_sha256": "abc123def456",
        "language": "en-US"
    });
    std::fs::write(
        &bad_manifest_path,
        serde_json::to_string_pretty(&bad_manifest).unwrap(),
    )
    .unwrap();

    let verify_fail = Command::new(kino_bin())
        .args([
            "verify-publish",
            "--plan",
            plan_path.to_str().unwrap(),
            "--manifest",
            bad_manifest_path.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run verify-publish with bad hash");
    assert!(!verify_fail.status.success(), "stale manifest must fail");
    let fail_json: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&verify_fail.stdout)).unwrap();
    assert_eq!(fail_json["status"], "COMPILE_ERROR");
    assert_eq!(
        fail_json["diagnostics"][0]["error_code"],
        "E_LOCKSTEP_HASH_MISMATCH"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
