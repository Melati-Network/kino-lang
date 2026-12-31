"""KINO Previz Engine bridge — invokes `kino previz`, inspects framing safe-zones, and plans optional FFmpeg animatics."""

from dataclasses import dataclass
import json
from pathlib import Path
import shutil
import subprocess
from typing import Any


@dataclass
class PrevizResult:
    project_id: str
    plan_hash: str
    shots: int
    targets: list[str]
    manifest_path: Path
    storyboard_svg_path: Path
    html_player_path: Path


def generate_previz(
    input_path: str | Path,
    out_dir: str | Path,
    kino_bin: str = "kino",
) -> PrevizResult:
    """Run `kino previz <input> --out <out_dir> --format json` and return generated paths."""
    proc = subprocess.run(
        [kino_bin, "previz", str(input_path), "--out", str(out_dir), "--format", "json"],
        capture_output=True,
        text=True,
        check=True,
    )
    data = json.loads(proc.stdout)
    return PrevizResult(
        project_id=data["project_id"],
        plan_hash=data["plan_hash"],
        shots=int(data["shots"]),
        targets=list(data["targets"]),
        manifest_path=Path(data["manifest_path"]),
        storyboard_svg_path=Path(data["storyboard_svg_path"]),
        html_player_path=Path(data["html_player_path"]),
    )


def load_previz_manifest(manifest_path: str | Path) -> dict[str, Any]:
    return json.loads(Path(manifest_path).read_text(encoding="utf-8"))


def build_ffmpeg_animatic_cmd(
    manifest: dict[str, Any],
    target_name: str,
    output_mp4: str | Path,
) -> list[str]:
    """Construct a deterministic FFmpeg command to render a solid-color Kelvin-tinted animatic previz."""
    targets = {t["name"]: t for t in manifest.get("targets", [])}
    if target_name not in targets:
        raise ValueError(f"Unknown target '{target_name}'; available: {list(targets)}")
    target = targets[target_name]
    w, h = int(target["width"]), int(target["height"])
    fps = int(round(float(manifest.get("fps", 24.0))))
    shots = manifest.get("shots", [])
    if not shots:
        raise ValueError("Previz manifest contains no shots.")

    cmd: list[str] = ["ffmpeg", "-y"]
    filter_parts: list[str] = []
    concat_inputs: list[str] = []
    for idx, sh in enumerate(shots):
        dur_sec = max(0.25, (int(sh["end_ms"]) - int(sh["start_ms"])) / 1000.0)
        hex_color = str(sh.get("tint_hex", "#38bdf8")).lstrip("#")
        cmd.extend(["-f", "lavfi", "-i", f"color=c=0x{hex_color}:s={w}x{h}:r={fps}:d={dur_sec:.3f}"])
        sz = target["safe_zone"]
        sx = int(round(sz["x"] * w))
        sy = int(round(sz["y"] * h))
        sw = int(round(sz["width"] * w))
        sh_px = int(round(sz["height"] * h))
        filter_parts.append(
            f"[{idx}:v]drawbox=x={sx}:y={sy}:w={sw}:h={sh_px}:color=cyan@0.7:t=3[v{idx}]"
        )
        concat_inputs.append(f"[v{idx}]")

    filter_complex = ";".join(filter_parts) + f";{''.join(concat_inputs)}concat=n={len(shots)}:v=1:a=0[vout]"
    cmd.extend(["-filter_complex", filter_complex, "-map", "[vout]", "-pix_fmt", "yuv420p", str(output_mp4)])
    return cmd


def ffmpeg_available() -> bool:
    return shutil.which("ffmpeg") is not None
