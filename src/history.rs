use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const MAX_HISTORY_ENTRIES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatterySample {
    pub timestamp_secs: u64,
    pub model: String,
    pub battery: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BatteryStats {
    pub sample_count: usize,
    pub latest_battery: Option<u8>,
    pub min_battery: Option<u8>,
    pub max_battery: Option<u8>,
    pub drain_pct_per_hour: Option<f32>,
    pub estimated_hours_left: Option<f32>,
}

fn history_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("sennheiser-control").join("battery_history.json"))
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn load_history() -> Vec<BatterySample> {
    let Some(path) = history_path() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    match serde_json::from_str::<Vec<BatterySample>>(&text) {
        Ok(samples) => samples,
        Err(err) => {
            tracing::warn!("Failed to parse battery history at {}: {err}", path.display());
            Vec::new()
        }
    }
}

pub fn save_history(samples: &[BatterySample]) -> std::io::Result<()> {
    let Some(path) = history_path() else {
        return Ok(());
    };
    let json = serde_json::to_string_pretty(samples)?;
    crate::settings::write_file_atomic(&path, &json)
}

/// Formats battery history samples as CSV (`timestamp_secs,model,battery,charging`).
pub fn export_csv(samples: &[BatterySample]) -> String {
    let mut out = String::from("timestamp_secs,model,battery,charging\n");
    for s in samples {
        let model = s.model.replace('"', "\"\"");
        if model.contains(',') || model.contains('"') || model.contains('\n') || model.contains('\r')
        {
            out.push_str(&format!(
                "{},\"{}\",{},{}\n",
                s.timestamp_secs, model, s.battery, s.charging
            ));
        } else {
            out.push_str(&format!(
                "{},{},{},{}\n",
                s.timestamp_secs, model, s.battery, s.charging
            ));
        }
    }
    out
}

/// Records a battery sample only when battery or charging state changed compared to the last entry.
pub fn record_sample(model: &str, battery: u8, charging: bool) {
    let battery = battery.min(100);
    let mut history = load_history();
    if let Some(last) = history.last()
        && last.model == model
        && last.battery == battery
        && last.charging == charging
    {
        return;
    }
    history.push(BatterySample {
        timestamp_secs: now_unix_secs(),
        model: model.to_string(),
        battery,
        charging,
    });
    if history.len() > MAX_HISTORY_ENTRIES {
        let overflow = history.len() - MAX_HISTORY_ENTRIES;
        history.drain(0..overflow);
    }
    let _ = save_history(&history);
}

/// Computes summary stats and simple discharge rate from historical samples.
pub fn compute_stats(samples: &[BatterySample]) -> BatteryStats {
    if samples.is_empty() {
        return BatteryStats {
            sample_count: 0,
            latest_battery: None,
            min_battery: None,
            max_battery: None,
            drain_pct_per_hour: None,
            estimated_hours_left: None,
        };
    }

    let min_battery = samples.iter().map(|s| s.battery.min(100)).min();
    let max_battery = samples.iter().map(|s| s.battery.min(100)).max();
    let latest = samples.last().unwrap();
    let latest_battery = latest.battery.min(100);

    // Estimate discharge rate from the most recent continuous non-charging window.
    let mut drain_pct_per_hour = None;
    let mut estimated_hours_left = None;
    if !latest.charging {
        let mut start = latest;
        for s in samples.iter().rev().skip(1) {
            if s.charging
                || s.model != latest.model
                || s.timestamp_secs > start.timestamp_secs
                || s.battery.min(100) < start.battery.min(100)
            {
                break;
            }
            start = s;
        }
        let dt_secs = latest.timestamp_secs.saturating_sub(start.timestamp_secs);
        let d_pct = start.battery.min(100).saturating_sub(latest_battery);
        if dt_secs >= 300 && d_pct > 0 {
            let rate = f32::from(d_pct) / (dt_secs as f32 / 3600.0);
            drain_pct_per_hour = Some((rate * 10.0).round() / 10.0);
            if rate > 0.1 {
                let hrs = f32::from(latest_battery) / rate;
                estimated_hours_left = Some((hrs * 10.0).round() / 10.0);
            }
        }
    }

    BatteryStats {
        sample_count: samples.len(),
        latest_battery: Some(latest_battery),
        min_battery,
        max_battery,
        drain_pct_per_hour,
        estimated_hours_left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_drain_rate_and_eta() {
        let samples = vec![
            BatterySample {
                timestamp_secs: 0,
                model: "MOMENTUM 5".into(),
                battery: 90,
                charging: false,
            },
            BatterySample {
                timestamp_secs: 3600,
                model: "MOMENTUM 5".into(),
                battery: 85,
                charging: false,
            },
            BatterySample {
                timestamp_secs: 7200,
                model: "MOMENTUM 5".into(),
                battery: 80,
                charging: false,
            },
        ];

        let stats = compute_stats(&samples);
        assert_eq!(stats.sample_count, 3);
        assert_eq!(stats.min_battery, Some(80));
        assert_eq!(stats.max_battery, Some(90));
        assert_eq!(stats.drain_pct_per_hour, Some(5.0));
        assert_eq!(stats.estimated_hours_left, Some(16.0));
    }

    #[test]
    fn exports_csv_with_escaping() {
        let samples = vec![
            BatterySample {
                timestamp_secs: 100,
                model: "MOMENTUM 5".into(),
                battery: 90,
                charging: false,
            },
            BatterySample {
                timestamp_secs: 200,
                model: "Sennheiser, \"Pro\"".into(),
                battery: 85,
                charging: true,
            },
        ];
        let csv = export_csv(&samples);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "timestamp_secs,model,battery,charging");
        assert_eq!(lines[1], "100,MOMENTUM 5,90,false");
        assert_eq!(lines[2], "200,\"Sennheiser, \"\"Pro\"\"\",85,true");

        let cr_csv = export_csv(&[BatterySample {
            timestamp_secs: 300,
            model: "M5\rRev2".into(),
            battery: 70,
            charging: false,
        }]);
        assert!(cr_csv.contains("300,\"M5\rRev2\",70,false\n"));
    }

    #[test]
    fn compute_stats_handles_empty_and_charging_samples() {
        let empty = compute_stats(&[]);
        assert_eq!(empty.sample_count, 0);
        assert_eq!(empty.latest_battery, None);
        assert_eq!(empty.drain_pct_per_hour, None);

        let charging = compute_stats(&[
            BatterySample {
                timestamp_secs: 0,
                model: "MOMENTUM 5".into(),
                battery: 50,
                charging: true,
            },
            BatterySample {
                timestamp_secs: 1800,
                model: "MOMENTUM 5".into(),
                battery: 75,
                charging: true,
            },
        ]);
        assert_eq!(charging.latest_battery, Some(75));
        assert_eq!(charging.drain_pct_per_hour, None);
        assert_eq!(charging.estimated_hours_left, None);
    }

    #[test]
    fn compute_stats_stops_at_non_monotonic_timestamps_and_clamps_battery() {
        let samples = vec![
            BatterySample {
                timestamp_secs: 9000,
                model: "MOMENTUM 5".into(),
                battery: 120,
                charging: false,
            },
            BatterySample {
                timestamp_secs: 3600,
                model: "MOMENTUM 5".into(),
                battery: 90,
                charging: false,
            },
            BatterySample {
                timestamp_secs: 7200,
                model: "MOMENTUM 5".into(),
                battery: 80,
                charging: false,
            },
        ];
        let stats = compute_stats(&samples);
        assert_eq!(stats.max_battery, Some(100));
        assert_eq!(stats.drain_pct_per_hour, Some(10.0));
        assert_eq!(stats.estimated_hours_left, Some(8.0));
    }
}
