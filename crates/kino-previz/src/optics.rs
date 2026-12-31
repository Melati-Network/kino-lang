use serde::{Deserialize, Serialize};

/// Normalized 0.0..=1.0 bounding rectangle inside a viewport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Parse aspect ratio string like `"2.39:1"`, `"16:9"`, or `"9:16"` into `(width, height)`.
pub fn parse_aspect_ratio(raw: &str) -> (f64, f64) {
    let mut parts = raw.split(':');
    let w = parts
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|&v| v > 0.0)
        .unwrap_or(16.0);
    let h = parts
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|&v| v > 0.0)
        .unwrap_or(9.0);
    (w, h)
}

/// Compute horizontal and vertical FOV in degrees for a 36mm full-frame sensor width
/// adapted to the given aspect ratio.
pub fn compute_fov_deg(focal_mm: f64, aspect_ratio: f64) -> (f64, f64) {
    let f = focal_mm.max(8.0);
    let sensor_w = 36.0_f64;
    let sensor_h = (sensor_w / aspect_ratio.max(0.25)).min(36.0);
    let hfov = 2.0 * (sensor_w / (2.0 * f)).atan().to_degrees();
    let vfov = 2.0 * (sensor_h / (2.0 * f)).atan().to_degrees();
    (round2(hfov), round2(vfov))
}

/// Compute safe-zone rectangle (captions/UI-free region) tailored to target aspect ratio.
///
/// - Vertical mobile (`aspect < 0.8`, e.g. `9:16`): reserves top 12% status/header,
///   bottom 22% captions/description, right 16% social action rail.
/// - Cinema widescreen (`aspect >= 2.0`, e.g. `2.39:1`): standard 5% action-safe margin.
/// - Standard `16:9`: 6% title-safe margin.
pub fn compute_safe_zone(aspect_ratio: f64) -> NormRect {
    if aspect_ratio < 0.8 {
        NormRect {
            x: 0.06,
            y: 0.12,
            width: 0.78,
            height: 0.66,
        }
    } else if aspect_ratio >= 2.0 {
        NormRect {
            x: 0.05,
            y: 0.06,
            width: 0.90,
            height: 0.88,
        }
    } else {
        NormRect {
            x: 0.06,
            y: 0.06,
            width: 0.88,
            height: 0.88,
        }
    }
}

/// Compute crop box when reframing a master 16:9 canvas into a target aspect ratio.
pub fn compute_reframing_crop(target_aspect: f64, lead_room: f64) -> NormRect {
    let master = 16.0 / 9.0;
    if (target_aspect - master).abs() < 0.01 {
        return NormRect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
    }
    if target_aspect < master {
        // Vertical / narrower crop (e.g., 9:16 from 16:9)
        let width = (target_aspect / master).clamp(0.1, 1.0);
        let center_x = (0.5 + (lead_room.clamp(-0.3, 0.3) * 0.25)).clamp(width / 2.0, 1.0 - width / 2.0);
        NormRect {
            x: round4(center_x - width / 2.0),
            y: 0.0,
            width: round4(width),
            height: 1.0,
        }
    } else {
        // Wider anamorphic crop (e.g., 2.39:1 letterbox inside 16:9)
        let height = (master / target_aspect).clamp(0.1, 1.0);
        NormRect {
            x: 0.0,
            y: round4((1.0 - height) / 2.0),
            width: 1.0,
            height: round4(height),
        }
    }
}

/// Approximate correlated color temperature (Kelvin) to sRGB hex string (`#rrggbb`).
pub fn kelvin_to_hex(kelvin: f64) -> String {
    let temp = kelvin.clamp(1000.0, 20000.0) / 100.0;

    let r = if temp <= 66.0 {
        255.0
    } else {
        let x = temp - 60.0;
        (329.698727446 * x.powf(-0.1332047592)).clamp(0.0, 255.0)
    };

    let g = if temp <= 66.0 {
        (99.4708025861 * temp.ln() - 161.1195681661).clamp(0.0, 255.0)
    } else {
        let x = temp - 60.0;
        (288.1221695283 * x.powf(-0.0755148492)).clamp(0.0, 255.0)
    };

    let b = if temp >= 66.0 {
        255.0
    } else if temp <= 19.0 {
        0.0
    } else {
        let x = temp - 10.0;
        (138.5177312231 * x.ln() - 305.0447927307).clamp(0.0, 255.0)
    };

    format!("#{:02x}{:02x}{:02x}", r.round() as u8, g.round() as u8, b.round() as u8)
}

/// Extract numeric physical value matching a suffix from a formatted expression string.
pub fn extract_first_number_with_unit(text: &str, suffix: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let is_start = bytes[i].is_ascii_digit()
            || ((bytes[i] == b'-' || bytes[i] == b'+')
                && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()));
        if is_start {
            let start = i;
            if bytes[i] == b'-' || bytes[i] == b'+' {
                i += 1;
            }
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num_end = i;
            if text[num_end..].starts_with(suffix) {
                let after_idx = num_end + suffix.len();
                let boundary_ok = bytes
                    .get(after_idx)
                    .is_none_or(|b| !b.is_ascii_alphabetic());
                if boundary_ok {
                    if let Ok(v) = text[start..num_end].parse::<f64>() {
                        return Some(v);
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Extract `f/<num>` aperture from a formatted expression string.
pub fn extract_aperture(text: &str) -> Option<f64> {
    let idx = text.find("f/")?;
    let rest = &text[idx + 2..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

/// Extract known KINO rig/camera movement identifier from parameter text.
pub fn extract_rig_move(text: &str) -> String {
    let known = [
        "Crane_Slow",
        "Crane_Down",
        "Dolly_In",
        "Dolly_Out",
        "Shoulder_Sway",
        "SlowPushIn",
        "Slider_Horizontal",
        "Macro_Scan",
        "Orbit",
        "Handheld",
    ];
    for k in known {
        if text.contains(k) {
            return k.to_string();
        }
    }
    if text.contains("punch_in_on_beat: true") {
        return "Beat_PunchIn".to_string();
    }
    "Static_Tripod".to_string()
}

/// Extract `mood: ...` value from a formatted relight expression.
pub fn extract_mood(text: &str) -> Option<String> {
    let idx = text.find("mood:")?;
    let rest = text[idx + 5..].trim_start();
    let end = rest.find([',', ')']).unwrap_or(rest.len());
    let val = rest[..end].trim().trim_matches('"');
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}
