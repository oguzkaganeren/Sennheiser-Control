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
    /// Optional weekday filter using POSIX `tm_wday` (0 = Sunday .. 6 = Saturday). Empty = every day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u8>,
    /// Optional EQ preset applied when entering this window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_preset: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleMatch {
    pub noise_mode: NoiseMode,
    pub eq_preset: Option<String>,
    pub rule_name: String,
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
            days: Vec::new(),
            eq_preset: None,
        },
        ScheduleRule {
            name: "Evening Ambient".into(),
            start_hour: 18,
            start_minute: 0,
            end_hour: 23,
            end_minute: 0,
            noise_mode: "transparency".into(),
            days: Vec::new(),
            eq_preset: None,
        },
    ]
}

/// Returns the current local `(weekday, hour, minute)` using POSIX `localtime_r` (`weekday`: 0=Sun..6=Sat).
pub fn current_local_day_hm() -> (u8, u8, u8) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&now, &mut tm);
        (
            tm.tm_wday.clamp(0, 6) as u8,
            tm.tm_hour.clamp(0, 23) as u8,
            tm.tm_min.clamp(0, 59) as u8,
        )
    }
}

pub fn rule_matches_schedule(rule: &ScheduleRule, weekday: u8, hour: u8, minute: u8) -> bool {
    if !rule_matches_time(rule, hour, minute) {
        return false;
    }
    if rule.days.is_empty() {
        return true;
    }
    let cur = u16::from(hour) * 60 + u16::from(minute);
    let start = u16::from(rule.start_hour.min(23)) * 60 + u16::from(rule.start_minute.min(59));
    let end = u16::from(rule.end_hour.min(23)) * 60 + u16::from(rule.end_minute.min(59));
    let effective_day = if start > end && cur < end {
        (weekday + 6) % 7
    } else {
        weekday
    };
    rule.days.contains(&effective_day)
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
    pub fn evaluate_at(
        &mut self,
        enabled: bool,
        rules: &[ScheduleRule],
        weekday: u8,
        hour: u8,
        minute: u8,
    ) -> Option<ScheduleMatch> {
        if !enabled {
            self.last_rule_name = None;
            return None;
        }
        let matched = rules.iter().find_map(|r| {
            if !rule_matches_schedule(r, weekday, hour, minute) {
                return None;
            }
            let mode = parse_noise_mode_str(&r.noise_mode)?;
            Some((r, mode))
        });
        match matched {
            Some((rule, mode)) => {
                if self.last_rule_name.as_deref() == Some(rule.name.as_str()) {
                    return None;
                }
                self.last_rule_name = Some(rule.name.clone());
                let eq_preset = rule
                    .eq_preset
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                Some(ScheduleMatch {
                    noise_mode: mode,
                    eq_preset,
                    rule_name: rule.name.clone(),
                })
            }
            None => {
                self.last_rule_name = None;
                None
            }
        }
    }

    #[cfg(test)]
    pub fn evaluate(
        &mut self,
        enabled: bool,
        rules: &[ScheduleRule],
        hour: u8,
        minute: u8,
    ) -> Option<(NoiseMode, String)> {
        self.evaluate_at(enabled, rules, 1, hour, minute)
            .map(|m| (m.noise_mode, m.rule_name))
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
            days: Vec::new(),
            eq_preset: None,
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
            days: Vec::new(),
            eq_preset: None,
        };
        assert!(rule_matches_time(&night, 23, 0));
        assert!(rule_matches_time(&night, 6, 30));
        assert!(!rule_matches_time(&night, 12, 0));
    }

    #[test]
    fn filters_by_weekday_and_returns_eq_preset() {
        let rules = vec![ScheduleRule {
            name: "Weekday Focus".into(),
            start_hour: 9,
            start_minute: 0,
            end_hour: 17,
            end_minute: 0,
            noise_mode: "adaptive".into(),
            days: vec![1, 2, 3, 4, 5],
            eq_preset: Some("Podcast".into()),
        }];
        let mut eval = ScheduleEvaluator::default();

        // Sunday (0) should not match.
        assert_eq!(eval.evaluate_at(true, &rules, 0, 10, 0), None);
        // Monday (1) matches with EQ preset.
        assert_eq!(
            eval.evaluate_at(true, &rules, 1, 10, 0),
            Some(ScheduleMatch {
                noise_mode: NoiseMode::AdaptiveAnc,
                eq_preset: Some("Podcast".into()),
                rule_name: "Weekday Focus".into(),
            })
        );
    }

    #[test]
    fn overnight_weekday_rule_uses_previous_day_after_midnight() {
        // Mon-Fri (1..=5) overnight 22:00 -> 07:00
        let rule = ScheduleRule {
            name: "Weeknight".into(),
            start_hour: 22,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
            noise_mode: "off".into(),
            days: vec![1, 2, 3, 4, 5],
            eq_preset: None,
        };
        // Friday 23:00 -> matches (Friday is in days)
        assert!(rule_matches_schedule(&rule, 5, 23, 0));
        // Saturday 02:00 -> still Friday's overnight window -> matches
        assert!(rule_matches_schedule(&rule, 6, 2, 0));
        // Monday 02:00 -> Sunday's overnight window (Sunday=0 not in days) -> does NOT match
        assert!(!rule_matches_schedule(&rule, 1, 2, 0));
        // Tuesday 02:00 -> Monday's overnight window -> matches
        assert!(rule_matches_schedule(&rule, 2, 2, 0));
    }

    #[test]
    fn skips_invalid_noise_mode_rule_and_matches_next_valid_rule() {
        let rules = vec![
            ScheduleRule {
                name: "Broken".into(),
                start_hour: 9,
                start_minute: 0,
                end_hour: 17,
                end_minute: 0,
                noise_mode: "typo-mode".into(),
                days: Vec::new(),
                eq_preset: None,
            },
            ScheduleRule {
                name: "Fallback".into(),
                start_hour: 9,
                start_minute: 0,
                end_hour: 17,
                end_minute: 0,
                noise_mode: "transparency".into(),
                days: Vec::new(),
                eq_preset: None,
            },
        ];
        let mut eval = ScheduleEvaluator::default();
        assert_eq!(
            eval.evaluate_at(true, &rules, 1, 10, 0),
            Some(ScheduleMatch {
                noise_mode: NoiseMode::Transparency,
                eq_preset: None,
                rule_name: "Fallback".into(),
            })
        );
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
