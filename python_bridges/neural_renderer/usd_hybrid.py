"""OpenUSD + Hybrid Neural Render Backend (3DGS / Guided Diffusion Relight / Lip-Sync / ACEScg)."""

from __future__ import annotations

import json
from pathlib import Path
import re
from typing import Any

from .artifact_store import ContentAddressedStore, StoredNodeArtifact


def _extract_unit_num(text: str, suffix: str, default: float) -> float:
    m = re.search(rf"([+-]?\d+(?:\.\d+)?)\s*{re.escape(suffix)}\b", text)
    return float(m.group(1)) if m else default


def _extract_fstop(text: str, default: float = 2.8) -> float:
    m = re.search(r"f/(\d+(?:\.\d+)?)", text)
    return float(m.group(1)) if m else default


def emit_usda_camera_scene(
    node: dict[str, Any],
    fps: float,
) -> str:
    """Emit a deterministic ASCII OpenUSD (`.usda`) camera & stage descriptor for a CameraPass node."""
    params_text = " ".join(f"{k}:{v}" for k, v in node.get("params", {}).items())
    focal_mm = _extract_unit_num(params_text, "mm", 35.0)
    fstop = _extract_fstop(params_text, 2.8)
    cam_height = _extract_unit_num(params_text, "m", 1.6)
    start_ms = int(node.get("start_ms") or 0)
    end_ms = int(node.get("end_ms") or 1000)
    start_frame = int(round((start_ms / 1000.0) * fps))
    end_frame = max(start_frame + 1, int(round((end_ms / 1000.0) * fps)))

    return f"""#usda 1.0
(
    doc = "KINO Deterministic Scene Graph — {node['id']}"
    metersPerUnit = 1
    upAxis = "Y"
    timeCodesPerSecond = {fps:.2f}
    startTimeCode = {start_frame}
    endTimeCode = {end_frame}
)

def Xform "World"
{{
    def Camera "KinoVirtualRig"
    {{
        float focalLength = {focal_mm:.2f}
        float fStop = {fstop:.2f}
        float horizontalAperture = 36.0
        float verticalAperture = 20.25
        double3 xformOp:translate = (0.0, {cam_height:.2f}, -4.6)
        uniform token[] xformOpOrder = ["xformOp:translate"]
    }}

    def Xform "HeroSubjectAnchor"
    {{
        double3 xformOp:translate = (0.0, 0.0, 1.5)
        uniform token[] xformOpOrder = ["xformOp:translate"]
    }}
}}
"""


class OpenUsdHybridBackend:
    """Hybrid render backend executing KINO DAG passes into deterministic artifacts.

    - `camera_pass` -> `.usda` OpenUSD scene graph + depth/pose pass descriptor
    - `shader_pass` -> 3DGS + guided diffusion relight + ACEScg LUT job artifact
    - `audio_pass`  -> voiceprint dub + lip-sync viseme track + -14LUFS mastering spec
    - `composite` / `master_timeline` -> deterministic pass merge manifest
    - `encode_target` -> target container payload bound to `plan_hash` & `target_hash`
    """

    backend_name: str = "stub"

    def __init__(self, out_dir: str | Path, color_space: str = "ACEScg") -> None:
        self.out_dir = Path(out_dir)
        self.out_dir.mkdir(parents=True, exist_ok=True)
        self.color_space = color_space

    def execute_node(
        self,
        plan: dict[str, Any],
        node: dict[str, Any],
        dep_artifacts: dict[str, StoredNodeArtifact],
        store: ContentAddressedStore,
    ) -> StoredNodeArtifact:
        node_id = node["id"]
        kind = node["kind"]
        content_hash = node["content_hash"]
        fps = float(plan.get("fps", 24.0))

        if kind == "camera_pass":
            usda = emit_usda_camera_scene(node, fps=fps)
            return store.put_bytes(
                node_id=node_id,
                kind=kind,
                content_hash=content_hash,
                filename="scene.usda",
                data=usda.encode("utf-8"),
                metadata={
                    "format": "usda",
                    "passes": ["depth", "normal", "pose_3d", "motion_vectors"],
                },
            )

        if kind == "shader_pass":
            params = node.get("params", {})
            payload = {
                "node_id": node_id,
                "pipeline": "3DGS_GuidedDiffusion_Relight",
                "color_space": params.get("color_space", self.color_space),
                "lut_transform": "ACEScg_to_Rec709_Cinema",
                "params": params,
                "upstream_hashes": {k: v.content_hash for k, v in dep_artifacts.items()},
            }
            return store.put_json(node_id, kind, content_hash, "shader_pass.json", payload)

        if kind == "audio_pass":
            params = node.get("params", {})
            payload = {
                "node_id": node_id,
                "pipeline": "VoiceprintDub_LipSync_LoudnessMaster",
                "target_lufs": -14.0,
                "true_peak_dbtp": -1.0,
                "sample_rate_hz": 48000,
                "lip_sync_enabled": True,
                "params": params,
            }
            return store.put_json(node_id, kind, content_hash, "audio_master.json", payload)

        if kind == "encode_target":
            target_name = node_id.split(":", 1)[-1]
            safe_name = f"{plan['project_id']}_{target_name}.mp4"
            target_out_path = self.out_dir / safe_name
            container_payload = json.dumps(
                {
                    "kino_container": "mp4_master_stub_v1",
                    "project_id": plan["project_id"],
                    "plan_hash": plan["plan_hash"],
                    "target_name": target_name,
                    "target_hash": content_hash,
                    "color_space": plan.get("color_space", self.color_space),
                    "fps": fps,
                    "params": node.get("params", {}),
                    "upstream_hashes": {k: v.content_hash for k, v in dep_artifacts.items()},
                },
                indent=2,
                sort_keys=True,
            ).encode("utf-8")
            target_out_path.write_bytes(container_payload)
            return store.put_bytes(
                node_id=node_id,
                kind=kind,
                content_hash=content_hash,
                filename=safe_name,
                data=container_payload,
                metadata={"exported_artifact_path": str(target_out_path)},
            )

        # Generic DAG nodes: ingest, dramaturgy, composite, master_timeline
        payload = {
            "node_id": node_id,
            "kind": kind,
            "params": node.get("params", {}),
            "start_ms": node.get("start_ms"),
            "end_ms": node.get("end_ms"),
            "upstream_hashes": {k: v.content_hash for k, v in dep_artifacts.items()},
        }
        return store.put_json(node_id, kind, content_hash, f"{kind}.json", payload)
