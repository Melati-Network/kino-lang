"""CLI entrypoint for Phase 4 Scale-to-Zero GPU Worker (`python3 -m python_bridges.neural_renderer`)."""

from __future__ import annotations

import argparse
import sys

from . import ContentAddressedStore, ScaleToZeroScheduler, load_render_plan


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="kino-worker",
        description="KINO Phase 4 Scale-to-Zero Hybrid Render Worker",
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_build = sub.add_parser("build", help="Execute a compiled render_plan.json incrementally")
    p_build.add_argument("--plan", required=True, help="Path to render_plan.json")
    p_build.add_argument("--store", default=".kino_cache", help="Content-addressed artifact cache dir")
    p_build.add_argument("--out-dir", required=True, help="Output directory for target masters & manifests")
    p_build.add_argument("--gpu-sku", default="RTX_4090", choices=["RTX_4090", "A6000", "L40S"])

    args = parser.parse_args(argv)
    plan = load_render_plan(args.plan)
    store = ContentAddressedStore(args.store)
    scheduler = ScaleToZeroScheduler(store=store, gpu_sku=args.gpu_sku)
    result = scheduler.execute_plan(plan, out_dir=args.out_dir)
    print(result.to_json())
    return 0


if __name__ == "__main__":
    sys.exit(main())
