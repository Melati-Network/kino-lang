"""KINO Director Agent — Dramaturgy synthesis, self-healing compiler loop, and end-to-end orchestration."""

from dataclasses import dataclass
import json
from pathlib import Path
import subprocess
from typing import Any, Callable


@dataclass
class CompilerCheckResult:
    ok: bool
    status: str
    error_count: int
    diagnostics: list[dict[str, Any]]


def run_kino_check(
    kino_file: str | Path,
    kino_bin: str = "kino",
) -> CompilerCheckResult:
    """Run `kino check <file> --format json` and return structured diagnostics."""
    proc = subprocess.run(
        [kino_bin, "check", str(kino_file), "--format", "json"],
        capture_output=True,
        text=True,
        check=False,
    )
    payload = json.loads(proc.stdout)
    return CompilerCheckResult(
        ok=payload.get("status") == "OK",
        status=payload.get("status", "COMPILE_ERROR"),
        error_count=int(payload.get("error_count", 0)),
        diagnostics=payload.get("diagnostics", []),
    )


def self_healing_loop(
    kino_file: str | Path,
    patch_fn: Callable[[str, list[dict[str, Any]]], str],
    max_attempts: int = 5,
    kino_bin: str = "kino",
) -> CompilerCheckResult:
    """Iteratively validate `.kino` source and feed JSON diagnostics to a patch function."""
    path = Path(kino_file)
    last_result = run_kino_check(path, kino_bin=kino_bin)
    for _ in range(max_attempts):
        if last_result.ok:
            return last_result
        current_src = path.read_text(encoding="utf-8")
        patched_src = patch_fn(current_src, last_result.diagnostics)
        path.write_text(patched_src, encoding="utf-8")
        last_result = run_kino_check(path, kino_bin=kino_bin)
    return last_result


from .synthesizer import DirectorOptions, synthesize_kino  # noqa: E402
from .healer import (  # noqa: E402
    DiagnosticAutoHealer,
    DirectPipelineResult,
    HealReport,
    RepairAction,
    direct_and_compile,
    heal_kino_file,
)

__all__ = [
    "CompilerCheckResult",
    "DirectorOptions",
    "DiagnosticAutoHealer",
    "DirectPipelineResult",
    "HealReport",
    "RepairAction",
    "run_kino_check",
    "self_healing_loop",
    "synthesize_kino",
    "heal_kino_file",
    "direct_and_compile",
]
