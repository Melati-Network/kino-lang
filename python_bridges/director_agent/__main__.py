"""CLI entry point for KINO Phase 3 Universal Ingest + Director Agent (`python3 -m python_bridges.director_agent`)."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

from python_bridges.ingest_engine import (
    ingest_amateur_video,
    ingest_editorial_article,
    ingest_literary_text,
    ingest_media_auto,
    ingest_wayang_marathon,
)
from . import DirectorOptions, direct_and_compile, heal_kino_file


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="kino-director",
        description="KINO Phase 3/5 Universal Ingest & Autonomous Director Agent",
    )
    parser.add_argument("--kino-bin", default="kino", help="Path to compiled `kino` binary")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_am = sub.add_parser("amateur", help="Dramatize raw amateur footage (auto FFmpeg ingest or SRT)")
    p_am.add_argument("--video", required=True)
    p_am.add_argument("--transcript")
    p_am.add_argument("--use-whisper", action="store_true")
    p_am.add_argument("--name", default="Amateur_Cinema")
    p_am.add_argument("--out-dir", required=True)

    p_auto = sub.add_parser("auto_media", help="Auto-ingest raw .mp4 directly (no SRT needed) via FFmpeg scene & silence detection")
    p_auto.add_argument("--video", required=True)
    p_auto.add_argument("--scene-threshold", type=float, default=0.28)
    p_auto.add_argument("--use-whisper", action="store_true")
    p_auto.add_argument("--name", default="Auto_Media_Cinema")
    p_auto.add_argument("--out-dir", required=True)

    p_wy = sub.add_parser("wayang", help="Slice wayang kulit transcript into a cinema episode")
    p_wy.add_argument("--source", required=True)
    p_wy.add_argument("--transcript", required=True)
    p_wy.add_argument("--override")
    p_wy.add_argument("--prev-state")
    p_wy.add_argument("--export-state")
    p_wy.add_argument("--name", default="Wayang_Episode")
    p_wy.add_argument("--out-dir", required=True)

    p_ed = sub.add_parser("editorial", help="Convert news article + anchor images under Editorial_FactLock")
    p_ed.add_argument("--article", required=True)
    p_ed.add_argument("--images", nargs="*", default=[])
    p_ed.add_argument("--name", default="Editorial_Short")
    p_ed.add_argument("--out-dir", required=True)

    p_fl = sub.add_parser("folklore", help="Adapt folklore / literary markdown into cinema")
    p_fl.add_argument("--text", required=True)
    p_fl.add_argument("--provenance", default="Public_Domain_Folklore")
    p_fl.add_argument("--name", default="Folklore_Pilot")
    p_fl.add_argument("--out-dir", required=True)

    p_heal = sub.add_parser("heal", help="Run self-healing loop on an existing broken `.kino` file")
    p_heal.add_argument("--file", required=True)
    p_heal.add_argument("--policy", choices=["transition", "inherit"], default="transition")

    args = parser.parse_args(argv)

    if args.cmd == "heal":
        report = heal_kino_file(args.file, kino_bin=args.kino_bin, continuity_policy=args.policy)
        print(
            json.dumps(
                {
                    "ok": report.ok,
                    "attempts": report.attempts,
                    "repairs": [r.__dict__ for r in report.repairs],
                    "remaining_diagnostics": report.remaining_diagnostics,
                },
                indent=2,
            )
        )
        return 0 if report.ok else 1

    if args.cmd == "amateur":
        manifest = ingest_amateur_video(
            args.video,
            transcript_path=args.transcript,
            use_whisper=args.use_whisper,
        )
        opts = DirectorOptions(project_name=args.name)
        res = direct_and_compile(manifest, opts, args.out_dir, kino_bin=args.kino_bin)
    elif args.cmd == "auto_media":
        manifest = ingest_media_auto(
            args.video,
            scene_threshold=args.scene_threshold,
            use_whisper=args.use_whisper,
        )
        opts = DirectorOptions(project_name=args.name)
        res = direct_and_compile(manifest, opts, args.out_dir, kino_bin=args.kino_bin)
    elif args.cmd == "wayang":
        manifest = ingest_wayang_marathon(args.source, args.transcript, override_file=args.override)
        opts = DirectorOptions(
            project_name=args.name,
            prev_state_path=args.prev_state,
            export_state_path=args.export_state,
            armor_state="Damaged_Cracked",
            lighting_mood="Night_Storm",
        )
        res = direct_and_compile(
            manifest,
            opts,
            args.out_dir,
            kino_bin=args.kino_bin,
            emit_state=bool(args.export_state),
        )
    elif args.cmd == "editorial":
        manifest = ingest_editorial_article(args.article, args.images)
        opts = DirectorOptions(project_name=args.name, dual_release=False, primary_aspect="9:16")
        res = direct_and_compile(manifest, opts, args.out_dir, kino_bin=args.kino_bin)
    else:
        manifest = ingest_literary_text(args.text, provenance=args.provenance)
        opts = DirectorOptions(project_name=args.name, primary_aspect="2.39:1")
        res = direct_and_compile(manifest, opts, args.out_dir, kino_bin=args.kino_bin)

    print(
        json.dumps(
            {
                "status": "OK",
                "project_name": res.project_name,
                "kino_path": str(res.kino_path),
                "plan_path": str(res.plan_path),
                "plan_hash": res.plan_hash,
                "previz_player": str(res.previz.html_player_path),
                "storyboard_svg": str(res.previz.storyboard_svg_path),
                "heal_attempts": res.heal_report.attempts,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
