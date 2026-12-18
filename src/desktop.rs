use std::process::Command;

use crate::device::HeadsetState;
use crate::protocol::commands::BluetoothCodec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyUrgency {
    Low,
    Normal,
    Critical,
}

impl NotifyUrgency {
    fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::Critical => "critical",
        }
    }
}

/// Sends a best-effort Linux desktop notification via `notify-send`.
/// Fails silently if `notify-send` is unavailable.
pub fn send_notification(title: &str, body: &str, urgency: NotifyUrgency) {
    let _ = Command::new("notify-send")
        .arg("--app-name=Sennheiser Control")
        .arg("--urgency")
        .arg(urgency.as_str())
        .arg(title)
        .arg(body)
        .spawn();
}

/// Tracks meaningful headset state transitions so notifications fire only once per event.
#[derive(Debug, Default)]
pub struct DesktopNotifier {
    enabled: bool,
    last_codec: Option<BluetoothCodec>,
    notified_low_20: bool,
    notified_low_10: bool,
    notified_full: bool,
}

impl DesktopNotifier {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Default::default()
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Evaluates a new state snapshot and returns any notification events to emit.
    pub fn evaluate(&mut self, state: &HeadsetState) -> Vec<(String, String, NotifyUrgency)> {
        let mut events = Vec::new();
        if !state.connected || state.simulated {
            return events;
        }

        let name = state.model.display_name();

        if let Some(level) = state.battery {
            if level > 25 {
                self.notified_low_20 = false;
                self.notified_low_10 = false;
            }
            if level < 98 {
                self.notified_full = false;
            }

            if !state.charging && level <= 10 && !self.notified_low_10 {
                self.notified_low_10 = true;
                self.notified_low_20 = true;
                events.push((
                    format!("{name} — Critical Battery"),
                    format!("Battery is at {level}%. Please charge soon."),
                    NotifyUrgency::Critical,
                ));
            } else if !state.charging && level <= 20 && !self.notified_low_20 {
                self.notified_low_20 = true;
                events.push((
                    format!("{name} — Low Battery"),
                    format!("Battery is at {level}%."),
                    NotifyUrgency::Normal,
                ));
            } else if state.charging && level >= 100 && !self.notified_full {
                self.notified_full = true;
                events.push((
                    format!("{name} — Fully Charged"),
                    "Battery reached 100%.".to_string(),
                    NotifyUrgency::Low,
                ));
            }
        }

        if let Some(prev) = self.last_codec
            && prev != state.codec
            && state.codec != BluetoothCodec::None
        {
            events.push((
                format!("{name} — Codec Changed"),
                format!("{} → {}", prev.label(), state.codec.label()),
                NotifyUrgency::Low,
            ));
        }
        self.last_codec = Some(state.codec);

        events
    }

    /// Evaluates state and dispatches desktop notifications when enabled.
    pub fn process(&mut self, state: &HeadsetState) {
        let events = self.evaluate(state);
        if !self.enabled {
            return;
        }
        for (title, body, urgency) in events {
            send_notification(&title, &body, urgency);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state(battery: u8, charging: bool, codec: BluetoothCodec) -> HeadsetState {
        let mut s = HeadsetState::disconnected();
        s.connected = true;
        s.simulated = false;
        s.battery = Some(battery);
        s.charging = charging;
        s.codec = codec;
        s
    }

    #[test]
    fn emits_low_battery_and_codec_change_once() {
        let mut notifier = DesktopNotifier::new(false);

        let e1 = notifier.evaluate(&sample_state(80, false, BluetoothCodec::Aac));
        assert!(e1.is_empty());

        let e2 = notifier.evaluate(&sample_state(19, false, BluetoothCodec::Aac));
        assert_eq!(e2.len(), 1);
        assert!(e2[0].0.contains("Low Battery"));

        // Same low level does not re-notify
        let e3 = notifier.evaluate(&sample_state(18, false, BluetoothCodec::Aac));
        assert!(e3.is_empty());

        // Codec transition notifies
        let e4 = notifier.evaluate(&sample_state(18, false, BluetoothCodec::AptXAdaptive));
        assert_eq!(e4.len(), 1);
        assert!(e4[0].0.contains("Codec Changed"));

        // Critical level notifies
        let e5 = notifier.evaluate(&sample_state(9, false, BluetoothCodec::AptXAdaptive));
        assert_eq!(e5.len(), 1);
        assert_eq!(e5[0].2, NotifyUrgency::Critical);
    }

    #[test]
    fn ignores_simulated_headsets() {
        let mut notifier = DesktopNotifier::new(false);
        let mut s = sample_state(5, false, BluetoothCodec::Sbc);
        s.simulated = true;
        assert!(notifier.evaluate(&s).is_empty());
    }
}
