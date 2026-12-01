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
    presets.iter().find_map(|preset| {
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
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let custom: Vec<&EqPreset> = presets.iter().filter(|p| !p.builtin).collect();
    let json = serde_json::to_string_pretty(&custom)?;
    std::fs::write(path, json)
}
