use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    pub name: String,
    /// Gain per band in dB (standard 5-band: 63 Hz, 250 Hz, 1 kHz, 4 kHz, 8 kHz).
    pub gains: Vec<f32>,
    #[serde(default)]
    pub builtin: bool,
}

/// Official Sennheiser Smart Control presets (verified in omarchy-momentum4/presets.json).
pub fn builtin_presets() -> Vec<EqPreset> {
    vec![
        EqPreset {
            name: "Neutral".into(),
            gains: vec![0.0, 0.0, 0.0, 0.0, 0.0],
            builtin: true,
        },
        EqPreset {
            name: "Rock".into(),
            gains: vec![0.0, 2.0, 2.5, 1.5, -2.0],
            builtin: true,
        },
        EqPreset {
            name: "Pop".into(),
            gains: vec![0.0, -2.5, 0.0, 2.5, 0.0],
            builtin: true,
        },
        EqPreset {
            name: "Dance".into(),
            gains: vec![3.5, 2.0, -1.5, 1.5, 3.0],
            builtin: true,
        },
        EqPreset {
            name: "Hip-Hop".into(),
            gains: vec![3.0, 1.5, -1.5, 0.0, -1.5],
            builtin: true,
        },
        EqPreset {
            name: "Classical".into(),
            gains: vec![-2.0, -1.5, 0.0, 3.5, 4.0],
            builtin: true,
        },
        EqPreset {
            name: "Movie".into(),
            gains: vec![0.0, 0.0, 2.0, 2.0, -2.0],
            builtin: true,
        },
        EqPreset {
            name: "Jazz".into(),
            gains: vec![-3.2, 0.0, 2.2, 2.2, 0.0],
            builtin: true,
        },
    ]
}

/// Resamples a preset curve (e.g. 5-band) to `target_bands` via linear interpolation
/// so presets work naturally on both 5-band (MOMENTUM 4) and 8-band (MOMENTUM 5) headsets.
pub fn resample_gains(gains: &[f32], target_bands: usize) -> Vec<f32> {
    if target_bands == 0 || gains.is_empty() {
        return vec![0.0; target_bands];
    }
    if gains.len() == target_bands {
        return gains.to_vec();
    }
    if target_bands == 1 {
        return vec![gains[0]];
    }
    let last_src = (gains.len() - 1) as f32;
    let last_dst = (target_bands - 1) as f32;
    (0..target_bands)
        .map(|i| {
            let pos = (i as f32 / last_dst) * last_src;
            let lo = pos.floor() as usize;
            let hi = (lo + 1).min(gains.len() - 1);
            let frac = pos - lo as f32;
            let val = gains[lo] * (1.0 - frac) + gains[hi] * frac;
            (val * 2.0).round() / 2.0 // snap to 0.5 dB steps
        })
        .collect()
}

/// Finds the preset whose gain curve matches `gains` within 0.06 dB per band.
pub fn match_preset<'a>(presets: &'a [EqPreset], gains: &[f32]) -> Option<&'a str> {
    if gains.is_empty() {
        return None;
    }
    presets.iter().find_map(|preset| {
        if preset.gains.is_empty() {
            return None;
        }
        let resampled = resample_gains(&preset.gains, gains.len());
        if resampled
            .iter()
            .zip(gains.iter())
            .all(|(a, b)| (a - b).abs() < 0.06)
        {
            Some(preset.name.as_str())
        } else {
            None
        }
    })
}

fn custom_presets_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("sennheiser-control").join("presets.json"))
}

pub fn load_all_presets() -> Vec<EqPreset> {
    let mut list = builtin_presets();
    if let Some(path) = custom_presets_path()
        && let Ok(text) = std::fs::read_to_string(path)
        && let Ok(custom) = serde_json::from_str::<Vec<EqPreset>>(&text)
    {
        for mut p in custom {
            p.name = p.name.trim().to_string();
            if p.name.is_empty() || p.gains.is_empty() || !p.gains.iter().all(|g| g.is_finite()) {
                continue;
            }
            for g in &mut p.gains {
                *g = g.clamp(-6.0, 6.0);
            }
            p.builtin = false;
            if !list.iter().any(|b| b.name.eq_ignore_ascii_case(&p.name)) {
                list.push(p);
            }
        }
    }
    list
}

pub fn save_custom_presets(presets: &[EqPreset]) -> std::io::Result<()> {
    let Some(path) = custom_presets_path() else {
        return Ok(());
    };
    let custom: Vec<&EqPreset> = presets.iter().filter(|p| !p.builtin).collect();
    let json = serde_json::to_string_pretty(&custom)?;
    crate::settings::write_file_atomic(&path, &json)
}

/// Serializes presets to pretty JSON for sharing/backup.
pub fn export_presets_json(
    presets: &[EqPreset],
    include_builtin: bool,
) -> Result<String, serde_json::Error> {
    let subset: Vec<&EqPreset> = presets
        .iter()
        .filter(|p| include_builtin || !p.builtin)
        .collect();
    serde_json::to_string_pretty(&subset)
}

/// Imports presets from a JSON array into `existing`, skipping duplicate names (case-insensitive).
/// Returns the number of newly added presets.
pub fn import_presets_json(existing: &mut Vec<EqPreset>, json: &str) -> Result<usize, String> {
    let incoming: Vec<EqPreset> =
        serde_json::from_str(json).map_err(|e| format!("invalid presets JSON: {e}"))?;
    let mut added = 0usize;
    for mut preset in incoming {
        preset.name = preset.name.trim().to_string();
        if preset.name.is_empty()
            || preset.gains.is_empty()
            || !preset.gains.iter().all(|g| g.is_finite())
        {
            continue;
        }
        for g in &mut preset.gains {
            *g = g.clamp(-6.0, 6.0);
        }
        preset.builtin = false;
        if !existing
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&preset.name))
        {
            existing.push(preset);
            added += 1;
        }
    }
    Ok(added)
}

/// Removes a custom EQ preset matching `name` (case-insensitively).
/// Refuses to remove built-in presets and returns the canonical deleted preset name.
pub fn delete_custom_preset(presets: &mut Vec<EqPreset>, name: &str) -> Result<String, String> {
    let needle = name.trim();
    if needle.is_empty() {
        return Err("preset name cannot be empty".into());
    }
    let Some(idx) = presets
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(needle))
    else {
        return Err(format!(
            "preset '{needle}' not found (run 'sennheiser-control eq list')"
        ));
    };
    if presets[idx].builtin {
        return Err(format!(
            "cannot delete built-in preset '{}'",
            presets[idx].name
        ));
    }
    Ok(presets.remove(idx).name)
}

/// Inserts or (when `overwrite` is true) updates a custom EQ preset using `gains`.
/// Refuses to overwrite built-in presets or accept empty/non-finite gain curves.
pub fn upsert_custom_preset(
    presets: &mut Vec<EqPreset>,
    name: &str,
    gains: &[f32],
    overwrite: bool,
) -> Result<EqPreset, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("preset name cannot be empty".into());
    }
    if gains.is_empty() || !gains.iter().all(|g| g.is_finite()) {
        return Err("active EQ curve is empty or invalid".into());
    }
    let normalized_gains: Vec<f32> = gains
        .iter()
        .map(|g| ((g * 2.0).round() / 2.0).clamp(-6.0, 6.0))
        .collect();

    if let Some(existing) = presets
        .iter_mut()
        .find(|p| p.name.eq_ignore_ascii_case(clean_name))
    {
        if existing.builtin {
            return Err(format!(
                "cannot overwrite built-in preset '{}'",
                existing.name
            ));
        }
        if !overwrite {
            return Err(format!(
                "preset '{}' already exists (pass --force to overwrite)",
                existing.name
            ));
        }
        existing.gains = normalized_gains;
        return Ok(existing.clone());
    }

    let created = EqPreset {
        name: clean_name.to_string(),
        gains: normalized_gains,
        builtin: false,
    };
    presets.push(created.clone());
    Ok(created)
}

fn target_band_centers_hz(target_bands: usize) -> Vec<f32> {
    match target_bands {
        5 => vec![63.0, 250.0, 1000.0, 4000.0, 8000.0],
        8 => vec![63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0],
        n if n <= 1 => vec![1000.0; n],
        n => {
            let lo = 63.0_f32.ln();
            let hi = 8000.0_f32.ln();
            (0..n)
                .map(|i| (lo + (hi - lo) * (i as f32 / (n - 1) as f32)).exp())
                .collect()
        }
    }
}

/// Parses an AutoEq `GraphicEQ:` text profile and log-interpolates it into `target_bands`
/// clamped to `[-6.0, 6.0]` dB with `0.5` dB rounding.
pub fn parse_autoeq_graphic_eq(
    name: &str,
    content: &str,
    target_bands: usize,
) -> Result<EqPreset, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("preset name cannot be empty".into());
    }
    let line = content
        .lines()
        .find_map(|l| {
            let trimmed = l.trim();
            if trimmed.len() >= 10 && trimmed[..10].eq_ignore_ascii_case("graphiceq:") {
                Some(&trimmed[10..])
            } else {
                None
            }
        })
        .ok_or_else(|| "no 'GraphicEQ:' line found in AutoEq file".to_string())?;

    let mut points: Vec<(f32, f32)> = Vec::new();
    for pair in line.split(';') {
        let mut parts = pair.split_whitespace();
        let (Some(f_str), Some(g_str)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(freq), Ok(gain)) = (f_str.parse::<f32>(), g_str.parse::<f32>())
            && freq.is_finite()
            && freq > 0.0
            && gain.is_finite()
        {
            points.push((freq, gain));
        }
    }

    if points.is_empty() {
        return Err("AutoEq GraphicEQ line contains no valid frequency/gain pairs".into());
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));

    let centers = target_band_centers_hz(target_bands);
    let gains = centers
        .into_iter()
        .map(|target_hz| {
            let val = if target_hz <= points[0].0 {
                points[0].1
            } else if target_hz >= points[points.len() - 1].0 {
                points[points.len() - 1].1
            } else {
                let mut interpolated = points[0].1;
                for w in points.windows(2) {
                    let (f0, g0) = w[0];
                    let (f1, g1) = w[1];
                    if target_hz >= f0 && target_hz <= f1 {
                        let t = (target_hz.ln() - f0.ln()) / (f1.ln() - f0.ln()).max(f32::EPSILON);
                        interpolated = g0 + t * (g1 - g0);
                        break;
                    }
                }
                interpolated
            };
            ((val * 2.0).round() / 2.0).clamp(-6.0, 6.0)
        })
        .collect();

    Ok(EqPreset {
        name: clean_name.to_string(),
        gains,
        builtin: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_and_import_presets_roundtrip() {
        let presets = vec![
            EqPreset {
                name: "Neutral".into(),
                gains: vec![0.0; 5],
                builtin: true,
            },
            EqPreset {
                name: "Late Night".into(),
                gains: vec![1.5, 0.5, 0.0, -0.5, -1.0],
                builtin: false,
            },
        ];

        let json = export_presets_json(&presets, false).unwrap();
        let mut target = builtin_presets();
        let added = import_presets_json(&mut target, &json).unwrap();
        assert_eq!(added, 1);
        assert!(target.iter().any(|p| p.name == "Late Night" && !p.builtin));

        // Importing again skips duplicates
        let added_again = import_presets_json(&mut target, &json).unwrap();
        assert_eq!(added_again, 0);
    }

    #[test]
    fn parses_autoeq_graphic_eq_profile() {
        let sample = "GraphicEQ: 63 2.0; 250 1.0; 1000 0.0; 4000 -1.5; 8000 -2.0; 16000 -1.0\n";
        let preset = parse_autoeq_graphic_eq("Harman", sample, 5).unwrap();
        assert_eq!(preset.name, "Harman");
        assert!(!preset.builtin);
        assert_eq!(preset.gains, vec![2.0, 1.0, 0.0, -1.5, -2.0]);

        let mixed_case = "GRAPHICEQ: inf 9.0; 63 NaN; 63 12.0; 8000 -12.0\n";
        let clamped = parse_autoeq_graphic_eq("  Boost  ", mixed_case, 5).unwrap();
        assert_eq!(clamped.name, "Boost");
        assert_eq!(clamped.gains[0], 6.0);
        assert_eq!(clamped.gains[4], -6.0);
        assert!(parse_autoeq_graphic_eq("   ", sample, 5).is_err());
    }

    #[test]
    fn import_presets_clamps_out_of_range_gains() {
        let mut target = builtin_presets();
        let json = r#"[{"name":"Extreme","gains":[15.0,-10.0,0.0,3.0,-2.0]}]"#;
        assert_eq!(import_presets_json(&mut target, json).unwrap(), 1);
        let imported = target.iter().find(|p| p.name == "Extreme").unwrap();
        assert_eq!(imported.gains, vec![6.0, -6.0, 0.0, 3.0, -2.0]);
    }

    #[test]
    fn delete_custom_preset_protects_builtins_and_removes_custom() {
        let mut presets = builtin_presets();
        presets.push(EqPreset {
            name: "Late Night".into(),
            gains: vec![1.0, 0.5, 0.0, -0.5, -1.0],
            builtin: false,
        });

        assert!(delete_custom_preset(&mut presets, "Neutral").is_err());
        assert!(delete_custom_preset(&mut presets, "Missing").is_err());
        assert!(delete_custom_preset(&mut presets, "   ").is_err());
        assert_eq!(
            delete_custom_preset(&mut presets, "late night").unwrap(),
            "Late Night"
        );
        assert!(!presets.iter().any(|p| p.name == "Late Night"));
    }

    #[test]
    fn match_preset_ignores_empty_gains_and_empty_presets() {
        let mut presets = vec![EqPreset {
            name: "Broken".into(),
            gains: vec![],
            builtin: false,
        }];
        presets.extend(builtin_presets());

        assert_eq!(match_preset(&presets, &[]), None);
        assert_eq!(
            match_preset(&presets, &[0.0, 0.0, 0.0, 0.0, 0.0]),
            Some("Neutral")
        );
    }

    #[test]
    fn upsert_custom_preset_saves_overwrites_and_protects_builtins() {
        let mut presets = builtin_presets();

        assert!(upsert_custom_preset(&mut presets, "   ", &[0.0; 5], false).is_err());
        assert!(upsert_custom_preset(&mut presets, "Empty", &[], false).is_err());
        assert!(upsert_custom_preset(&mut presets, "Bad", &[f32::NAN; 5], false).is_err());
        assert!(upsert_custom_preset(&mut presets, "Neutral", &[1.0; 5], true).is_err());

        let created = upsert_custom_preset(
            &mut presets,
            "  Late Night  ",
            &[8.0, 1.2, 0.0, -0.8, -9.0],
            false,
        )
        .unwrap();
        assert_eq!(created.name, "Late Night");
        assert!(!created.builtin);
        assert_eq!(created.gains, vec![6.0, 1.0, 0.0, -1.0, -6.0]);

        assert!(upsert_custom_preset(&mut presets, "late night", &[0.0; 5], false).is_err());
        let updated =
            upsert_custom_preset(&mut presets, "late night", &[0.5, 0.5, 0.0, -0.5, -1.0], true)
                .unwrap();
        assert_eq!(updated.name, "Late Night");
        assert_eq!(updated.gains, vec![0.5, 0.5, 0.0, -0.5, -1.0]);
    }
}
