"""KINO Autonomous Self-Healing Patcher & End-to-End Director Pipeline."""

from __future__ import annotations

from dataclasses import dataclass, field
import json
from pathlib import Path
import re
import subprocess
from typing import Any

from python_bridges.ingest_engine import IngestManifest
from python_bridges.previz_engine import PrevizResult, generate_previz
from .synthesizer import DirectorOptions, synthesize_kino


@dataclass
class RepairAction:
    error_code: str
    entity: str
    line: int
    description: str


@dataclass
class HealReport:
    ok: bool
    attempts: int
    repairs: list[RepairAction] = field(default_factory=list)
    remaining_diagnostics: list[dict[str, Any]] = field(default_factory=list)


@dataclass
class DirectPipelineResult:
    project_name: str
    kino_path: Path
    manifest_path: Path
    plan_path: Path
    plan_hash: str
    previz: PrevizResult
    heal_report: HealReport
    state_path: Path | None = None


class DiagnosticAutoHealer:
    """Deterministic self-healing patcher driven by `kino check --format json` diagnostics."""

    def __init__(self, continuity_policy: str = "transition") -> None:
        if continuity_policy not in ("transition", "inherit"):
            raise ValueError("continuity_policy must be 'transition' or 'inherit'")
        self.continuity_policy = continuity_policy
        self.history: list[RepairAction] = []

    def patch(self, source: str, diagnostics: list[dict[str, Any]]) -> str:
        lines = source.splitlines(keepends=True)
        # Apply line-local fixes first without shifting line numbers, then insertions.
        insertions: list[tuple[int, str]] = []

        for diag in diagnostics:
            code = str(diag.get("error_code", ""))
            entity = str(diag.get("entity", ""))
            span = diag.get("span") or {}
            line_no = int(span.get("line", 1))
            expected = diag.get("expected_from_prev_state")
            found = diag.get("found_in_current")

            if code == "E_CONTINUITY_MISMATCH" and expected and found:
                field_name = entity.split(".")[-1]
                if self.continuity_policy == "inherit":
                    for i, ln in enumerate(lines):
                        if re.search(rf"\b{re.escape(field_name)}\s*:", ln):
                            lines[i] = ln.replace(f'"{found}"', f'"{expected}"', 1)
                            self.history.append(
                                RepairAction(
                                    code,
                                    entity,
                                    i + 1,
                                    f'Inherited {field_name} = "{expected}" from PrevState',
                                )
                            )
                            break
                else:
                    # Insert explicit transition before `state {`
                    target_idx = max(0, min(len(lines) - 1, line_no - 1))
                    for i, ln in enumerate(lines):
                        if re.match(r"^\s*state\s*\{", ln):
                            target_idx = i
                            break
                    indent_match = re.match(r"^(\s*)", lines[target_idx]) if lines else None
                    indent = indent_match.group(1) if indent_match else "    "
                    stmt = (
                        f'{indent}transition {field_name} from "{expected}" '
                        f'to "{found}" reason "Auto-bridged continuity transition"\n'
                    )
                    if stmt.strip() not in source:
                        insertions.append((target_idx, stmt))
                        self.history.append(
                            RepairAction(
                                code,
                                entity,
                                target_idx + 1,
                                f'Inserted explicit transition {field_name}: "{expected}" -> "{found}"',
                            )
                        )

            elif code == "E_INVALID_TIMELINE_RANGE":
                idx = line_no - 1
                if 0 <= idx < len(lines):
                    repaired = _repair_reversed_range(lines[idx])
                    if repaired != lines[idx]:
                        lines[idx] = repaired
                        self.history.append(
                            RepairAction(
                                code,
                                entity,
                                line_no,
                                "Fixed reversed or zero-length timeline range",
                            )
                        )

            elif code in ("E_TIMELINE_OVERLAP", "E_TIMELINE_GAP") and expected:
                idx = line_no - 1
                m = re.search(r"(\d+)\s*ms", str(expected))
                if 0 <= idx < len(lines) and m:
                    expected_sec = int(m.group(1)) / 1000.0
                    repaired = _shift_range_start(lines[idx], expected_sec)
                    if repaired != lines[idx]:
                        lines[idx] = repaired
                        self.history.append(
                            RepairAction(
                                code,
                                entity,
                                line_no,
                                f"Aligned timeline start bound to {expected_sec:.1f}s",
                            )
                        )

            elif code == "E_INVALID_PHYSICAL_UNIT" and expected:
                idx = line_no - 1
                param_key = entity.split(".")[-1]
                unit = str(expected).split("|")[0].strip()
                if 0 <= idx < len(lines) and param_key and unit:
                    repaired = _repair_physical_unit(lines[idx], param_key, unit)
                    if repaired != lines[idx]:
                        lines[idx] = repaired
                        self.history.append(
                            RepairAction(
                                code,
                                entity,
                                line_no,
                                f"Attached/corrected physical unit `{unit}` on `{param_key}`",
                            )
                        )

            elif code == "E_FIDELITY_VIOLATION":
                for i, ln in enumerate(lines):
                    if "keep_facts" in ln and "false" in ln:
                        lines[i] = re.sub(r"keep_facts\s*:\s*false", "keep_facts: true", ln)
                        self.history.append(
                            RepairAction(
                                code,
                                entity,
                                i + 1,
                                "Restored `keep_facts: true` to satisfy fidelity contract",
                            )
                        )
                        break

        # Apply insertions from bottom to top so earlier indices remain valid
        for insert_idx, text in sorted(insertions, key=lambda p: p[0], reverse=True):
            lines.insert(insert_idx, text)

        return "".join(lines)


def _repair_reversed_range(line: str) -> str:
    pattern = re.compile(
        r"\[\s*(-?\d+(?:\.\d+)?)(ms|s)\s*\.\.\s*(-?\d+(?:\.\d+)?)(ms|s)\s*\]"
    )

    def repl(m: re.Match[str]) -> str:
        v1, u1, v2, u2 = float(m.group(1)), m.group(2), float(m.group(3)), m.group(4)
        ms1 = v1 * 1000.0 if u1 == "s" else v1
        ms2 = v2 * 1000.0 if u2 == "s" else v2
        if ms1 > ms2:
            lo, hi = max(0.0, ms2), ms1
        else:
            lo, hi = max(0.0, ms1), max(0.0, ms1) + 4000.0
        return f"[{lo / 1000.0:.1f}s .. {hi / 1000.0:.1f}s]"

    return pattern.sub(repl, line, count=1)


def _shift_range_start(line: str, new_start_s: float) -> str:
    pattern = re.compile(
        r"\[\s*(-?\d+(?:\.\d+)?)(ms|s)\s*\.\.\s*(-?\d+(?:\.\d+)?)(ms|s)\s*\]"
    )

    def repl(m: re.Match[str]) -> str:
        v2, u2 = float(m.group(3)), m.group(4)
        end_s = v2 / 1000.0 if u2 == "ms" else v2
        if end_s <= new_start_s:
            end_s = new_start_s + 4.0
        return f"[{new_start_s:.1f}s .. {end_s:.1f}s]"

    return pattern.sub(repl, line, count=1)


def _repair_physical_unit(line: str, key: str, target_unit: str) -> str:
    # Matches `key: 24` or `key: 35K` -> `key: 24fps` or `key: 35mm`
    pattern = re.compile(rf"(\b{re.escape(key)}\s*:\s*)([+-]?\d+(?:\.\d+)?)([A-Za-z/]*)")

    def repl(m: re.Match[str]) -> str:
        prefix, num = m.group(1), m.group(2)
        if target_unit == "f/":
            return f"{prefix}f/{num}"
        return f"{prefix}{num}{target_unit}"

    return pattern.sub(repl, line, count=1)


def heal_kino_file(
    kino_file: str | Path,
    kino_bin: str = "kino",
    max_attempts: int = 6,
    continuity_policy: str = "transition",
) -> HealReport:
    """Run the autonomous self-healing loop on a `.kino` file until it passes `kino check --format json`."""
    from . import run_kino_check

    path = Path(kino_file)
    healer = DiagnosticAutoHealer(continuity_policy=continuity_policy)
    result = run_kino_check(path, kino_bin=kino_bin)
    attempts = 0

    while not result.ok and attempts < max_attempts:
        attempts += 1
        current_src = path.read_text(encoding="utf-8")
        patched = healer.patch(current_src, result.diagnostics)
        if patched == current_src:
            break
        path.write_text(patched, encoding="utf-8")
        result = run_kino_check(path, kino_bin=kino_bin)

    return HealReport(
        ok=result.ok,
        attempts=attempts,
        repairs=healer.history,
        remaining_diagnostics=[] if result.ok else result.diagnostics,
    )


def direct_and_compile(
    manifest: IngestManifest,
    options: DirectorOptions,
    out_dir: str | Path,
    kino_bin: str = "kino",
    emit_state: bool = False,
) -> DirectPipelineResult:
    """End-to-end Phase 3 pipeline: IngestManifest -> .kino -> self-heal -> fmt -> plan -> previz."""
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)

    manifest_path = out / "ingest_manifest.json"
    manifest.save(manifest_path)

    kino_path = out / f"{options.project_name}.kino"
    source = synthesize_kino(manifest, options)
    kino_path.write_text(source, encoding="utf-8")

    # 1. Self-healing check loop
    heal_report = heal_kino_file(kino_path, kino_bin=kino_bin)
    if not heal_report.ok:
        raise RuntimeError(
            f"Director self-healing failed for {kino_path}: {json.dumps(heal_report.remaining_diagnostics, indent=2)}"
        )

    # 2. Canonical formatting (`kino fmt --write`)
    subprocess.run([kino_bin, "fmt", "--write", str(kino_path)], check=True, capture_output=True, text=True)

    # 3. Compile deterministic RenderPlan (`kino plan`)
    plan_path = out / "render_plan.json"
    plan_cmd = [kino_bin, "plan", str(kino_path), "--out", str(plan_path), "--format", "json"]
    if emit_state and options.export_state_path:
        plan_cmd.append("--emit-state")
    plan_proc = subprocess.run(plan_cmd, check=True, capture_output=True, text=True)
    plan_summary = json.loads(plan_proc.stdout)

    # 4. Headless Previz bundle (`kino previz`)
    previz = generate_previz(plan_path, out / "previz", kino_bin=kino_bin)

    state_path = (
        (kino_path.parent / options.export_state_path)
        if (emit_state and options.export_state_path)
        else None
    )

    return DirectPipelineResult(
        project_name=options.project_name,
        kino_path=kino_path,
        manifest_path=manifest_path,
        plan_path=plan_path,
        plan_hash=plan_summary["plan_hash"],
        previz=previz,
        heal_report=heal_report,
        state_path=state_path,
    )
