"""KINO Director Synthesizer — Converts an `IngestManifest` into canonical `.kino` source code."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import re

from python_bridges.ingest_engine import IngestManifest, IngestMode, SceneBeat


@dataclass
class DirectorOptions:
    project_name: str
    fps: int = 24
    color_space: str = "ACEScg"
    primary_aspect: str = "16:9"
    dual_release: bool = True
    voice_lang: str = "en-US"
    captions_lang: str = "en-US"
    source_lang: str = "en"
    prev_state_path: str | None = None
    export_state_path: str | None = None
    armor_state: str = "Default"
    lighting_mood: str = "Night_Storm"
    canon_file: str | None = None


def _safe_ident(raw: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9_]+", "_", raw.strip()).strip("_")
    if not cleaned:
        return "Scene_Item"
    if cleaned[0].isdigit():
        cleaned = f"S_{cleaned}"
    return cleaned


def _esc_str(val: str) -> str:
    return val.replace("\\", "\\\\").replace('"', '\\"')


def _lighting_for_emotion(emotion: str) -> tuple[str, int]:
    mapping = {
        "climax": ("tense_crimson_storm", 3600),
        "urgent": ("tense_neon_rain", 4400),
        "tense": ("humid_street_sodium", 3400),
        "action": ("forge_amber_sparks", 3500),
        "dramatic": ("crimson_dawn_mist", 3800),
        "mysterious": ("humid_dawn_mist", 4800),
        "analytical": ("clean_editorial_daylight", 5600),
        "relief": ("warm_golden_hour", 4200),
        "dynamic": ("high_contrast_cyber", 5200),
    }
    return mapping.get(emotion, ("cinematic_balanced", 5000))


def _shots_for_beat(beat: SceneBeat) -> list[str]:
    """Generate contiguous sequence-local multi-angle coverage shots for a beat."""
    dur_s = max(3.0, (beat.end_ms - beat.start_ms) / 1000.0)
    if dur_s < 6.0:
        lens = 50 if beat.tension >= 0.75 else 35
        rig = "Dolly_In" if beat.tension >= 0.75 else "SlowPushIn"
        return [
            f"        shot Establish [0.0s .. {dur_s:.1f}s]: camera({lens}mm, f/2.0, rig: {rig});"
        ]

    # Split into 3-shot cinematic coverage: Wide Anchor -> Hero Low Dolly -> OTS/Reaction Close-up
    t1 = round(dur_s * 0.30, 1)
    t2 = round(dur_s * 0.68, 1)
    t3 = round(dur_s, 1)
    rig_mid = "Dolly_In" if beat.tension >= 0.7 else "SlowPushIn"
    rig_end = "Shoulder_Sway(0.05)" if beat.tension >= 0.65 else "Slider_Horizontal"
    return [
        f"        shot Wide_Anchor [0.0s .. {t1:.1f}s]: camera(24mm, f/4.0, rig: Crane_Slow);",
        f"        shot Hero_Low [{t1:.1f}s .. {t2:.1f}s]: camera(50mm, f/1.8, rig: {rig_mid}, height: 0.7m);",
        f"        shot OTS_Reply [{t2:.1f}s .. {t3:.1f}s]: camera(85mm, f/2.0, rig: {rig_end});",
    ]


def synthesize_kino(manifest: IngestManifest, options: DirectorOptions) -> str:
    """Synthesize a complete, type-safe `.kino` program from an `IngestManifest`."""
    lines: list[str] = []
    project_ident = _safe_ident(options.project_name)
    target_dur_s = max(10, int(round(manifest.target_duration_ms / 1000.0)))

    # 1. Optional cross-episode state import
    if manifest.mode == IngestMode.WAYANG_MARATHON:
        lines.append("import Bharatayuddha_Universe.*")
    if options.prev_state_path:
        lines.append(f'import state from "{_esc_str(options.prev_state_path)}" as PrevState')
    if lines:
        lines.append("")

    # 2. Localization block
    lines.extend(
        [
            "localization Global_Export {",
            f'    source_transcript: "{_esc_str(options.source_lang)}",',
            f'    voice_mode: Dubbed("{_esc_str(options.voice_lang)}", preserve_timbre: true),',
            f'    captions: BurnIn(lang: "{_esc_str(options.captions_lang)}", style: "Cinema_Serif_Clean", safe_zone: Mobile_9x16),',
            f'    metadata_lang: "{_esc_str(options.captions_lang)}"',
            "}",
            "",
        ]
    )

    # 3. Master targets block
    if options.dual_release:
        lines.extend(
            [
                "master_targets DualRelease {",
                "    cinema_wide: Target(aspect: 2.39:1, res: 4096x1716, framing: Anamorphic_RuleOfThirds),",
                "    mobile_short: Target(aspect: 9:16, res: 1080x1920, framing: DynamicSubjectTrack(lead_room: 0.15))",
                "}",
                "",
            ]
        )

    # 4. Container header (episode for wayang/continuity, film for general cinema)
    is_episode = manifest.mode == IngestMode.WAYANG_MARATHON or options.prev_state_path is not None
    if is_episode:
        req = " requires continuity(PrevState)" if options.prev_state_path else ""
        lines.append(
            f"episode {project_ident} (target_duration: {target_dur_s}s, fps: {options.fps}fps, color: {options.color_space}){req} {{"
        )
    else:
        aspect = "9:16" if manifest.mode == IngestMode.EDITORIAL_FACT_LOCK else (
            "2.39:1" if manifest.mode == IngestMode.FOLKLORE_REIMAGINE else options.primary_aspect
        )
        lines.append(
            f'film "{_esc_str(project_ident)}" (format: {aspect}, fps: {options.fps}fps, color: {options.color_space}) {{'
        )

    # 5. Source / adapt_window / dramaturgy declarations per domain
    if manifest.mode == IngestMode.WAYANG_MARATHON:
        tc_start = manifest.metadata.get("source_window_start_tc", "00h10m00s")
        tc_end = manifest.metadata.get("source_window_end_tc", "00h12m05s")
        lines.extend(
            [
                f"    adapt_window {manifest.source_id} = MasterStage.slice({tc_start} .. {tc_end}) {{",
                f"        compress_pacing: Tight_Cinema(target: {target_dur_s}s, keep_all_dialogue: true)",
                "    }",
                "",
            ]
        )
    elif manifest.mode == IngestMode.EDITORIAL_FACT_LOCK:
        imgs = manifest.metadata.get("images", [])
        imgs_lit = ", ".join(f'"{_esc_str(Path(i).name)}"' for i in imgs)
        lines.extend(
            [
                f'    source {manifest.source_id} = ingest_editorial(article: "{_esc_str(Path(manifest.uri).name)}", images: [{imgs_lit}]) {{',
                "        mode: Editorial_FactLock,",
                "        keep_facts: true,",
                f"        target_duration: {target_dur_s}s,",
                f'        narration_lang: "{_esc_str(options.voice_lang)}"',
                "    }",
                "",
            ]
        )
    elif manifest.mode == IngestMode.FOLKLORE_REIMAGINE:
        chapter_range = manifest.metadata.get("chapter_range", "act_1..act_2")
        lines.extend(
            [
                f'    source {manifest.source_id} = ingest_literary("{_esc_str(Path(manifest.uri).name)}") {{',
                "        mode: Folklore_Reimagine,",
                f"        provenance: {_safe_ident(manifest.provenance)},",
                f'        chapter_range: "{_esc_str(chapter_range)}",',
                f"        target_duration: {target_dur_s}s",
                "    }",
                "",
            ]
        )
    else:
        lines.extend(
            [
                f'    source {manifest.source_id} = ingest_video("{_esc_str(Path(manifest.uri).name)}") {{',
                f"        mode: {manifest.mode.value},",
                "        extract: [transcript_with_emotion, motion_beats, audio_stems]",
                "    }",
                "",
                f"    dramaturgy Plan = ai_script_from({manifest.source_id}) {{",
                f"        arc: ThreeAct_Short(target: {target_dur_s}s),",
                "        fidelity: Stylized_Cinema,",
                "        keep_facts: true,",
                "        hook_at: 0.0s .. 3.0s",
                "    }",
                "",
            ]
        )

    # 6. Canon lock if entities detected
    if manifest.entities:
        ents = ", ".join(_safe_ident(e) for e in manifest.entities)
        from_clause = f' from "{_esc_str(options.canon_file)}"' if options.canon_file else ""
        lines.extend(
            [
                f"    canon Assets{from_clause} {{",
                f"        lock_entity: [{ents}],",
                f'        voice_lang: "{_esc_str(options.voice_lang)}",',
                f'        captions_lang: "{_esc_str(options.captions_lang)}"',
                "    }",
                "",
            ]
        )

    # 7. Continuity state block for episodes
    if is_episode:
        lines.extend(
            [
                "    state {",
                f'        armor_state: "{_esc_str(options.armor_state)}",',
                f'        lighting_mood: "{_esc_str(options.lighting_mood)}"',
                "    }",
                "",
            ]
        )

    # 8. Sequences generated from extracted beats
    ref_owner = "Plan" if manifest.mode in (IngestMode.AMATEUR_FOOTAGE, IngestMode.PATTERN_ONLY) else manifest.source_id
    for idx, beat in enumerate(manifest.beats):
        seq_name = _safe_ident(f"Act{idx + 1}_{beat.beat_id}")
        s_sec = beat.start_ms / 1000.0
        e_sec = beat.end_ms / 1000.0
        mood, kelvin = _lighting_for_emotion(beat.emotion)

        lines.append(f"    sequence {seq_name} [{s_sec:.1f}s .. {e_sec:.1f}s] from {ref_owner} {{")
        if manifest.mode == IngestMode.EDITORIAL_FACT_LOCK:
            if beat.anchor_image:
                img_name = _esc_str(Path(beat.anchor_image).name)
                lines.extend(
                    [
                        f'        anchor_image: "{img_name}" {{',
                        "            depth_parallax: true,",
                        "            camera: VirtualRig(lens: 35mm, move: SlowPushIn, ease: ease_out)",
                        "        },",
                    ]
                )
            else:
                lines.append("        camera: Macro_Scan(rig: Slider_Horizontal),")
            lines.append("        overlay_policy: Strict_Factual_Label,")
            lines.append(f'        lighting: Relight(mood: "{mood}", temp: {kelvin}K),')
            lines.append(f"        voiceover: narrate({manifest.source_id}.beats[{idx}], loudness: -14LUFS)")
        else:
            lines.append(f'        lighting: Relight(mood: "{mood}", temp: {kelvin}K),')
            audio_tag = "gamelan_pathet_sanga" if manifest.mode == IngestMode.WAYANG_MARATHON else "ambient_score"
            lines.append(f"        audio: [dialogue_clean(-14LUFS), {audio_tag}]")
            lines.extend(_shots_for_beat(beat))
        lines.append("    }")
        lines.append("")

    # 9. Export state snapshot if episodic
    if options.export_state_path:
        lines.append(f'    export state -> "{_esc_str(options.export_state_path)}"')

    lines.append("}")
    lines.append("")
    return "\n".join(lines)
