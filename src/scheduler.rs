use serde::{Deserialize, Serialize};

use crate::dbus::parse_noise_mode_str;
use crate::device::NoiseMode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRule {
    pub name: String,
    pub start_hour: u8,
    pub start_minute: u8,
    pub end_hour: u8,
    pub end_minute: u8,
    pub noise_mode: String,
}

pub fn default_schedule_rules() -> Vec<ScheduleRule> {
    vec![
        ScheduleRule {
            name: "Work Focus".into(),
            start_hour: 9,
            start_minute: 0,
            end_hour: 17,
            end_minute: 0,
            noise_mode: "adaptive".into(),
        },
        ScheduleRule {
            name: "Evening Ambient".into(),
            start_hour: 18,
            start_minute: 0,
            end_hour: 23,
            end_minute: 0,
            noise_mode: "transparency".into(),
        },
    ]
}

/// Returns the current local `(hour, minute)` using POSIX `localtime_r`.
pub fn current_local_hm() -> (u8, u8) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&now, &mut tm);
        (tm.tm_hour.clamp(0, 23) as u8, tm.tm_min.clamp(0, 59) as u8)
    }
}

pub fn rule_matches_time(rule: &ScheduleRule, hour: u8, minute: u8) -> bool {
    let cur = u16::from(hour) * 60 + u16::from(minute);
    let start = u16::from(rule.start_hour.min(23)) * 60 + u16::from(rule.start_minute.min(59));
    let end = u16::from(rule.end_hour.min(23)) * 60 + u16::from(rule.end_minute.min(59));
    if start == end {
        return false;
    }
    if start < end {
        cur >= start && cur < end
    } else {
        // Overnight window (e.g. 22:00 -> 07:00)
        cur >= start || cur < end
    }
}

/// Fires scheduled ANC mode changes once when entering a new matching window.
#[derive(Debug, Default)]
pub struct ScheduleEvaluator {
    last_rule_name: Option<String>,
}

impl ScheduleEvaluator {
    pub fn evaluate(
        &mut self,
        enabled: bool,
        rules: &[ScheduleRule],
        hour: u8,
        minute: u8,
    ) -> Option<(NoiseMode, String)> {
        if !enabled {
            self.last_rule_name = None;
            return None;
        }
        let matched = rules.iter().find(|r| rule_matches_time(r, hour, minute));
        match matched {
            Some(rule) => {
                if self.last_rule_name.as_deref() == Some(rule.name.as_str()) {
                    return None;
                }
                let mode = parse_noise_mode_str(&rule.noise_mode)?;
                self.last_rule_name = Some(rule.name.clone());
                Some((mode, rule.name.clone()))
            }
            None => {
                self.last_rule_name = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_daytime_and_overnight_windows() {
        let day = ScheduleRule {
            name: "Day".into(),
            start_hour: 9,
            start_minute: 0,
            end_hour: 17,
            end_minute: 0,
            noise_mode: "adaptive".into(),
        };
        assert!(rule_matches_time(&day, 9, 0));
        assert!(rule_matches_time(&day, 16, 59));
        assert!(!rule_matches_time(&day, 17, 0));

        let night = ScheduleRule {
            name: "Night".into(),
            start_hour: 22,
            start_minute: 30,
            end_hour: 7,
            end_minute: 0,
            noise_mode: "off".into(),
        };
        assert!(rule_matches_time(&night, 23, 0));
        assert!(rule_matches_time(&night, 6, 30));
        assert!(!rule_matches_time(&night, 12, 0));
    }

    #[test]
    fn evaluator_fires_once_per_window() {
        let rules = default_schedule_rules();
        let mut eval = ScheduleEvaluator::default();

        assert_eq!(
            eval.evaluate(true, &rules, 10, 0),
            Some((NoiseMode::AdaptiveAnc, "Work Focus".into()))
        );
        assert_eq!(eval.evaluate(true, &rules, 11, 0), None);
        assert_eq!(
            eval.evaluate(true, &rules, 19, 0),
            Some((NoiseMode::Transparency, "Evening Ambient".into()))
        );
        assert_eq!(eval.evaluate(false, &rules, 19, 0), None);
    }
}
