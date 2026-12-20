use std::sync::mpsc;

use ksni::blocking::{Handle, TrayMethods as _};

use crate::dbus::ExternalCommand;
use crate::device::{HeadsetState, NoiseMode};

#[derive(Debug, Clone)]
pub struct TrayState {
    pub model: String,
    pub battery: Option<u8>,
    pub charging: bool,
    pub codec: String,
    pub noise_mode: NoiseMode,
    pub eq_preset: Option<String>,
    pub presets: Vec<String>,
    pub bass_boost: bool,
    pub spatial_audio_supported: bool,
    pub immersive_audio: bool,
    pub connected: bool,
    pub simulated: bool,
    /// Pending output switch suggestion: `(sink_id, sink_name, device_name)`.
    pub output_switch_target: Option<(u32, String, String)>,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            model: "Sennheiser Control".into(),
            battery: None,
            charging: false,
            codec: "—".into(),
            noise_mode: NoiseMode::Off,
            eq_preset: None,
            presets: Vec::new(),
            bass_boost: false,
            spatial_audio_supported: false,
            immersive_audio: false,
            connected: false,
            simulated: false,
            output_switch_target: None,
        }
    }
}

impl TrayState {
    pub fn from_headset(
        state: &HeadsetState,
        matched_preset: Option<&str>,
        presets: Vec<String>,
        output_switch_target: Option<(u32, String, String)>,
    ) -> Self {
        Self {
            model: state.model.display_name().to_string(),
            battery: state.battery,
            charging: state.charging,
            codec: state.codec.label().to_string(),
            noise_mode: state.active_noise_mode(),
            eq_preset: matched_preset.map(ToOwned::to_owned),
            presets,
            bass_boost: state.bass_boost,
            spatial_audio_supported: state.capabilities.spatial_audio,
            immersive_audio: state.immersive_audio,
            connected: state.connected,
            simulated: state.simulated,
            output_switch_target,
        }
    }
}

struct SennheiserTray {
    state: TrayState,
    tx: mpsc::Sender<ExternalCommand>,
}

fn noise_mode_index(mode: NoiseMode) -> usize {
    match mode {
        NoiseMode::AdaptiveAnc => 0,
        NoiseMode::CustomAnc => 1,
        NoiseMode::Transparency => 2,
        NoiseMode::Off => 3,
    }
}

fn index_to_noise_mode(idx: usize) -> NoiseMode {
    match idx {
        0 => NoiseMode::AdaptiveAnc,
        1 => NoiseMode::CustomAnc,
        2 => NoiseMode::Transparency,
        _ => NoiseMode::Off,
    }
}

impl ksni::Tray for SennheiserTray {
    fn id(&self) -> String {
        "sennheiser-control".into()
    }

    fn icon_name(&self) -> String {
        if !self.state.connected {
            "bluetooth-disabled".into()
        } else if self.state.charging {
            "battery-good-charging".into()
        } else if matches!(self.state.battery, Some(b) if b <= 20) {
            "battery-low".into()
        } else {
            "audio-headphones".into()
        }
    }

    fn title(&self) -> String {
        match self.state.battery {
            Some(pct) if self.state.charging => format!("{} ({pct}% ⚡)", self.state.model),
            Some(pct) => format!("{} ({pct}%)", self.state.model),
            None => self.state.model.clone(),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(ExternalCommand::ShowWindow);
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let bat = self
            .state
            .battery
            .map(|b| {
                if self.state.charging {
                    format!("{b}% (charging)")
                } else {
                    format!("{b}%")
                }
            })
            .unwrap_or_else(|| "—".into());
        let sim = if self.state.simulated { " [Simulator]" } else { "" };
        ksni::ToolTip {
            title: format!("{}{}", self.state.model, sim),
            description: format!(
                "Battery: {} · {} · {}\nEQ: {}",
                bat,
                self.state.codec,
                self.state.noise_mode.label(),
                self.state.eq_preset.as_deref().unwrap_or("Custom")
            ),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;

        let bat_text = self
            .state
            .battery
            .map(|b| {
                if self.state.charging {
                    format!("{b}% ⚡")
                } else {
                    format!("{b}%")
                }
            })
            .unwrap_or_else(|| "—".into());
        let header = format!(
            "{} · {} · {}",
            self.state.model, bat_text, self.state.codec
        );

        let eq_items: Vec<MenuItem<Self>> = self
            .state
            .presets
            .iter()
            .cloned()
            .map(|name| {
                let checked = self
                    .state
                    .eq_preset
                    .as_deref()
                    .is_some_and(|cur| cur.eq_ignore_ascii_case(&name));
                let target = name.clone();
                CheckmarkItem {
                    label: name,
                    checked,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = this.tx.send(ExternalCommand::SetEqPreset(target.clone()));
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();

        let mut items: Vec<MenuItem<Self>> = vec![
            StandardItem {
                label: header,
                enabled: false,
                ..Default::default()
            }
            .into(),
        ];

        if let Some((sink_id, sink_name, device_name)) = &self.state.output_switch_target {
            let sink_id = *sink_id;
            let sink_name = sink_name.clone();
            items.push(
                StandardItem {
                    label: format!("Set as Default Output ({device_name})"),
                    icon_name: "audio-headphones".into(),
                    activate: Box::new(move |this: &mut Self| {
                        this.state.output_switch_target = None;
                        let _ = this.tx.send(ExternalCommand::SetDefaultOutput {
                            sink_id,
                            sink_name: sink_name.clone(),
                        });
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.extend([
            MenuItem::Separator,
            SubMenu {
                label: format!("Noise Control ({})", self.state.noise_mode.label()),
                submenu: vec![RadioGroup {
                    selected: noise_mode_index(self.state.noise_mode),
                    select: Box::new(|this: &mut Self, idx| {
                        let mode = index_to_noise_mode(idx);
                        this.state.noise_mode = mode;
                        let _ = this.tx.send(ExternalCommand::SetNoiseMode(mode));
                    }),
                    options: vec![
                        RadioItem {
                            label: "Adaptive ANC".into(),
                            ..Default::default()
                        },
                        RadioItem {
                            label: "Custom ANC".into(),
                            ..Default::default()
                        },
                        RadioItem {
                            label: "Transparency".into(),
                            ..Default::default()
                        },
                        RadioItem {
                            label: "Off".into(),
                            ..Default::default()
                        },
                    ],
                }
                .into()],
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: format!(
                    "EQ Preset ({})",
                    self.state.eq_preset.as_deref().unwrap_or("Custom")
                ),
                submenu: eq_items,
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Bass Boost".into(),
                checked: self.state.bass_boost,
                activate: Box::new(|this: &mut Self| {
                    let next = !this.state.bass_boost;
                    this.state.bass_boost = next;
                    let _ = this.tx.send(ExternalCommand::SetBassBoost(next));
                }),
                ..Default::default()
            }
            .into(),
        ]);

        if self.state.spatial_audio_supported {
            items.push(
                CheckmarkItem {
                    label: "Spatial Audio".into(),
                    checked: self.state.immersive_audio,
                    activate: Box::new(|this: &mut Self| {
                        let next = !this.state.immersive_audio;
                        this.state.immersive_audio = next;
                        let _ = this.tx.send(ExternalCommand::SetSpatialAudio(next));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Show Window".into(),
                icon_name: "window-restore".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(ExternalCommand::ShowWindow);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Refresh".into(),
                icon_name: "view-refresh".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(ExternalCommand::Refresh);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(ExternalCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

/// Handle to update the live system tray icon and menu.
#[derive(Clone)]
pub struct TrayHandle {
    inner: Handle<SennheiserTray>,
}

impl TrayHandle {
    pub fn update(&self, state: TrayState) {
        self.inner.update(|tray: &mut SennheiserTray| {
            tray.state = state;
        });
    }
}

/// Spawns the StatusNotifierItem system tray icon. Returns `None` if unavailable.
pub fn spawn_tray(initial: TrayState, tx: mpsc::Sender<ExternalCommand>) -> Option<TrayHandle> {
    let tray = SennheiserTray { state: initial, tx };
    match tray.spawn() {
        Ok(inner) => Some(TrayHandle { inner }),
        Err(err) => {
            tracing::warn!("System tray unavailable: {err}");
            None
        }
    }
}
