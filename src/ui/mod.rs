mod eq_curve;

use std::sync::{Arc, Mutex};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::theme::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::device::{HeadsetClient, HeadsetState, NoiseMode};
use crate::protocol::commands::{AntiWindMode, AudioPromptMode, SoundMode};
use crate::protocol::models::DeviceModel;
use crate::protocol::presets::{
    EqPreset, load_all_presets, match_preset, resample_gains, save_custom_presets,
};
use crate::transport::DiscoveredDevice;
use crate::transport::rfcomm::{RfcommTransport, discover_bluetooth_devices};
use crate::transport::simulator::SimulatedTransport;

use self::eq_curve::{eq_curve_canvas, headset_emblem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavSection {
    Overview,
    NoiseControl,
    Equalizer,
    Controls,
    Connections,
}

impl NavSection {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::NoiseControl => "Noise Control",
            Self::Equalizer => "Equalizer",
            Self::Controls => "Controls & Device",
            Self::Connections => "Connections",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "Live telemetry, quick noise control, and acoustic presets at a glance",
            Self::NoiseControl => "Active Noise Cancellation, Transparency pass-through, and Wind Reduction",
            Self::Equalizer => "Real-time multi-band parametric curve, presets, Bass Boost, and Spatial Audio",
            Self::Controls => "Touch surfaces, wear sensors, call handling, and battery health",
            Self::Connections => "Local Bluetooth RFCOMM devices, virtual headset simulator, and Multipoint",
        }
    }
}

/// Curated acoustic palette layered cleanly over GPUI-Kit's theme tokens.
#[derive(Clone, Copy)]
struct Palette {
    canvas: Hsla,
    sidebar: Hsla,
    card: Hsla,
    card_elevated: Hsla,
    border: Hsla,
    fg: Hsla,
    muted: Hsla,
    anc_cyan: Hsla,
    transp_amber: Hsla,
    spatial_violet: Hsla,
    good_emerald: Hsla,
    danger_red: Hsla,
}

impl Palette {
    fn from_theme(theme: &Theme, dark: bool) -> Self {
        if dark {
            Self {
                canvas: rgb(0x0B0D12).into(),
                sidebar: rgb(0x10131A).into(),
                card: rgb(0x151923).into(),
                card_elevated: rgb(0x1C212E).into(),
                border: hsla(220.0 / 360.0, 0.18, 0.24, 0.75),
                fg: rgb(0xF3F5F9).into(),
                muted: rgb(0x8D96A8).into(),
                anc_cyan: rgb(0x38BDF8).into(),
                transp_amber: rgb(0xF59E0B).into(),
                spatial_violet: rgb(0xA78BFA).into(),
                good_emerald: rgb(0x10B981).into(),
                danger_red: rgb(0xF43F5E).into(),
            }
        } else {
            Self {
                canvas: rgb(0xF4F6FA).into(),
                sidebar: rgb(0xFFFFFF).into(),
                card: rgb(0xFFFFFF).into(),
                card_elevated: rgb(0xEEF2F7).into(),
                border: theme.border,
                fg: rgb(0x111827).into(),
                muted: rgb(0x64748B).into(),
                anc_cyan: rgb(0x0284C7).into(),
                transp_amber: rgb(0xD97706).into(),
                spatial_violet: rgb(0x7C3AED).into(),
                good_emerald: rgb(0x059669).into(),
                danger_red: rgb(0xE11D48).into(),
            }
        }
    }

    fn noise_accent(&self, mode: NoiseMode) -> Hsla {
        match mode {
            NoiseMode::AdaptiveAnc | NoiseMode::CustomAnc => self.anc_cyan,
            NoiseMode::Transparency => self.transp_amber,
            NoiseMode::Off => self.muted,
        }
    }
}

pub struct SennheiserApp {
    client: Arc<Mutex<Option<HeadsetClient>>>,
    state: HeadsetState,
    nav: NavSection,
    presets: Vec<EqPreset>,
    discovered: Vec<DiscoveredDevice>,
    status_message: String,
    is_error_status: bool,
    is_busy: bool,
    dark_mode: bool,

    anc_slider: Entity<SliderState>,
    transparency_slider: Entity<SliderState>,
    eq_sliders: Vec<Entity<SliderState>>,
    _base_subscriptions: Vec<Subscription>,
    eq_subscriptions: Vec<Subscription>,
}

impl SennheiserApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Theme::change(ThemeMode::Dark, Some(window), cx);

        let presets = load_all_presets();
        let state = HeadsetState::disconnected();
        let client = Arc::new(Mutex::new(None));

        let anc_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(f32::from(state.anc_level))
        });

        let transparency_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(f32::from(state.transparency_level))
        });

        let mut base_subscriptions = Vec::new();

        base_subscriptions.push(cx.subscribe(
            &anc_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(v) => {
                    this.state.anc_level = v.start().round().clamp(0.0, 100.0) as u8;
                    cx.notify();
                }
                SliderEvent::Release(v) => {
                    let level = v.start().round().clamp(0.0, 100.0) as u8;
                    this.state.anc_level = level;
                    this.run_command(
                        format!("ANC ↔ Transparency balance set to {level}%"),
                        move |c| c.set_anc_level(level),
                        cx,
                    );
                }
            },
        ));

        base_subscriptions.push(cx.subscribe(
            &transparency_slider,
            |this, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(v) => {
                    this.state.transparency_level = v.start().round().clamp(0.0, 100.0) as u8;
                    cx.notify();
                }
                SliderEvent::Release(v) => {
                    let level = v.start().round().clamp(0.0, 100.0) as u8;
                    this.state.transparency_level = level;
                    this.run_command(
                        format!("Transparency pass-through set to {level}%"),
                        move |c| c.set_transparency_level(level),
                        cx,
                    );
                }
            },
        ));

        let mut app = Self {
            client,
            state,
            nav: NavSection::Overview,
            presets,
            discovered: Vec::new(),
            status_message: "Scanning Bluetooth headsets...".into(),
            is_error_status: false,
            is_busy: true,
            dark_mode: true,
            anc_slider,
            transparency_slider,
            eq_sliders: Vec::new(),
            _base_subscriptions: base_subscriptions,
            eq_subscriptions: Vec::new(),
        };

        app.rebuild_eq_sliders(cx);

        // Run Bluetooth discovery + RFCOMM handshake off the UI thread so the window opens instantly.
        cx.spawn_in(window, async move |this, cx| {
            let bg = cx.background_executor().spawn(async move {
                let discovered = discover_bluetooth_devices();
                let (client_opt, state, status_message) = Self::initial_connection(&discovered);
                (discovered, client_opt, state, status_message)
            });
            let (discovered, client_opt, state, status_message) = bg.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.discovered = discovered;
                *this.client.lock().unwrap() = client_opt;
                this.apply_new_state(state, window, cx);
                this.status_message = status_message;
                this.is_error_status = false;
                this.is_busy = false;
                cx.notify();
            });
        })
        .detach();

        app
    }

    fn rebuild_eq_sliders(&mut self, cx: &mut Context<Self>) {
        self.eq_sliders.clear();
        self.eq_subscriptions.clear();

        let min_db = self.state.eq_config.min_gain_db;
        let max_db = self.state.eq_config.max_gain_db;

        for band_idx in 0..self.state.eq_config.band_count {
            let initial = self.state.eq_gains.get(band_idx).copied().unwrap_or(0.0);
            let slider = cx.new(|_| {
                SliderState::new()
                    .min(min_db)
                    .max(max_db)
                    .step(0.5)
                    .default_value(initial)
            });

            self.eq_subscriptions.push(cx.subscribe(
                &slider,
                move |this, _, event: &SliderEvent, cx| match event {
                    SliderEvent::Change(v) => {
                        let gain = (v.start() * 10.0).round() / 10.0;
                        if let Some(slot) = this.state.eq_gains.get_mut(band_idx) {
                            *slot = gain;
                        }
                        cx.notify();
                    }
                    SliderEvent::Release(v) => {
                        let gain = (v.start() * 10.0).round() / 10.0;
                        if let Some(slot) = this.state.eq_gains.get_mut(band_idx) {
                            *slot = gain;
                        }
                        let label = this
                            .state
                            .eq_labels
                            .get(band_idx)
                            .cloned()
                            .unwrap_or_else(|| format!("Band {}", band_idx + 1));
                        this.run_command(
                            format!("EQ {label} set to {gain:+.1} dB"),
                            move |c| c.set_eq_band(band_idx, gain),
                            cx,
                        );
                    }
                },
            ));

            self.eq_sliders.push(slider);
        }
    }

    fn apply_new_state(&mut self, state: HeadsetState, window: &mut Window, cx: &mut Context<Self>) {
        let band_count_changed = self.eq_sliders.len() != state.eq_config.band_count;
        self.state = state;
        if band_count_changed {
            self.rebuild_eq_sliders(cx);
        }
        self.sync_sliders_from_state(window, cx);
    }

    fn initial_connection(
        discovered: &[DiscoveredDevice],
    ) -> (Option<HeadsetClient>, HeadsetState, String) {
        if let Some(dev) = discovered
            .iter()
            .find(|d| d.connected && d.is_likely_sennheiser)
            && let Ok(transport) = RfcommTransport::connect(&dev.mac)
        {
            let mut client = HeadsetClient::new(Box::new(transport));
            if let Ok(state) = client.read_full_state() {
                let msg = format!(
                    "Connected to {} over Bluetooth RFCOMM",
                    state.model.display_name()
                );
                return (Some(client), state, msg);
            }
        }

        let mut sim = HeadsetClient::new(Box::new(SimulatedTransport::for_model(
            DeviceModel::Momentum5,
        )));
        let state = sim
            .read_full_state()
            .unwrap_or_else(|_| HeadsetState::disconnected());
        (
            Some(sim),
            state,
            "Simulator active (MOMENTUM 5) — open Connections to pair physical Bluetooth hardware.".into(),
        )
    }

    fn sync_sliders_from_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let anc_level = f32::from(self.state.anc_level);
        self.anc_slider.update(cx, |s, cx| s.set_value(anc_level, window, cx));

        let tr_level = f32::from(self.state.transparency_level);
        self.transparency_slider
            .update(cx, |s, cx| s.set_value(tr_level, window, cx));

        for (i, slider) in self.eq_sliders.iter().enumerate() {
            let gain = self.state.eq_gains.get(i).copied().unwrap_or(0.0);
            slider.update(cx, |s, cx| s.set_value(gain, window, cx));
        }
    }

    fn run_command<F>(&mut self, ok_msg: String, op: F, cx: &mut Context<Self>)
    where
        F: FnOnce(&mut HeadsetClient) -> Result<(), crate::transport::TransportError>,
    {
        let result = {
            let mut guard = self.client.lock().unwrap();
            match guard.as_mut() {
                Some(client) => op(client),
                None => Err(crate::transport::TransportError::Disconnected),
            }
        };

        match result {
            Ok(()) => {
                self.status_message = ok_msg;
                self.is_error_status = false;
            }
            Err(err) => {
                self.status_message = format!("Command failed: {err}");
                self.is_error_status = true;
            }
        }
        cx.notify();
    }

    fn set_noise_mode(&mut self, mode: NoiseMode, cx: &mut Context<Self>) {
        let table = self.state.anc_modes.clone();
        match mode {
            NoiseMode::AdaptiveAnc => {
                self.state.transparency_enabled = false;
                self.state.anc_enabled = true;
                self.state.anc_modes.adaptive = Some(true);
            }
            NoiseMode::CustomAnc => {
                self.state.transparency_enabled = false;
                self.state.anc_enabled = true;
                self.state.anc_modes.adaptive = Some(false);
            }
            NoiseMode::Transparency => {
                self.state.anc_enabled = true;
                self.state.transparency_enabled = true;
            }
            NoiseMode::Off => {
                self.state.transparency_enabled = false;
                self.state.anc_enabled = false;
            }
        }
        self.run_command(
            format!("Noise Control → {}", mode.label()),
            move |c| c.set_noise_mode(mode, &table),
            cx,
        );
    }

    fn refresh_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.status_message = "Syncing headset state...".into();
        self.is_error_status = false;
        cx.notify();

        let client = Arc::clone(&self.client);
        cx.spawn_in(window, async move |this, cx| {
            let read_res = cx
                .background_executor()
                .spawn(async move {
                    let mut guard = client.lock().unwrap();
                    match guard.as_mut() {
                        Some(c) => c.read_full_state(),
                        None => Err(crate::transport::TransportError::Disconnected),
                    }
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.is_busy = false;
                match read_res {
                    Ok(new_state) => {
                        let name = new_state.model.display_name();
                        this.apply_new_state(new_state, window, cx);
                        this.status_message = format!("Synced {name}");
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        this.status_message = format!("Refresh failed: {err}");
                        this.is_error_status = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connect_simulator(
        &mut self,
        model: DeviceModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut client = HeadsetClient::new(Box::new(SimulatedTransport::for_model(model)));
        match client.read_full_state() {
            Ok(state) => {
                *self.client.lock().unwrap() = Some(client);
                self.apply_new_state(state, window, cx);
                self.status_message = format!(
                    "Simulator switched to {} ({})",
                    model.display_name(),
                    model.form_factor()
                );
                self.is_error_status = false;
            }
            Err(err) => {
                self.status_message = format!("Simulator error: {err}");
                self.is_error_status = true;
            }
        }
        cx.notify();
    }

    fn connect_bluetooth(&mut self, mac: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy {
            return;
        }
        self.is_busy = true;
        self.status_message = format!("Connecting to {mac}...");
        self.is_error_status = false;
        cx.notify();

        let mac_bg = mac.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let transport = RfcommTransport::connect(&mac_bg)?;
                    let mut client = HeadsetClient::new(Box::new(transport));
                    let state = client.read_full_state()?;
                    Ok::<_, crate::transport::TransportError>((client, state))
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.is_busy = false;
                match result {
                    Ok((client, state)) => {
                        let name = state.model.display_name();
                        *this.client.lock().unwrap() = Some(client);
                        this.apply_new_state(state, window, cx);
                        this.status_message = format!("Connected to {name} ({mac})");
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        this.status_message = format!("Bluetooth connection failed: {err}");
                        this.is_error_status = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scan_bluetooth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_message = "Scanning Bluetooth devices...".into();
        self.is_error_status = false;
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { discover_bluetooth_devices() })
                .await;
            let _ = this.update(cx, |this, cx| {
                let count = found.len();
                this.discovered = found;
                this.status_message = format!("Discovered {count} Bluetooth device(s)");
                this.is_error_status = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_preset(&mut self, preset: EqPreset, window: &mut Window, cx: &mut Context<Self>) {
        let band_count = self.state.eq_config.band_count;
        let gains = resample_gains(&preset.gains, band_count);
        self.state.eq_gains = gains.clone();
        self.sync_sliders_from_state(window, cx);
        let name = preset.name.clone();
        self.run_command(
            format!("EQ preset → {name}"),
            move |c| c.apply_eq_curve(&gains),
            cx,
        );
    }

    fn save_current_as_custom_preset(&mut self, cx: &mut Context<Self>) {
        let next_idx = self.presets.iter().filter(|p| !p.builtin).count() + 1;
        let name = format!("Custom {next_idx}");
        let preset = EqPreset {
            name: name.clone(),
            gains: self.state.eq_gains.clone(),
            builtin: false,
        };
        self.presets.push(preset);
        match save_custom_presets(&self.presets) {
            Ok(()) => {
                self.status_message = format!("Saved preset \"{name}\"");
                self.is_error_status = false;
            }
            Err(err) => {
                self.status_message = format!("Could not save preset: {err}");
                self.is_error_status = true;
            }
        }
        cx.notify();
    }

    // ---- Shared Styled Primitives ----

    fn card(&self, pal: Palette) -> Div {
        v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .gap_3()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(pal.border)
            .bg(pal.card)
    }

    fn section_heading(&self, title: &'static str, subtitle: &'static str, pal: Palette) -> Div {
        v_flex()
            .gap_0p5()
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .text_color(pal.fg)
                    .child(title),
            )
            .child(div().text_xs().text_color(pal.muted).child(subtitle))
    }

    fn render_sidebar(&self, sidebar_w: f32, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let noise_mode = self.state.active_noise_mode();
        let accent = pal.noise_accent(noise_mode);
        let is_earbuds = self.state.model.form_factor() == "True Wireless";
        let battery_pct = self.state.battery.unwrap_or(0);
        let battery_color = if battery_pct <= 20 {
            pal.danger_red
        } else if battery_pct <= 40 {
            pal.transp_amber
        } else {
            pal.good_emerald
        };

        let eq_badge = match_preset(&self.presets, &self.state.eq_gains)
            .unwrap_or("Custom")
            .to_string();

        let noise_badge = match noise_mode {
            NoiseMode::AdaptiveAnc => "Adaptive",
            NoiseMode::CustomAnc => "Custom",
            NoiseMode::Transparency => "Ambient",
            NoiseMode::Off => "Off",
        };

        let conn_badge = if self.state.simulated {
            "SIM"
        } else if self.state.connected {
            "BT"
        } else {
            "OFF"
        };

        let fw_label = self
            .state
            .firmware
            .map(|f| format!("v{f}"))
            .unwrap_or_else(|| "v—".into());

        let nav_items: [(NavSection, Option<String>); 5] = [
            (NavSection::Overview, None),
            (NavSection::NoiseControl, Some(noise_badge.into())),
            (NavSection::Equalizer, Some(eq_badge)),
            (NavSection::Controls, None),
            (NavSection::Connections, Some(conn_badge.into())),
        ];

        v_flex()
            .w(px(sidebar_w))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .justify_between()
            .p_4()
            .border_r_1()
            .border_color(pal.border)
            .bg(pal.sidebar)
            .child(
                v_flex()
                    .gap_4()
                    // App wordmark
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(8.0))
                                            .h(px(8.0))
                                            .rounded_full()
                                            .bg(pal.anc_cyan),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(pal.muted)
                                            .child("SENNHEISER CONTROL"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child("GAIA v3"),
                            ),
                    )
                    // Device Hero Card (or Skeleton while initial connection is in progress)
                    .child(if self.is_busy && !self.state.connected {
                        v_flex()
                            .gap_3()
                            .p_3()
                            .rounded_xl()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card_elevated)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        Skeleton::new()
                                            .w(px(52.0))
                                            .h(px(52.0))
                                            .rounded_full()
                                            .flex_shrink_0(),
                                    )
                                    .child(
                                        v_flex()
                                            .gap_2()
                                            .flex_1()
                                            .child(Skeleton::new().w(px(104.0)).h(px(13.0)).rounded_md())
                                            .child(
                                                Skeleton::new()
                                                    .secondary()
                                                    .w(px(76.0))
                                                    .h(px(10.0))
                                                    .rounded_md(),
                                            ),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .child(
                                                Skeleton::new()
                                                    .secondary()
                                                    .w(px(48.0))
                                                    .h(px(10.0))
                                                    .rounded_md(),
                                            )
                                            .child(
                                                Skeleton::new()
                                                    .secondary()
                                                    .w(px(32.0))
                                                    .h(px(10.0))
                                                    .rounded_md(),
                                            ),
                                    )
                                    .child(Skeleton::new().w_full().h(px(6.0)).rounded_full()),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .pt_1()
                                    .border_t_1()
                                    .border_color(pal.border.opacity(0.6))
                                    .child(
                                        Skeleton::new()
                                            .secondary()
                                            .w(px(56.0))
                                            .h(px(10.0))
                                            .rounded_md(),
                                    )
                                    .child(
                                        Skeleton::new()
                                            .secondary()
                                            .w(px(40.0))
                                            .h(px(10.0))
                                            .rounded_md(),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .gap_3()
                            .p_3()
                            .rounded_xl()
                            .border_1()
                            .border_color(accent.opacity(0.35))
                            .bg(pal.card_elevated)
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(headset_emblem(is_earbuds, accent, pal.fg))
                                    .child(
                                        v_flex()
                                            .gap_0p5()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_semibold()
                                                    .text_color(pal.fg)
                                                    .child(self.state.local_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(pal.muted)
                                                    .child(self.state.model_id.clone()),
                                            )
                                            .child(
                                                h_flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .pt_1()
                                                    .child(
                                                        div()
                                                            .w(px(6.0))
                                                            .h(px(6.0))
                                                            .rounded_full()
                                                            .bg(if self.state.simulated {
                                                                pal.transp_amber
                                                            } else if self.state.connected {
                                                                pal.good_emerald
                                                            } else {
                                                                pal.danger_red
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(pal.muted)
                                                            .child(if self.state.simulated {
                                                                "Simulator"
                                                            } else if self.state.connected {
                                                                "Bluetooth"
                                                            } else {
                                                                "Disconnected"
                                                            }),
                                                    ),
                                            ),
                                    ),
                            )
                            // Visual Battery Bar
                            .child(
                                v_flex()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .text_xs()
                                            .child(
                                                div()
                                                    .text_color(pal.muted)
                                                    .child(if self.state.charging {
                                                        "Charging"
                                                    } else {
                                                        "Battery"
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .font_semibold()
                                                    .text_color(battery_color)
                                                    .child(match (self.state.battery, self.state.charging) {
                                                        (Some(p), true) => format!("{p}% ⚡"),
                                                        (Some(p), false) => format!("{p}%"),
                                                        (None, _) => "—%".into(),
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(pal.canvas)
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(relative(f32::from(battery_pct) / 100.0))
                                                    .rounded_full()
                                                    .bg(battery_color),
                                            ),
                                    ),
                            )
                            // Codec & Firmware chips
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .pt_1()
                                    .border_t_1()
                                    .border_color(pal.border.opacity(0.6))
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child(self.state.codec.label())
                                    .child(fw_label),
                            )
                            .into_any_element()
                    })
                    // Navigation items
                    .child(
                        v_flex()
                            .gap_1()
                            .children(nav_items.into_iter().map(|(section, badge)| {
                                let active = self.nav == section;
                                div()
                                    .id(SharedString::from(format!("nav-{section:?}")))
                                    .cursor_pointer()
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(if active {
                                        pal.anc_cyan.opacity(0.14)
                                    } else {
                                        transparent_black()
                                    })
                                    .border_1()
                                    .border_color(if active {
                                        pal.anc_cyan.opacity(0.35)
                                    } else {
                                        transparent_black()
                                    })
                                    .hover(|s| {
                                        s.bg(if active {
                                            pal.anc_cyan.opacity(0.18)
                                        } else {
                                            pal.card_elevated
                                        })
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.nav = section;
                                        cx.notify();
                                    }))
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .justify_between()
                                            .items_center()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_medium()
                                                    .text_color(if active {
                                                        pal.anc_cyan
                                                    } else {
                                                        pal.fg
                                                    })
                                                    .child(section.title()),
                                            )
                                            .when_some(badge, |el, text| {
                                                el.child(
                                                    div()
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_full()
                                                        .bg(pal.card_elevated)
                                                        .text_xs()
                                                        .text_color(pal.muted)
                                                        .child(text),
                                                )
                                            }),
                                    )
                            })),
                    ),
            )
            // Sidebar Footer Utility Row
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(pal.border.opacity(0.6))
                    .child(
                        Button::new("sidebar-refresh")
                            .flex_1()
                            .small()
                            .disabled(self.is_busy)
                            .label(if self.is_busy { "Syncing…" } else { "Sync" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.refresh_state(window, cx);
                            })),
                    )
                    .child(
                        Button::new("sidebar-theme")
                            .small()
                            .ghost()
                            .label(if self.dark_mode { "Light" } else { "Dark" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dark_mode = !this.dark_mode;
                                let mode = if this.dark_mode {
                                    ThemeMode::Dark
                                } else {
                                    ThemeMode::Light
                                };
                                Theme::change(mode, Some(window), cx);
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_noise_mode_tile(
        &self,
        mode: NoiseMode,
        desc: &'static str,
        disabled: bool,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.state.active_noise_mode() == mode;
        let accent = pal.noise_accent(mode);

        div()
            .id(SharedString::from(format!("mode-tile-{mode:?}")))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .p_3()
            .rounded_xl()
            .border_1()
            .border_color(if active {
                accent.opacity(0.75)
            } else {
                pal.border
            })
            .bg(if active {
                accent.opacity(0.14)
            } else {
                pal.card_elevated.opacity(0.65)
            })
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(|s| s.bg(accent.opacity(0.18)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_noise_mode(mode, cx);
                    }))
            })
            .when(disabled, |el| el.opacity(0.4))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(if active { accent } else { pal.fg })
                                    .child(mode.label()),
                            )
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(if active { accent } else { pal.border }),
                            ),
                    )
                    .child(div().text_xs().text_color(pal.muted).child(desc)),
            )
    }

    fn render_quick_toggle_tile(
        &self,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        active: bool,
        accent: Hsla,
        pal: Palette,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .cursor_pointer()
            .p_3()
            .rounded_xl()
            .border_1()
            .border_color(if active {
                accent.opacity(0.6)
            } else {
                pal.border
            })
            .bg(if active {
                accent.opacity(0.12)
            } else {
                pal.card_elevated.opacity(0.6)
            })
            .hover(|s| s.bg(accent.opacity(0.18)))
            .on_click(cx.listener(on_click))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_color(pal.fg)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(if active {
                                        accent.opacity(0.25)
                                    } else {
                                        pal.canvas
                                    })
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(if active { accent } else { pal.muted })
                                    .child(if active { "ON" } else { "OFF" }),
                            ),
                    )
                    .child(div().text_xs().text_color(pal.muted).child(subtitle)),
            )
    }

    fn render_noise_mode_grid(
        &self,
        content_w: f32,
        anc_adaptive: bool,
        descs: [&'static str; 4],
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t0 = self.render_noise_mode_tile(
            NoiseMode::AdaptiveAnc,
            descs[0],
            !anc_adaptive,
            pal,
            cx,
        );
        let t1 = self.render_noise_mode_tile(NoiseMode::CustomAnc, descs[1], false, pal, cx);
        let t2 = self.render_noise_mode_tile(NoiseMode::Transparency, descs[2], false, pal, cx);
        let t3 = self.render_noise_mode_tile(NoiseMode::Off, descs[3], false, pal, cx);

        if content_w >= 720.0 {
            h_flex()
                .w_full()
                .gap_2()
                .child(t0)
                .child(t1)
                .child(t2)
                .child(t3)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_2()
                .child(h_flex().w_full().gap_2().child(t0).child(t1))
                .child(h_flex().w_full().gap_2().child(t2).child(t3))
                .into_any_element()
        }
    }

    fn render_loading_skeleton(&self, content_w: f32, pal: Palette) -> impl IntoElement {
        let mode_tile_skel = || Skeleton::new().flex_1().h(px(62.0)).rounded_xl();
        let mode_grid: AnyElement = if content_w >= 720.0 {
            h_flex()
                .w_full()
                .gap_2()
                .child(mode_tile_skel())
                .child(mode_tile_skel())
                .child(mode_tile_skel())
                .child(mode_tile_skel())
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_2()
                .child(h_flex().w_full().gap_2().child(mode_tile_skel()).child(mode_tile_skel()))
                .child(h_flex().w_full().gap_2().child(mode_tile_skel()).child(mode_tile_skel()))
                .into_any_element()
        };

        let eq_card = self
            .card(pal)
            .flex_1()
            .child(
                v_flex()
                    .gap_1p5()
                    .child(Skeleton::new().w(px(140.0)).h(px(14.0)).rounded_md())
                    .child(Skeleton::new().secondary().w(px(210.0)).h(px(10.0)).rounded_md()),
            )
            .child(Skeleton::new().w_full().h(px(116.0)).rounded_lg())
            .child(
                h_flex()
                    .gap_2()
                    .child(Skeleton::new().secondary().w(px(56.0)).h(px(22.0)).rounded_md())
                    .child(Skeleton::new().secondary().w(px(48.0)).h(px(22.0)).rounded_md())
                    .child(Skeleton::new().secondary().w(px(44.0)).h(px(22.0)).rounded_md())
                    .child(Skeleton::new().secondary().w(px(54.0)).h(px(22.0)).rounded_md()),
            );

        let quick_card = self
            .card(pal)
            .flex_1()
            .child(
                v_flex()
                    .gap_1p5()
                    .child(Skeleton::new().w(px(120.0)).h(px(14.0)).rounded_md())
                    .child(Skeleton::new().secondary().w(px(180.0)).h(px(10.0)).rounded_md()),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(Skeleton::new().flex_1().h(px(62.0)).rounded_xl())
                            .child(Skeleton::new().flex_1().h(px(62.0)).rounded_xl()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(Skeleton::new().flex_1().h(px(62.0)).rounded_xl())
                            .child(Skeleton::new().flex_1().h(px(62.0)).rounded_xl()),
                    ),
            );

        let bottom_row: AnyElement = if content_w >= 700.0 {
            h_flex()
                .w_full()
                .gap_4()
                .items_stretch()
                .child(eq_card)
                .child(quick_card)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(eq_card)
                .child(quick_card)
                .into_any_element()
        };

        v_flex()
            .w_full()
            .gap_4()
            .child(
                self.card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .child(Skeleton::new().w(px(130.0)).h(px(14.0)).rounded_md())
                                    .child(
                                        Skeleton::new()
                                            .secondary()
                                            .w(px(240.0))
                                            .h(px(10.0))
                                            .rounded_md(),
                                    ),
                            )
                            .child(Skeleton::new().w(px(88.0)).h(px(24.0)).rounded_full()),
                    )
                    .child(mode_grid)
                    .child(Skeleton::new().secondary().w_full().h(px(10.0)).rounded_full()),
            )
            .child(bottom_row)
    }

    // ---- Pages ----

    fn render_overview_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();
        let active_mode = self.state.active_noise_mode();
        let noise_accent = pal.noise_accent(active_mode);
        let matched = match_preset(&self.presets, &self.state.eq_gains)
            .unwrap_or("Custom")
            .to_string();

        let quick_presets: Vec<EqPreset> = self.presets.iter().take(5).cloned().collect();

        let eq_card = self
            .card(pal)
            .flex_1()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(self.section_heading(
                        "Sound & Equalizer",
                        "Live hardware frequency response",
                        pal,
                    ))
                    .child(
                        Button::new("open-eq-btn")
                            .small()
                            .ghost()
                            .label("Tune →")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nav = NavSection::Equalizer;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .rounded_lg()
                    .bg(pal.canvas)
                    .border_1()
                    .border_color(pal.border.opacity(0.6))
                    .child(eq_curve_canvas(
                        self.state.eq_gains.clone(),
                        self.state.eq_config.min_gain_db,
                        self.state.eq_config.max_gain_db,
                        pal.anc_cyan,
                        pal.border.opacity(0.4),
                        pal.muted.opacity(0.45),
                        self.state.sound_mode == SoundMode::Podcast,
                        112.0,
                    )),
            )
            .child(
                h_flex().w_full().flex_wrap().gap_1p5().children(
                    quick_presets.into_iter().map(|preset| {
                        let is_active = matched == preset.name;
                        let name = preset.name.clone();
                        let btn = Button::new(SharedString::from(format!("ov-preset-{name}")))
                            .xsmall()
                            .label(name)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_preset(preset.clone(), window, cx);
                            }));
                        if is_active { btn.primary() } else { btn }
                    }),
                ),
            );

        let quick_controls_card = self
            .card(pal)
            .flex_1()
            .child(self.section_heading(
                "Quick Controls",
                "One-click hardware feature toggles",
                pal,
            ))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(self.render_quick_toggle_tile(
                                "qt-bass",
                                "Bass Boost",
                                "Low-end warmth",
                                self.state.bass_boost,
                                pal.anc_cyan,
                                pal,
                                |this, _, _, cx| {
                                    let next = !this.state.bass_boost;
                                    this.state.bass_boost = next;
                                    this.run_command(
                                        format!(
                                            "Bass Boost {}",
                                            if next { "enabled" } else { "disabled" }
                                        ),
                                        move |c| c.set_bass_boost(next),
                                        cx,
                                    );
                                },
                                cx,
                            ))
                            .child(self.render_quick_toggle_tile(
                                "qt-touch",
                                "Touch Surface",
                                "Earcup gestures",
                                self.state.touch_controls_enabled,
                                pal.good_emerald,
                                pal,
                                |this, _, _, cx| {
                                    let next = !this.state.touch_controls_enabled;
                                    this.state.touch_controls_enabled = next;
                                    this.run_command(
                                        format!(
                                            "Touch Controls {}",
                                            if next { "enabled" } else { "locked" }
                                        ),
                                        move |c| c.set_touch_controls(next),
                                        cx,
                                    );
                                },
                                cx,
                            )),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(if caps.spatial_audio {
                                self.render_quick_toggle_tile(
                                    "qt-spatial",
                                    "Immersive Audio",
                                    "3D soundstage",
                                    self.state.immersive_audio,
                                    pal.spatial_violet,
                                    pal,
                                    |this, _, _, cx| {
                                        let next = !this.state.immersive_audio;
                                        this.state.immersive_audio = next;
                                        if !next {
                                            this.state.head_tracking = false;
                                        }
                                        this.run_command(
                                            format!(
                                                "Immersive Audio {}",
                                                if next { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_immersive_audio(next),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
                                .into_any_element()
                            } else {
                                self.render_quick_toggle_tile(
                                    "qt-smartpause",
                                    "Smart Pause",
                                    "Pause on take-off",
                                    self.state.smart_pause,
                                    pal.anc_cyan,
                                    pal,
                                    |this, _, _, cx| {
                                        let next = !this.state.smart_pause;
                                        this.state.smart_pause = next;
                                        this.run_command(
                                            format!(
                                                "Smart Pause {}",
                                                if next { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_smart_pause(next),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
                                .into_any_element()
                            })
                            .child(if caps.battery_protection {
                                self.render_quick_toggle_tile(
                                    "qt-batt-prot",
                                    "80% Charge Cap",
                                    "Battery protection",
                                    self.state.battery_protection,
                                    pal.good_emerald,
                                    pal,
                                    |this, _, _, cx| {
                                        let next = !this.state.battery_protection;
                                        this.state.battery_protection = next;
                                        this.run_command(
                                            format!(
                                                "Battery Protection {}",
                                                if next { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_battery_protection(next),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
                                .into_any_element()
                            } else {
                                self.render_quick_toggle_tile(
                                    "qt-onhead",
                                    "On-Head Sensor",
                                    "Wear detection",
                                    self.state.on_head_detection,
                                    pal.good_emerald,
                                    pal,
                                    |this, _, _, cx| {
                                        let next = !this.state.on_head_detection;
                                        this.state.on_head_detection = next;
                                        this.run_command(
                                            format!(
                                                "On-Head Detection {}",
                                                if next { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_on_head_detection(next),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
                                .into_any_element()
                            }),
                    ),
            );

        let bento_row: AnyElement = if content_w >= 700.0 {
            h_flex()
                .w_full()
                .gap_4()
                .items_stretch()
                .child(eq_card)
                .child(quick_controls_card)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(eq_card)
                .child(quick_controls_card)
                .into_any_element()
        };

        v_flex()
            .w_full()
            .gap_4()
            .child(
                self.card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(self.section_heading(
                                "Noise Control",
                                "Instant switching between isolation and ambient awareness",
                                pal,
                            ))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .bg(noise_accent.opacity(0.16))
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(noise_accent)
                                    .child(active_mode.label()),
                            ),
                    )
                    .child(self.render_noise_mode_grid(
                        content_w,
                        caps.anc_adaptive,
                        [
                            "Auto-adjusts to surroundings",
                            "Manual ANC blend level",
                            "Hear voices & environment",
                            "Passive isolation only",
                        ],
                        pal,
                        cx,
                    ))
                    .when(caps.anc_blend_slider, |el| {
                        let lvl = self.state.anc_level;
                        el.child(
                            v_flex()
                                .gap_1p5()
                                .pt_1()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .text_xs()
                                        .child(
                                            div()
                                                .font_medium()
                                                .text_color(pal.anc_cyan)
                                                .child("Full ANC"),
                                        )
                                        .child(
                                            div()
                                                .font_semibold()
                                                .text_color(pal.fg)
                                                .child(format!("Balance {lvl}%")),
                                        )
                                        .child(
                                            div()
                                                .font_medium()
                                                .text_color(pal.transp_amber)
                                                .child("Full Transparency"),
                                        ),
                                )
                                .child(
                                    Slider::new(&self.anc_slider)
                                        .disabled(!self.state.anc_enabled),
                                ),
                        )
                    }),
            )
            .child(bento_row)
    }

    fn render_noise_control_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();
        let current_wind = self.state.anc_modes.anti_wind.unwrap_or(AntiWindMode::Off);

        let mut page = v_flex().w_full().gap_4();

        page = page.child(
            self.card(pal)
                .child(self.section_heading(
                    "Active Noise Control Mode",
                    "Choose how your headset filters or passes ambient sound",
                    pal,
                ))
                .child(self.render_noise_mode_grid(
                    content_w,
                    caps.anc_adaptive,
                    [
                        "Dynamically adapts to ambient noise",
                        "Fine-tune isolation manually",
                        "Natural ambient pass-through",
                        "Disable active processing",
                    ],
                    pal,
                    cx,
                )),
        );

        if caps.anc_blend_slider {
            let level = self.state.anc_level;
            page = page.child(
                self.card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(self.section_heading(
                                "ANC ↔ Transparency Balance",
                                "Continuous hardware blend between maximum cancellation and ambient sound",
                                pal,
                            ))
                            .child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(pal.card_elevated)
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.fg)
                                    .child(format!("{level}%")),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                Slider::new(&self.anc_slider).disabled(!self.state.anc_enabled),
                            )
                            .child(
                                h_flex()
                                    .justify_between()
                                    .text_xs()
                                    .child(div().text_color(pal.anc_cyan).child("0% · Full ANC"))
                                    .child(div().text_color(pal.muted).child("50% · Balanced"))
                                    .child(
                                        div()
                                            .text_color(pal.transp_amber)
                                            .child("100% · Full Transparency"),
                                    ),
                            ),
                    ),
            );
        }

        if caps.separate_transparency_level {
            let tr_level = self.state.transparency_level;
            page = page.child(
                self.card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(self.section_heading(
                                "Dedicated Transparency Level",
                                "Independent ambient gain supported on MOMENTUM 5 and MTW models",
                                pal,
                            ))
                            .child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(pal.transp_amber.opacity(0.16))
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.transp_amber)
                                    .child(format!("{tr_level}%")),
                            ),
                    )
                    .child(Slider::new(&self.transparency_slider)),
            );
        }

        page = page.child(
            self.card(pal)
                .child(self.section_heading(
                    "Wind Noise Reduction & Ambient Behavior",
                    "Reduce outdoor wind turbulence on microphones and configure transparency pause",
                    pal,
                ))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(
                            v_flex()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_medium()
                                        .text_color(pal.fg)
                                        .child("Anti-Wind Reduction"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.muted)
                                        .child("Available modes automatically match your headset"),
                                ),
                        )
                        .child(h_flex().gap_2().children(
                            caps.anti_wind_modes.iter().copied().map(|mode| {
                                let selected = current_wind == mode;
                                let btn = Button::new(SharedString::from(format!(
                                    "anti-wind-{mode:?}"
                                )))
                                .small()
                                .label(mode.label())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let table = this.state.anc_modes.clone();
                                    this.state.anc_modes.anti_wind = Some(mode);
                                    this.run_command(
                                        format!("Anti-Wind → {}", mode.label()),
                                        move |c| c.set_anti_wind(mode, &table),
                                        cx,
                                    );
                                }));
                                if selected { btn.primary() } else { btn }
                            }),
                        )),
                )
                .when(caps.pause_on_transparency, |el| {
                    el.child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .pt_3()
                            .border_t_1()
                            .border_color(pal.border.opacity(0.6))
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_medium()
                                            .text_color(pal.fg)
                                            .child("Pause Audio on Transparency"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.muted)
                                            .child("Automatically pause playback when activating Transparency"),
                                    ),
                            )
                            .child(
                                Switch::new("transparency-pause-sw")
                                    .checked(self.state.transparency_pause)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        let enabled = *checked;
                                        this.state.transparency_pause = enabled;
                                        this.run_command(
                                            format!(
                                                "Pause on Transparency {}",
                                                if enabled { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_transparency_pause(enabled),
                                            cx,
                                        );
                                    })),
                            ),
                    )
                }),
        );

        page
    }

    fn render_equalizer_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();
        let matched = match_preset(&self.presets, &self.state.eq_gains);
        let eq_disabled = self.state.sound_mode == SoundMode::Podcast;
        let compact_bands = self.eq_sliders.len() >= 7 && content_w < 780.0;

        let mut page = v_flex().w_full().gap_4();

        // Studio EQ Card: Live Curve + Vertical Faders + Presets
        page = page.child(
            self.card(pal)
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(self.section_heading(
                            "Parametric Equalizer Studio",
                            "Drag faders to sculpt your frequency response in real time (0.5 dB precision)",
                            pal,
                        ))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("save-custom-preset")
                                        .small()
                                        .label("+ Save Preset")
                                        .disabled(eq_disabled)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.save_current_as_custom_preset(cx);
                                        })),
                                )
                                .child(
                                    Button::new("reset-eq-btn")
                                        .small()
                                        .ghost()
                                        .label("Reset 0 dB")
                                        .disabled(eq_disabled)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let flat = EqPreset {
                                                name: "Neutral".into(),
                                                gains: vec![0.0; this.state.eq_config.band_count],
                                                builtin: true,
                                            };
                                            this.apply_preset(flat, window, cx);
                                        })),
                                ),
                        ),
                )
                // Live Frequency Response Curve Canvas
                .child(
                    div()
                        .w_full()
                        .rounded_xl()
                        .bg(pal.canvas)
                        .border_1()
                        .border_color(pal.border.opacity(0.75))
                        .p_2()
                        .child(eq_curve_canvas(
                            self.state.eq_gains.clone(),
                            self.state.eq_config.min_gain_db,
                            self.state.eq_config.max_gain_db,
                            pal.anc_cyan,
                            pal.border.opacity(0.35),
                            pal.muted.opacity(0.5),
                            eq_disabled,
                            148.0,
                        )),
                )
                // Vertical Band Faders
                .child(
                    h_flex()
                        .w_full()
                        .justify_around()
                        .items_center()
                        .py_4()
                        .px_2()
                        .rounded_xl()
                        .bg(pal.card_elevated.opacity(0.55))
                        .border_1()
                        .border_color(pal.border.opacity(0.6))
                        .children(self.eq_sliders.iter().enumerate().map(|(i, slider)| {
                            let gain = self.state.eq_gains.get(i).copied().unwrap_or(0.0);
                            let label = self
                                .state
                                .eq_labels
                                .get(i)
                                .cloned()
                                .unwrap_or_else(|| format!("Band {}", i + 1));
                            let active_gain = gain.abs() >= 0.05;
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(if active_gain {
                                            pal.anc_cyan.opacity(0.16)
                                        } else {
                                            pal.canvas
                                        })
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(if active_gain {
                                            pal.anc_cyan
                                        } else {
                                            pal.muted
                                        })
                                        .child(if compact_bands {
                                            format!("{gain:+.1}")
                                        } else {
                                            format!("{gain:+.1} dB")
                                        }),
                                )
                                .child(
                                    div()
                                        .h(px(145.0))
                                        .flex()
                                        .justify_center()
                                        .child(Slider::new(slider).vertical().disabled(eq_disabled)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(pal.fg)
                                        .child(label),
                                )
                        })),
                )
                // Presets Row
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .justify_between()
                                .text_xs()
                                .text_color(pal.muted)
                                .child("Smart Control Presets")
                                .child(match matched {
                                    Some(name) => format!("Active: {name}"),
                                    None => "Active: Custom Curve".into(),
                                }),
                        )
                        .child(
                            h_flex().w_full().flex_wrap().gap_2().children(
                                self.presets.iter().cloned().map(|preset| {
                                    let is_active = matched == Some(preset.name.as_str());
                                    let name = preset.name.clone();
                                    let btn =
                                        Button::new(SharedString::from(format!("preset-{name}")))
                                            .small()
                                            .label(name)
                                            .disabled(eq_disabled)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.apply_preset(preset.clone(), window, cx);
                                            }));
                                    if is_active { btn.primary() } else { btn }
                                }),
                            ),
                        ),
                ),
        );

        // Bottom Row: Sound Mode + Bass Boost & Spatial Audio
        let mut bottom_row = if content_w >= 680.0 {
            h_flex().w_full().gap_4().items_stretch()
        } else {
            v_flex().w_full().gap_4()
        };

        bottom_row = bottom_row.child(
            self.card(pal)
                .flex_1()
                .child(self.section_heading(
                    "Sound Mode & Bass",
                    "Hardware DSP profile and sub-bass enhancement",
                    pal,
                ))
                .child(
                    h_flex().gap_2().children(
                        [SoundMode::Equalizer, SoundMode::Podcast, SoundMode::Off]
                            .into_iter()
                            .map(|mode| {
                                let selected = self.state.sound_mode == mode;
                                let btn = Button::new(SharedString::from(format!(
                                    "sound-mode-{mode:?}"
                                )))
                                .small()
                                .label(mode.label())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.sound_mode = mode;
                                    this.run_command(
                                        format!("Sound Mode → {}", mode.label()),
                                        move |c| c.set_sound_mode(mode),
                                        cx,
                                    );
                                }));
                                if selected { btn.primary() } else { btn }
                            }),
                    ),
                )
                .when(caps.bass_boost, |el| {
                    el.child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .pt_2()
                            .border_t_1()
                            .border_color(pal.border.opacity(0.6))
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_medium()
                                            .text_color(pal.fg)
                                            .child("Bass Boost"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.muted)
                                            .child("Hardware low-frequency shelf boost"),
                                    ),
                            )
                            .child(
                                Switch::new("bass-boost-sw")
                                    .checked(self.state.bass_boost)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        let enabled = *checked;
                                        this.state.bass_boost = enabled;
                                        this.run_command(
                                            format!(
                                                "Bass Boost {}",
                                                if enabled { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_bass_boost(enabled),
                                            cx,
                                        );
                                    })),
                            ),
                    )
                }),
        );

        if caps.spatial_audio {
            bottom_row = bottom_row.child(
                self.card(pal)
                    .flex_1()
                    .border_color(if self.state.immersive_audio {
                        pal.spatial_violet.opacity(0.5)
                    } else {
                        pal.border
                    })
                    .child(self.section_heading(
                        "Spatial Audio",
                        "3D soundstage & head tracking (MOMENTUM 5 / MTW 5)",
                        pal,
                    ))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_color(pal.fg)
                                    .child("Immersive Audio"),
                            )
                            .child(
                                Switch::new("immersive-audio-sw")
                                    .checked(self.state.immersive_audio)
                                    .on_change(cx.listener(|this, checked, _, cx| {
                                        let enabled = *checked;
                                        this.state.immersive_audio = enabled;
                                        if !enabled {
                                            this.state.head_tracking = false;
                                        }
                                        this.run_command(
                                            format!(
                                                "Immersive Audio {}",
                                                if enabled { "enabled" } else { "disabled" }
                                            ),
                                            move |c| c.set_immersive_audio(enabled),
                                            cx,
                                        );
                                    })),
                            ),
                    )
                    .when(caps.head_tracking, |el| {
                        el.child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .pt_2()
                                .border_t_1()
                                .border_color(pal.border.opacity(0.6))
                                .child(
                                    v_flex()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_medium()
                                                .text_color(pal.fg)
                                                .child("Head Tracking"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.muted)
                                                .child("Requires Immersive Audio"),
                                        ),
                                )
                                .child(
                                    Switch::new("head-tracking-sw")
                                        .checked(self.state.head_tracking)
                                        .disabled(!self.state.immersive_audio)
                                        .on_change(cx.listener(|this, checked, _, cx| {
                                            let enabled = *checked;
                                            this.state.head_tracking = enabled;
                                            this.run_command(
                                                format!(
                                                    "Head Tracking {}",
                                                    if enabled { "enabled" } else { "disabled" }
                                                ),
                                                move |c| c.set_head_tracking(enabled),
                                                cx,
                                            );
                                        })),
                                ),
                        )
                    }),
            );
        }

        page.child(bottom_row)
    }

    fn render_toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        desc: &'static str,
        checked: bool,
        pal: Palette,
        on_change: impl Fn(&mut Self, &bool, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .py_2()
            .border_b_1()
            .border_color(pal.border.opacity(0.45))
            .child(
                v_flex()
                    .child(div().text_sm().font_medium().text_color(pal.fg).child(title))
                    .child(div().text_xs().text_color(pal.muted).child(desc)),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .on_change(cx.listener(on_change)),
            )
    }

    fn render_controls_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();

        let mut left_col = self.card(pal).flex_1().child(self.section_heading(
            "Sensors & Gestures",
            "Touch surfaces, wear detection, and battery longevity",
            pal,
        ));

        if caps.touch_controls {
            left_col = left_col.child(self.render_toggle_row(
                "touch-controls-sw",
                "Touch Controls",
                "Enable earcup / earbud touch gestures",
                self.state.touch_controls_enabled,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.touch_controls_enabled = enabled;
                    this.run_command(
                        format!(
                            "Touch Controls {}",
                            if enabled { "enabled" } else { "locked" }
                        ),
                        move |c| c.set_touch_controls(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        if caps.on_head_detection {
            left_col = left_col.child(self.render_toggle_row(
                "on-head-sw",
                "On-Head Detection",
                "Detect when headset is worn or removed",
                self.state.on_head_detection,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.on_head_detection = enabled;
                    this.run_command(
                        format!(
                            "On-Head Detection {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        move |c| c.set_on_head_detection(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        if caps.smart_pause {
            left_col = left_col.child(self.render_toggle_row(
                "smart-pause-sw",
                "Smart Pause",
                "Pause media automatically when removed",
                self.state.smart_pause,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.smart_pause = enabled;
                    this.run_command(
                        format!(
                            "Smart Pause {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        move |c| c.set_smart_pause(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        if caps.battery_protection {
            left_col = left_col.child(self.render_toggle_row(
                "battery-prot-sw",
                "Battery Protection (80%)",
                "Limit max charge to preserve battery health",
                self.state.battery_protection,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.battery_protection = enabled;
                    this.run_command(
                        format!(
                            "Battery Protection {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        move |c| c.set_battery_protection(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        let mut right_col = self.card(pal).flex_1().child(self.section_heading(
            "Calls, Power & Prompts",
            "Call comfort, sidetone, standby timer, and voice prompts",
            pal,
        ));

        if caps.auto_answer {
            right_col = right_col.child(self.render_toggle_row(
                "auto-answer-sw",
                "Auto-Answer Calls",
                "Answer incoming calls when putting on headset",
                self.state.auto_answer,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.auto_answer = enabled;
                    this.run_command(
                        format!(
                            "Auto-Answer {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        move |c| c.set_auto_answer(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        if caps.comfort_call {
            right_col = right_col.child(self.render_toggle_row(
                "comfort-call-sw",
                "Comfort Calls",
                "Natural vocal soundstage during calls",
                self.state.comfort_call,
                pal,
                |this, checked, _, cx| {
                    let enabled = *checked;
                    this.state.comfort_call = enabled;
                    this.run_command(
                        format!(
                            "Comfort Calls {}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                        move |c| c.set_comfort_call(enabled),
                        cx,
                    );
                },
                cx,
            ));
        }

        // Auto Power Off
        let auto_off_options = [
            (0u16, "Never"),
            (900, "15m"),
            (1800, "30m"),
            (3600, "60m"),
        ];
        right_col = right_col.child(
            v_flex()
                .gap_2()
                .pt_2()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(pal.muted)
                        .child("Auto Power Off"),
                )
                .child(h_flex().gap_1p5().children(auto_off_options.into_iter().map(
                    |(sec, label)| {
                        let selected = self.state.auto_power_off_sec == sec;
                        let btn = Button::new(SharedString::from(format!("auto-off-{sec}")))
                            .flex_1()
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.auto_power_off_sec = sec;
                                this.run_command(
                                    format!("Auto Power Off → {label}"),
                                    move |c| c.set_auto_power_off(sec),
                                    cx,
                                );
                            }));
                        if selected { btn.primary() } else { btn }
                    },
                ))),
        );

        // Audio Prompts
        right_col = right_col.child(
            v_flex()
                .gap_2()
                .pt_2()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(pal.muted)
                        .child("Tone & Voice Prompts"),
                )
                .child(h_flex().gap_1p5().children(
                    [
                        AudioPromptMode::Off,
                        AudioPromptMode::TonesOnly,
                        AudioPromptMode::TonesAndVoice,
                    ]
                    .into_iter()
                    .map(|mode| {
                        let selected = self.state.audio_prompt_mode == mode;
                        let btn = Button::new(SharedString::from(format!("prompt-{mode:?}")))
                            .flex_1()
                            .small()
                            .label(mode.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.audio_prompt_mode = mode;
                                this.run_command(
                                    format!("Audio Prompts → {}", mode.label()),
                                    move |c| c.set_audio_prompt_mode(mode),
                                    cx,
                                );
                            }));
                        if selected { btn.primary() } else { btn }
                    }),
                )),
        );

        if caps.sidetone {
            let sidetone_levels = [(0u8, "Off"), (1, "Low"), (2, "Mid"), (3, "High")];
            right_col = right_col.child(
                v_flex()
                    .gap_2()
                    .pt_2()
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(pal.muted)
                            .child("Call Sidetone"),
                    )
                    .child(h_flex().gap_1p5().children(sidetone_levels.into_iter().map(
                        |(lvl, label)| {
                            let selected = self.state.sidetone == lvl;
                            let btn = Button::new(SharedString::from(format!("sidetone-{lvl}")))
                                .flex_1()
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.sidetone = lvl;
                                    this.run_command(
                                        format!("Sidetone → {label}"),
                                        move |c| c.set_sidetone(lvl),
                                        cx,
                                    );
                                }));
                            if selected { btn.primary() } else { btn }
                        },
                    ))),
            );
        }

        if content_w >= 680.0 {
            h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(left_col)
                .child(right_col)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(left_col)
                .child(right_col)
                .into_any_element()
        }
    }

    fn render_connections_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let sim_models = [
            (DeviceModel::Momentum5, "Over-Ear · Spatial + FW 6.21"),
            (DeviceModel::MomentumTrueWireless5, "Earbuds · aptX Lossless"),
            (DeviceModel::Momentum4, "Over-Ear · Classic FW 3.38"),
            (DeviceModel::AccentumPlus, "Over-Ear · Adaptive ANC"),
        ];

        let mut bt_card = self
            .card(pal)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(self.section_heading(
                        "Bluetooth RFCOMM Devices",
                        "Local BlueZ discovery — connects directly over GAIA v3 without cloud services",
                        pal,
                    ))
                    .child(
                        Button::new("scan-bt-btn")
                            .small()
                            .primary()
                            .label("Scan Devices")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.scan_bluetooth(window, cx);
                            })),
                    ),
            );

        if self.discovered.is_empty() {
            bt_card = bt_card.child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(pal.canvas)
                    .border_1()
                    .border_color(pal.border.opacity(0.6))
                    .text_xs()
                    .text_color(pal.muted)
                    .child("No paired or connected Bluetooth devices found via bluetoothctl. Pair your Sennheiser headset in system Bluetooth settings, then click Scan Devices."),
            );
        } else {
            for dev in &self.discovered {
                let mac = dev.mac.clone();
                bt_card = bt_card.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(if dev.is_likely_sennheiser {
                            pal.anc_cyan.opacity(0.45)
                        } else {
                            pal.border
                        })
                        .bg(pal.card_elevated.opacity(0.65))
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(pal.fg)
                                                .child(dev.name.clone()),
                                        )
                                        .when(dev.is_likely_sennheiser, |el| {
                                            el.child(Tag::primary().small().child("Sennheiser"))
                                        })
                                        .when(dev.connected, |el| {
                                            el.child(Tag::success().small().child("Connected"))
                                        }),
                                )
                                .child(div().text_xs().text_color(pal.muted).child(dev.mac.clone())),
                        )
                        .child(
                            Button::new(SharedString::from(format!("connect-{mac}")))
                                .small()
                                .primary()
                                .label("Connect")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.connect_bluetooth(mac.clone(), window, cx);
                                })),
                        ),
                );
            }
        }

        let mut sim_tiles: Vec<AnyElement> = sim_models
            .into_iter()
            .map(|(model, desc)| {
                let active = self.state.simulated && self.state.model == model;
                div()
                    .id(SharedString::from(format!("sim-card-{model:?}")))
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .cursor_pointer()
                    .p_3()
                    .rounded_xl()
                    .border_1()
                    .border_color(if active {
                        pal.transp_amber.opacity(0.75)
                    } else {
                        pal.border
                    })
                    .bg(if active {
                        pal.transp_amber.opacity(0.12)
                    } else {
                        pal.card_elevated.opacity(0.6)
                    })
                    .hover(|s| s.bg(pal.transp_amber.opacity(0.16)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.connect_simulator(model, window, cx);
                    }))
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(if active { pal.transp_amber } else { pal.fg })
                                    .child(model.display_name()),
                            )
                            .child(div().text_xs().text_color(pal.muted).child(desc)),
                    )
                    .into_any_element()
            })
            .collect();

        let sim_grid: AnyElement = if content_w >= 700.0 {
            h_flex()
                .w_full()
                .gap_2p5()
                .children(sim_tiles)
                .into_any_element()
        } else {
            let row2 = sim_tiles.split_off(2);
            v_flex()
                .w_full()
                .gap_2()
                .child(h_flex().w_full().gap_2().children(sim_tiles))
                .child(h_flex().w_full().gap_2().children(row2))
                .into_any_element()
        };

        let sim_card = self
            .card(pal)
            .child(self.section_heading(
                "Virtual Headset Simulator",
                "Preview model-specific capabilities and UI layouts without physical hardware",
                pal,
            ))
            .child(sim_grid);

        let mut mp_card = self.card(pal).child(self.section_heading(
            "Headset Multipoint List",
            "Paired hosts reported by the headset (read-only for hardware safety)",
            pal,
        ));

        if self.state.paired_peers.is_empty() {
            mp_card = mp_card.child(
                div()
                    .text_xs()
                    .text_color(pal.muted)
                    .child("No paired devices reported."),
            );
        } else {
            for peer in &self.state.paired_peers {
                mp_card = mp_card.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .py_2()
                        .border_b_1()
                        .border_color(pal.border.opacity(0.45))
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .text_color(pal.fg)
                                .child(peer.name.clone()),
                        )
                        .child(if peer.connected {
                            Tag::success().small().child("Active")
                        } else {
                            Tag::secondary().small().child("Paired")
                        }),
                );
            }
        }

        v_flex()
            .w_full()
            .gap_4()
            .child(bt_card)
            .child(sim_card)
            .child(mp_card)
    }
}

impl Render for SennheiserApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::from_theme(cx.theme(), self.dark_mode);
        let viewport_w = f32::from(window.viewport_size().width);
        let sidebar_w = if viewport_w < 920.0 { 208.0 } else { 236.0 };
        let content_w = (viewport_w - sidebar_w).max(320.0);

        h_flex()
            .size_full()
            .overflow_hidden()
            .bg(pal.canvas)
            .text_color(pal.fg)
            // Left Sidebar
            .child(self.render_sidebar(sidebar_w, pal, cx))
            // Right Main Workspace
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_hidden()
                    // Page Top Header
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .px_5()
                            .py_4()
                            .border_b_1()
                            .border_color(pal.border.opacity(0.7))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_semibold()
                                            .text_color(pal.fg)
                                            .child(self.nav.title()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.muted)
                                            .child(self.nav.subtitle()),
                                    ),
                            )
                            .when(content_w >= 540.0, |el| {
                                el.child(
                                    div()
                                        .max_w(px(230.0))
                                        .flex_shrink_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .px_3()
                                        .py_1()
                                        .rounded_full()
                                        .bg(pal.card)
                                        .border_1()
                                        .border_color(pal.border)
                                        .text_xs()
                                        .text_color(pal.muted)
                                        .child(self.state.transport_info.clone()),
                                )
                            }),
                    )
                    // Scrollable Content Area
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scrollbar()
                            .px_5()
                            .py_4()
                            .child(if self.is_busy && !self.state.connected && self.nav != NavSection::Connections {
                                self.render_loading_skeleton(content_w, pal)
                                    .into_any_element()
                            } else {
                                match self.nav {
                                    NavSection::Overview => {
                                        self.render_overview_page(content_w, pal, cx).into_any_element()
                                    }
                                    NavSection::NoiseControl => self
                                        .render_noise_control_page(content_w, pal, cx)
                                        .into_any_element(),
                                    NavSection::Equalizer => self
                                        .render_equalizer_page(content_w, pal, cx)
                                        .into_any_element(),
                                    NavSection::Controls => {
                                        self.render_controls_page(content_w, pal, cx).into_any_element()
                                    }
                                    NavSection::Connections => self
                                        .render_connections_page(content_w, pal, cx)
                                        .into_any_element(),
                                }
                            }),
                    )
                    // Slim Status Bar
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .px_5()
                            .py_2()
                            .border_t_1()
                            .border_color(pal.border.opacity(0.7))
                            .bg(pal.sidebar)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(if self.is_error_status {
                                                pal.danger_red
                                            } else {
                                                pal.good_emerald
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_xs()
                                            .text_color(if self.is_error_status {
                                                pal.danger_red
                                            } else {
                                                pal.muted
                                            })
                                            .child(self.status_message.clone()),
                                    ),
                            )
                            .when(content_w >= 480.0, |el| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(pal.muted)
                                        .child("Local RFCOMM · No Telemetry"),
                                )
                            }),
                    ),
            )
    }
}
