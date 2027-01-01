"""Scale-to-Zero Remote GPU Worker Scheduler with Content-Addressed DAG Execution."""

from __future__ import annotations

from dataclasses import dataclass, field, asdict
from enum import Enum
import json
from pathlib import Path
from typing import Any

from . import WorkerArtifactManifest, build_worker_manifest
from .artifact_store import ContentAddressedStore, StoredNodeArtifact
from .usd_hybrid import OpenUsdHybridBackend


class WorkerState(str, Enum):
    SCALED_TO_ZERO = "SCALED_TO_ZERO"
    PROVISIONING = "PROVISIONING"
    RUNNING = "RUNNING"
    DRAINING = "DRAINING"


GPU_HOURLY_RATES_USD: dict[str, float] = {
    "RTX_4090": 0.65,
    "A6000": 0.95,
    "L40S": 1.15,
}

NODE_EST_GPU_SECONDS: dict[str, float] = {
    "ingest": 12.0,
    "dramaturgy": 2.0,
    "camera_pass": 3.5,
    "shader_pass": 18.0,
    "audio_pass": 6.0,
    "composite": 4.0,
    "master_timeline": 2.0,
    "encode_target": 5.0,
}


@dataclass
class BuildResult:
    project_id: str
    plan_hash: str
    gpu_sku: str
    worker_final_state: WorkerState
    lifecycle_events: list[str]
    executed_nodes: list[str]
    cached_nodes: list[str]
    cache_hit_ratio: float
    estimated_gpu_seconds: float
    saved_gpu_seconds: float
    estimated_gpu_cost_usd: float
    usd_scene_files: list[str] = field(default_factory=list)
    target_manifests: list[dict[str, Any]] = field(default_factory=list)
    manifest_paths: list[str] = field(default_factory=list)
    backend: str = "stub"

    def to_json(self) -> str:
        data = asdict(self)
        data["worker_final_state"] = self.worker_final_state.value
        return json.dumps(data, indent=2, ensure_ascii=False)


class ScaleToZeroScheduler:
    """Executes a compiled KINO `RenderPlan` on an ephemeral scale-to-zero GPU worker.

    - Checks `ContentAddressedStore` before provisioning GPU compute: if 100% of nodes
      are cached, skips GPU provisioning completely (zero cost!).
    - Always drains and returns worker to `SCALED_TO_ZERO` upon completion or error.
    - Materializes lockstep-bound `WorkerArtifactManifest` JSON files per render target.
    """

    def __init__(
        self,
        store: ContentAddressedStore,
        gpu_sku: str = "RTX_4090",
    ) -> None:
        self.store = store
        self.gpu_sku = gpu_sku
        self.state = WorkerState.SCALED_TO_ZERO

    def execute_plan(
        self,
        plan: dict[str, Any],
        out_dir: str | Path,
        backend: OpenUsdHybridBackend | None = None,
    ) -> BuildResult:
        out = Path(out_dir)
        out.mkdir(parents=True, exist_ok=True)
        render_backend = backend or OpenUsdHybridBackend(
            out_dir=out,
            color_space=str(plan.get("color_space", "ACEScg")),
        )
        backend_name = str(getattr(render_backend, "backend_name", "stub"))
        active_store = (
            self.store
            if backend_name == "stub"
            else ContentAddressedStore(self.store.root / f"backend_{backend_name}")
        )

        nodes: list[dict[str, Any]] = plan.get("nodes", [])
        uncached_nodes = [n for n in nodes if not active_store.has(n["content_hash"])]

        lifecycle: list[str] = [self.state.value]
        executed: list[str] = []
        cached: list[str] = []
        artifacts: dict[str, StoredNodeArtifact] = {}
        usd_files: list[str] = []
        gpu_seconds = 0.0
        saved_seconds = 0.0

        provisioned = False
        try:
            if uncached_nodes:
                self.state = WorkerState.PROVISIONING
                lifecycle.append(f"{self.state.value}:{self.gpu_sku}")
                self.state = WorkerState.RUNNING
                lifecycle.append(self.state.value)
                provisioned = True

            for node in nodes:
                node_id = node["id"]
                kind = node["kind"]
                chash = node["content_hash"]
                est_sec = NODE_EST_GPU_SECONDS.get(kind, 2.0)

                existing = active_store.get(chash)
                if existing is not None:
                    cached.append(node_id)
                    saved_seconds += est_sec
                    artifacts[node_id] = existing
                    # Ensure exported target file exists in out_dir even on cache hit
                    if kind == "encode_target":
                        target_name = node_id.split(":", 1)[-1]
                        dest = out / f"{plan['project_id']}_{target_name}.mp4"
                        if not dest.exists():
                            dest.write_bytes(Path(existing.payload_path).read_bytes())
                else:
                    dep_map = {
                        dep_id: artifacts[dep_id]
                        for dep_id in node.get("deps", [])
                        if dep_id in artifacts
                    }
                    art = render_backend.execute_node(plan, node, dep_map, active_store)
                    executed.append(node_id)
                    gpu_seconds += est_sec
                    artifacts[node_id] = art

                if kind == "camera_pass":
                    usd_files.append(artifacts[node_id].payload_path)
        finally:
            if provisioned:
                self.state = WorkerState.DRAINING
                lifecycle.append(self.state.value)
            self.state = WorkerState.SCALED_TO_ZERO
            lifecycle.append(self.state.value)

        # Emit lockstep WorkerArtifactManifest per target
        lang = None
        if plan.get("localization") and isinstance(plan["localization"], dict):
            lang = plan["localization"].get("props", {}).get("metadata_lang")

        target_manifests: list[dict[str, Any]] = []
        manifest_paths: list[str] = []
        for target in plan.get("targets", []):
            t_name = target["name"]
            art_file = out / f"{plan['project_id']}_{t_name}.mp4"
            manifest: WorkerArtifactManifest = build_worker_manifest(
                plan=plan,
                target_name=t_name,
                artifact_path=art_file,
                language=lang,
            )
            m_path = out / f"{plan['project_id']}_{t_name}.manifest.json"
            manifest.save(m_path)
            target_manifests.append(asdict(manifest))
            manifest_paths.append(str(m_path))

        total_nodes = max(1, len(nodes))
        hit_ratio = round(len(cached) / total_nodes, 4)
        rate_hr = GPU_HOURLY_RATES_USD.get(self.gpu_sku, 0.75)
        est_cost = round((gpu_seconds / 3600.0) * rate_hr, 6)

        return BuildResult(
            project_id=plan["project_id"],
            plan_hash=plan["plan_hash"],
            gpu_sku=self.gpu_sku,
            worker_final_state=self.state,
            lifecycle_events=lifecycle,
            executed_nodes=executed,
            cached_nodes=cached,
            cache_hit_ratio=hit_ratio,
            estimated_gpu_seconds=round(gpu_seconds, 2),
            saved_gpu_seconds=round(saved_seconds, 2),
            estimated_gpu_cost_usd=est_cost,
            usd_scene_files=usd_files,
            target_manifests=target_manifests,
            manifest_paths=manifest_paths,
            backend=backend_name,
        )
