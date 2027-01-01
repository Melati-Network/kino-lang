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
        "examples/folklore_canon.kino",
        "examples/ep_001_opening.kino",
        "examples/ep_002_bimas_vow.kino",
        "examples/amateur_dramatize.kino",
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
fn strict_canon_flag_validates_cross_file_canon_and_entities() {
    for rel in [
        "examples/folklore_rawa_pening.kino",
        "examples/ep_001_opening.kino",
    ] {
        let path = workspace_root().join(rel);
        let output = Command::new(kino_bin())
            .args([
                "check",
                path.to_str().unwrap(),
                "--strict-canon",
                "--format",
                "json",
            ])
            .output()
            .expect("run kino check --strict-canon");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "Example `{rel}` failed --strict-canon!\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }

    let tmp = std::env::temp_dir().join("kino_cli_strict_canon_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let canon_path = tmp.join("shared_canon.kino");
    std::fs::write(
        &canon_path,
        r#"canon Shared { lock_entity: [Hero, Mentor] }"#,
    )
    .unwrap();
    let bad_path = tmp.join("bad_entity.kino");
    std::fs::write(
        &bad_path,
        r#"
film "BadEntity" (format: 16:9, fps: 24fps) {
    canon Assets from "shared_canon.kino" {
        lock_entity: [Hero, GhostEntity]
    }
    sequence S [0.0s .. 5.0s] {
        shot A [0.0s .. 5.0s]: camera(35mm, f/2.0);
    }
}
"#,
    )
    .unwrap();

    let bad_out = Command::new(kino_bin())
        .args([
            "check",
            bad_path.to_str().unwrap(),
            "--strict-canon",
            "--format",
            "json",
        ])
        .output()
        .expect("run check on bad entity");
    assert!(!bad_out.status.success(), "unknown canon entity must fail");
    let bad_json: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&bad_out.stdout)).unwrap();
    assert_eq!(
        bad_json["diagnostics"][0]["error_code"],
        "E_UNKNOWN_CANON_ENTITY"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn end_to_end_plan_and_lockstep_publish_flow() {
    let tmp = std::env::temp_dir().join("kino_cli_e2e_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let ep2 = workspace_root().join("examples/ep_002_bimas_vow.kino");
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

#[test]
fn phase2_fmt_diff_and_previz_end_to_end() {
    let tmp = std::env::temp_dir().join("kino_cli_phase2_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // 1. Test `kino fmt` + `kino fmt --check` idempotency
    let messy_file = tmp.join("messy.kino");
    std::fs::write(
        &messy_file,
        r#"master_targets Dual{wide:Target(aspect:2.39:1,res:4096x1716),short:Target(aspect:9:16,res:1080x1920)}
film "Phase2Demo" (format:16:9,fps:24fps,color:ACEScg){
source Raw=ingest_video("clip.mp4"){mode:Amateur_Footage}
sequence Duel [0.0s..14.0s] from Raw{
lighting:Relight(mood:"dawn",temp:4800K),audio:[dialogue_clean(-14LUFS)]
shot Wide [0.0s..5.0s]: camera(24mm,f/4.0,rig:Crane_Slow);
shot Low [5.0s..10.0s]: camera(50mm,f/1.8,rig:Dolly_In,height:0.7m);
shot OTS [10.0s..14.0s]: camera(85mm,f/2.0,rig:Shoulder_Sway(0.05));
}
}
"#,
    )
    .unwrap();

    // Before formatting, `--check` must fail
    let check_before = Command::new(kino_bin())
        .args(["fmt", "--check", messy_file.to_str().unwrap()])
        .output()
        .expect("run fmt --check");
    assert!(!check_before.status.success());

    // Format in-place
    let fmt_write = Command::new(kino_bin())
        .args(["fmt", "--write", messy_file.to_str().unwrap()])
        .output()
        .expect("run fmt --write");
    assert!(fmt_write.status.success());

    // After formatting, `--check` must succeed
    let check_after = Command::new(kino_bin())
        .args(["fmt", "--check", messy_file.to_str().unwrap()])
        .output()
        .expect("run fmt --check after write");
    assert!(check_after.status.success());

    // 2. Test `kino diff` between 4800K plan and 3200K lighting-edited plan
    let plan_v1 = tmp.join("plan_v1.json");
    let plan_v2 = tmp.join("plan_v2.json");
    assert!(Command::new(kino_bin())
        .args([
            "plan",
            messy_file.to_str().unwrap(),
            "--out",
            plan_v1.to_str().unwrap(),
        ])
        .output()
        .unwrap()
        .status
        .success());

    let edited_src = std::fs::read_to_string(&messy_file)
        .unwrap()
        .replace("4800K", "3200K");
    let edited_file = tmp.join("edited.kino");
    std::fs::write(&edited_file, edited_src).unwrap();

    assert!(Command::new(kino_bin())
        .args([
            "plan",
            edited_file.to_str().unwrap(),
            "--out",
            plan_v2.to_str().unwrap(),
        ])
        .output()
        .unwrap()
        .status
        .success());

    let diff_out = Command::new(kino_bin())
        .args([
            "diff",
            plan_v1.to_str().unwrap(),
            plan_v2.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run kino diff");
    assert!(diff_out.status.success());
    let diff_json: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&diff_out.stdout)).unwrap();
    assert_eq!(diff_json["root_changed"], true);
    assert!(diff_json["reused_count"].as_u64().unwrap() >= 7); // ingest + 3 cameras + 3 audios reused!
    assert!(diff_json["invalidated_count"].as_u64().unwrap() >= 6); // shaders + composites + master + targets

    // 3. Test `kino previz` from compiled `plan_v1.json`
    let previz_dir = tmp.join("previz_out");
    let previz_out = Command::new(kino_bin())
        .args([
            "previz",
            plan_v1.to_str().unwrap(),
            "--out",
            previz_dir.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run kino previz");
    assert!(previz_out.status.success());
    let previz_json: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&previz_out.stdout)).unwrap();
    assert_eq!(previz_json["status"], "OK");
    assert_eq!(previz_json["shots"], 3);
    assert!(previz_dir.join("previz_manifest.json").exists());
    assert!(previz_dir.join("storyboard.svg").exists());
    assert!(previz_dir.join("previz_player.html").exists());

    let svg = std::fs::read_to_string(previz_dir.join("storyboard.svg")).unwrap();
    assert!(svg.contains("2.39:1"));
    assert!(svg.contains("9:16"));
    assert!(svg.contains("Crane_Slow"));

    let _ = std::fs::remove_dir_all(&tmp);
}
