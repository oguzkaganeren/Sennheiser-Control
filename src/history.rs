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
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<BatterySample>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_history(samples: &[BatterySample]) -> std::io::Result<()> {
    let Some(path) = history_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(samples)?;
    std::fs::write(path, json)
}

/// Records a battery sample only when battery or charging state changed compared to the last entry.
pub fn record_sample(model: &str, battery: u8, charging: bool) {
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

    let min_battery = samples.iter().map(|s| s.battery).min();
    let max_battery = samples.iter().map(|s| s.battery).max();
    let latest = samples.last().unwrap();

    // Estimate discharge rate from the most recent continuous non-charging window.
    let mut drain_pct_per_hour = None;
    let mut estimated_hours_left = None;
    if !latest.charging {
        let mut start = latest;
        for s in samples.iter().rev().skip(1) {
            if s.charging || s.model != latest.model || s.battery < start.battery {
                break;
            }
            start = s;
        }
        let dt_secs = latest.timestamp_secs.saturating_sub(start.timestamp_secs);
        let d_pct = start.battery.saturating_sub(latest.battery);
        if dt_secs >= 300 && d_pct > 0 {
            let rate = f32::from(d_pct) / (dt_secs as f32 / 3600.0);
            drain_pct_per_hour = Some((rate * 10.0).round() / 10.0);
            if rate > 0.1 {
                let hrs = f32::from(latest.battery) / rate;
                estimated_hours_left = Some((hrs * 10.0).round() / 10.0);
            }
        }
    }

    BatteryStats {
        sample_count: samples.len(),
        latest_battery: Some(latest.battery),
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
}
