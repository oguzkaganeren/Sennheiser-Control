mod connections;
mod controls;
mod eq_curve;
mod equalizer;
mod noise_control;
mod overview;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::dbus::{DbusHandle, ExternalCommand, SharedSnapshot, spawn_service};
use crate::desktop::{DesktopNotifier, send_switch_output_notification};
use crate::device::{HeadsetClient, HeadsetState, NoiseMode};
use crate::history::record_sample;
use crate::i18n::{Language, nav_subtitle, nav_title, t};
use crate::pipewire::{
    PipeWireAction, PipeWireAutomator, PipeWireSnapshot, query_pipewire_for_mac,
    set_default_audio_sink,
};
use crate::protocol::commands::{AntiWindMode, AudioPromptMode, SoundMode};
use crate::protocol::models::DeviceModel;
use crate::protocol::presets::{
    EqPreset, load_all_presets, match_preset, resample_gains, save_custom_presets,
};
use crate::scheduler::{ScheduleEvaluator, current_local_day_hm};
use crate::settings::{
    AppSettings, is_autostart_enabled, load_settings, save_settings, set_autostart,
};
use crate::transport::DiscoveredDevice;
use crate::transport::rfcomm::{RfcommTransport, discover_bluetooth_devices};
use crate::transport::simulator::SimulatedTransport;
use crate::tray::{TrayHandle, TrayState, spawn_tray};

use self::eq_curve::{ambient_backdrop, eq_curve_canvas, headset_emblem_sized};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavSection {
    Overview,
    NoiseControl,
    Equalizer,
    Controls,
    Connections,
}

impl NavSection {
    /// Initial tab, overridable via `SENNHEISER_CONTROL_TAB` (overview|noise|eq|controls|connections).
    fn from_env() -> Self {
        match std::env::var("SENNHEISER_CONTROL_TAB")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "noise" | "noise-control" | "anc" => Self::NoiseControl,
            "eq" | "equalizer" => Self::Equalizer,
            "controls" => Self::Controls,
            "connections" => Self::Connections,
            _ => Self::Overview,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::NoiseControl => "noise",
            Self::Equalizer => "eq",
            Self::Controls => "controls",
            Self::Connections => "connections",
        }
    }

    fn title_localized(self, lang: Language) -> &'static str {
        nav_title(lang, self.key())
    }

    fn subtitle_localized(self, lang: Language) -> &'static str {
        nav_subtitle(lang, self.key())
    }
}

/// Kopuz-inspired warm espresso & translucent glass palette with a single golden-amber accent.
#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    base: Hsla,
    chrome: Hsla,
    card: Hsla,
    card_elevated: Hsla,
    card_sunken: Hsla,
    border: Hsla,
    border_strong: Hsla,
    fg: Hsla,
    muted: Hsla,
    dim: Hsla,
    amber: Hsla,
    cta_bg: Hsla,
    cta_fg: Hsla,
    good: Hsla,
    danger: Hsla,
    spatial: Hsla,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                base: rgb(0x13100D).into(),
                chrome: hsla(30.0 / 360.0, 0.17, 0.075, 0.94),
                card: hsla(0.0, 0.0, 1.0, 0.045),
                card_elevated: hsla(0.0, 0.0, 1.0, 0.085),
                card_sunken: hsla(30.0 / 360.0, 0.25, 0.04, 0.42),
                border: hsla(0.0, 0.0, 1.0, 0.085),
                border_strong: hsla(0.0, 0.0, 1.0, 0.16),
                fg: rgb(0xF4F1EC).into(),
                muted: rgb(0xA39A90).into(),
                dim: rgb(0x70685F).into(),
                amber: rgb(0xE8B931).into(),
                cta_bg: rgb(0xEFECE8).into(),
                cta_fg: rgb(0x14100D).into(),
                good: rgb(0x22C55E).into(),
                danger: rgb(0xF43F5E).into(),
                spatial: rgb(0xA78BFA).into(),
            }
        } else {
            Self {
                dark: false,
                base: rgb(0xF6F3EE).into(),
                chrome: rgb(0xEFEBE4).into(),
                card: hsla(0.0, 0.0, 1.0, 0.78),
                card_elevated: hsla(0.0, 0.0, 1.0, 0.95),
                card_sunken: hsla(30.0 / 360.0, 0.18, 0.12, 0.045),
                border: hsla(30.0 / 360.0, 0.18, 0.14, 0.10),
                border_strong: hsla(30.0 / 360.0, 0.18, 0.14, 0.18),
                fg: rgb(0x1C1814).into(),
                muted: rgb(0x6B6258).into(),
                dim: rgb(0x8C8276).into(),
                amber: rgb(0xB8860B).into(),
                cta_bg: rgb(0x1C1814).into(),
                cta_fg: rgb(0xF6F3EE).into(),
                good: rgb(0x15803D).into(),
                danger: rgb(0xE11D48).into(),
                spatial: rgb(0x7C3AED).into(),
            }
        }
    }

    fn ambient_glows(&self, mode: NoiseMode) -> (Hsla, Hsla) {
        if self.dark {
            match mode {
                NoiseMode::AdaptiveAnc | NoiseMode::CustomAnc => {
                    (rgb(0x9E6E26).into(), rgb(0x523919).into())
                }
                NoiseMode::Transparency => (rgb(0xC28421).into(), rgb(0x6E4815).into()),
                NoiseMode::Off => (rgb(0x574B3F).into(), rgb(0x302821).into()),
            }
        } else {
            match mode {
                NoiseMode::AdaptiveAnc | NoiseMode::CustomAnc => {
                    (rgb(0xE5C68A).into(), rgb(0xEEDDBB).into())
                }
                NoiseMode::Transparency => (rgb(0xEAC57A).into(), rgb(0xF3DFB4).into()),
                NoiseMode::Off => (rgb(0xDDD6CC).into(), rgb(0xE8E2D8).into()),
            }
        }
    }

    fn noise_accent(&self, mode: NoiseMode) -> Hsla {
        match mode {
            NoiseMode::AdaptiveAnc | NoiseMode::CustomAnc | NoiseMode::Transparency => self.amber,
            NoiseMode::Off => self.muted,
        }
    }

    fn pill_bg(&self, active: bool) -> Hsla {
        if active {
            self.cta_bg
        } else {
            self.card_elevated
        }
    }

    fn pill_fg(&self, active: bool) -> Hsla {
        if active {
            self.cta_fg
        } else {
            self.fg
        }
    }
}

/// Applies Kopuz's warm espresso + golden-amber tokens directly onto gpui-kit's global theme
/// so native Sliders, Switches, and Buttons match the surrounding glass UI seamlessly.
fn apply_kopuz_theme(dark: bool, window: Option<&mut Window>, cx: &mut App) {
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);

    let pal = Palette::new(dark);
    let theme = Theme::global_mut(cx);
    theme.colors.background = pal.base;
    theme.colors.foreground = pal.fg;
    theme.colors.border = pal.border;
    theme.colors.primary = pal.cta_bg;
    theme.colors.primary_foreground = pal.cta_fg;
    theme.colors.primary_hover = pal.cta_bg.opacity(0.9);
    theme.colors.primary_active = pal.cta_bg.opacity(0.82);
    theme.colors.secondary = pal.card_elevated;
    theme.colors.secondary_foreground = pal.fg;
    theme.colors.secondary_hover = if dark {
        hsla(0.0, 0.0, 1.0, 0.13)
    } else {
        hsla(30.0 / 360.0, 0.18, 0.12, 0.08)
    };
    theme.colors.accent = pal.card_elevated;
    theme.colors.accent_foreground = pal.fg;
    theme.colors.muted = pal.card_sunken;
    theme.colors.muted_foreground = pal.muted;
    theme.colors.slider_bar = pal.amber;
    theme.colors.slider_thumb = pal.cta_bg;
    theme.colors.switch = pal.card_elevated;
    theme.colors.switch_thumb = pal.cta_bg;
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OutputSwitchPrompt {
    device_name: String,
    sink_id: u32,
    sink_name: String,
    current_default: String,
}

pub struct SennheiserApp {
    client: Arc<Mutex<Option<HeadsetClient>>>,
    state: HeadsetState,
    last_confirmed_state: HeadsetState,
    command_seq: u64,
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
    eq_history: Vec<Vec<f32>>,
    eq_drag_origin: Option<Vec<f32>>,
    eq_ab_inactive: Option<Vec<f32>>,
    eq_ab_slot: char,
    notifier: DesktopNotifier,
    settings: AppSettings,
    autostart_enabled: bool,
    dbus_handle: Option<DbusHandle>,
    tray_handle: Option<TrayHandle>,
    ext_tx: std::sync::mpsc::Sender<ExternalCommand>,
    allow_quit: Arc<AtomicBool>,
    output_switch_prompt: Option<OutputSwitchPrompt>,
    prompted_output_sink: Option<String>,
    pipewire: PipeWireSnapshot,
    pw_automator: PipeWireAutomator,
    schedule_eval: ScheduleEvaluator,
    cached_battery_history: Vec<crate::history::BatterySample>,
    inspector_filter: Option<crate::inspector::PacketDirection>,
    focus_handle: FocusHandle,
    _base_subscriptions: Vec<Subscription>,
    eq_subscriptions: Vec<Subscription>,
}

impl SennheiserApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = load_settings();
        let autostart_enabled = is_autostart_enabled();
        apply_kopuz_theme(settings.dark_mode, Some(window), cx);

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

        let (ext_tx, ext_rx) = std::sync::mpsc::channel::<ExternalCommand>();
        let preset_names: Vec<String> = presets.iter().map(|p| p.name.clone()).collect();
        let initial_snapshot = SharedSnapshot::from_state(&state, None, preset_names.clone());
        let initial_tray = TrayState::from_headset(&state, None, preset_names, None);
        let dbus_handle = spawn_service(initial_snapshot, ext_tx.clone());
        let tray_handle = spawn_tray(initial_tray, ext_tx.clone());
        let allow_quit = Arc::new(AtomicBool::new(false));
        let allow_quit_close = Arc::clone(&allow_quit);

        // Keep running in the system tray when the window close button is clicked.
        window.on_window_should_close(cx, move |window, _cx| {
            if allow_quit_close.load(Ordering::SeqCst) {
                true
            } else {
                window.minimize_window();
                false
            }
        });

        let mut app = Self {
            client,
            last_confirmed_state: state.clone(),
            command_seq: 0,
            state,
            nav: NavSection::from_env(),
            presets,
            discovered: Vec::new(),
            status_message: t(
                settings.language,
                "Scanning Bluetooth headsets...",
                "Bluetooth kulaklıklar taranıyor...",
            )
            .into(),
            is_error_status: false,
            is_busy: true,
            dark_mode: settings.dark_mode,
            anc_slider,
            transparency_slider,
            eq_sliders: Vec::new(),
            eq_history: Vec::new(),
            eq_drag_origin: None,
            eq_ab_inactive: None,
            eq_ab_slot: 'A',
            notifier: DesktopNotifier::new(settings.notifications_enabled),
            settings,
            autostart_enabled,
            dbus_handle,
            tray_handle,
            ext_tx,
            allow_quit,
            output_switch_prompt: None,
            prompted_output_sink: None,
            pipewire: PipeWireSnapshot::default(),
            pw_automator: PipeWireAutomator::default(),
            schedule_eval: ScheduleEvaluator::default(),
            cached_battery_history: crate::history::load_history(),
            inspector_filter: None,
            focus_handle: cx.focus_handle(),
            _base_subscriptions: base_subscriptions,
            eq_subscriptions: Vec::new(),
        };

        // Poll commands arriving from the system tray or D-Bus service.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150))
                    .await;
                let mut pending = Vec::new();
                while let Ok(cmd) = ext_rx.try_recv() {
                    pending.push(cmd);
                }
                if pending.is_empty() {
                    continue;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    for cmd in pending {
                        this.handle_external_command(cmd, window, cx);
                    }
                });
            }
        })
        .detach();

        app.rebuild_eq_sliders(cx);
        app.focus_handle.focus(window, cx);

        // Run Bluetooth discovery + RFCOMM handshake off the UI thread so the window opens instantly.
        let preferred_mac = app.settings.preferred_mac.clone();
        cx.spawn_in(window, async move |this, cx| {
            let bg = cx.background_executor().spawn(async move {
                let discovered = discover_bluetooth_devices();
                let (client_opt, state, status_message) =
                    Self::initial_connection(&discovered, preferred_mac.as_deref());
                (discovered, client_opt, state, status_message)
            });
            let (discovered, client_opt, state, status_message) = bg.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.discovered = discovered;
                *this.client.lock().unwrap_or_else(|e| e.into_inner()) = client_opt;
                this.apply_new_state(state, window, cx);
                this.status_message = status_message;
                this.is_error_status = false;
                this.is_busy = false;
                cx.notify();
            });
        })
        .detach();

        // Periodically check for newly connected Sennheiser headsets when Auto-Reconnect is enabled,
        // backing off exponentially (10s -> 20s -> 40s -> 60s) when attempts do not find hardware.
        cx.spawn_in(window, async move |this, cx| {
            let mut backoff_secs: u64 = 10;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(backoff_secs))
                    .await;

                let should_check = this
                    .update(cx, |this, _| {
                        if this.settings.auto_reconnect
                            && !this.is_busy
                            && (this.state.simulated || !this.state.connected)
                        {
                            Some(this.settings.preferred_mac.clone())
                        } else {
                            None
                        }
                    })
                    .ok()
                    .flatten();

                let Some(preferred_mac) = should_check else {
                    backoff_secs = 10;
                    continue;
                };

                let found = cx
                    .background_executor()
                    .spawn(async move {
                        let discovered = discover_bluetooth_devices();
                        let target = preferred_mac
                            .as_deref()
                            .and_then(|mac| {
                                discovered
                                    .iter()
                                    .find(|d| d.connected && d.mac.eq_ignore_ascii_case(mac))
                            })
                            .or_else(|| {
                                discovered
                                    .iter()
                                    .find(|d| d.connected && d.is_likely_sennheiser)
                            });

                        if let Some(dev) = target
                            && let Ok(transport) = RfcommTransport::connect(&dev.mac)
                        {
                            let mac = dev.mac.clone();
                            let mut client = HeadsetClient::new(Box::new(transport));
                            if let Ok(state) = client.read_full_state() {
                                return Some((discovered, mac, client, state));
                            }
                        }
                        None
                    })
                    .await;

                if let Some((discovered, mac, client, state)) = found {
                    backoff_secs = 10;
                    let _ = this.update_in(cx, |this, window, cx| {
                        let name = state.model.display_name();
                        this.discovered = discovered;
                        *this.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client);
                        this.apply_new_state(state, window, cx);
                        this.settings.preferred_mac = Some(mac.clone());
                        let _ = save_settings(&this.settings);
                        this.status_message = match this.settings.language {
                            Language::En => format!("Auto-reconnected to {name} ({mac})"),
                            Language::Tr => format!("{name} ({mac}) cihazına otomatik yeniden bağlanıldı"),
                        };
                        this.is_error_status = false;
                        cx.notify();
                    });
                } else {
                    backoff_secs = (backoff_secs * 2).min(60);
                }
            }
        })
        .detach();

        // Periodically poll PipeWire for active playback apps, mic activity, and BlueZ codec.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let target_mac = this
                    .update(cx, |this, _| this.settings.preferred_mac.clone())
                    .ok()
                    .flatten();
                let snap = cx
                    .background_executor()
                    .spawn(async move { query_pipewire_for_mac(target_mac.as_deref()) })
                    .await;

                let _ = this.update_in(cx, |this, window, cx| {
                    let current_eq = match_preset(&this.presets, &this.state.eq_gains);
                    let actions = this.pw_automator.evaluate_with_eq(
                        &snap,
                        this.state.active_noise_mode(),
                        current_eq,
                        this.settings.auto_mic_transparency,
                        this.settings.auto_app_profiles,
                        &this.settings.app_profiles,
                    );
                    this.evaluate_output_switch_prompt(&snap);
                    this.pipewire = snap;
                    if !actions.is_empty() && this.state.connected {
                        for action in actions {
                            match action {
                                PipeWireAction::SetNoiseMode { mode, reason } => {
                                    this.set_noise_mode(mode, cx);
                                    this.status_message = format!("{reason} → {}", mode.label());
                                }
                                PipeWireAction::SetEqPreset { preset, reason } => {
                                    if let Some(found) = this
                                        .presets
                                        .iter()
                                        .find(|p| p.name.eq_ignore_ascii_case(&preset))
                                        .cloned()
                                    {
                                        this.apply_preset(found, window, cx);
                                        this.status_message = format!("{reason} → EQ {preset}");
                                    }
                                }
                            }
                        }
                    }
                    cx.notify();
                });

                cx.background_executor()
                    .timer(std::time::Duration::from_secs(4))
                    .await;
            }
        })
        .detach();

        // Periodically evaluate scheduled ANC rules (every 30s).
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let _ = this.update_in(cx, |this, window, cx| {
                    if !this.state.connected {
                        return;
                    }
                    let (weekday, hour, minute) = current_local_day_hm();
                    if let Some(matched) = this.schedule_eval.evaluate_at(
                        this.settings.schedule_enabled,
                        &this.settings.schedule_rules,
                        weekday,
                        hour,
                        minute,
                    ) {
                        this.set_noise_mode(matched.noise_mode, cx);
                        if let Some(preset_name) = matched.eq_preset
                            && let Some(preset) = this
                                .presets
                                .iter()
                                .find(|p| p.name.eq_ignore_ascii_case(&preset_name))
                                .cloned()
                        {
                            this.apply_preset(preset, window, cx);
                        }
                        let name = matched.rule_name;
                        let mode_label = matched.noise_mode.label();
                        this.status_message = match this.settings.language {
                            Language::En => format!("Schedule '{name}' → {mode_label}"),
                            Language::Tr => format!("Zamanlayıcı '{name}' → {mode_label}"),
                        };
                    }
                });
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(30))
                    .await;
            }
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
                        if this.eq_drag_origin.is_none() {
                            this.eq_drag_origin = Some(this.state.eq_gains.clone());
                        }
                        let gain = (v.start() * 10.0).round() / 10.0;
                        if let Some(slot) = this.state.eq_gains.get_mut(band_idx) {
                            *slot = gain;
                        }
                        cx.notify();
                    }
                    SliderEvent::Release(v) => {
                        let gain = (v.start() * 10.0).round() / 10.0;
                        if let Some(origin) = this.eq_drag_origin.take() {
                            this.push_eq_history(origin);
                        }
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

    fn sync_external_surfaces(&self) {
        let matched = match_preset(&self.presets, &self.state.eq_gains);
        let preset_names: Vec<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        if let Some(ref dbus) = self.dbus_handle {
            dbus.update(&self.state, matched, preset_names.clone());
        }
        if let Some(ref tray) = self.tray_handle {
            let output_switch_target = self.output_switch_prompt.as_ref().map(|p| {
                (p.sink_id, p.sink_name.clone(), p.device_name.clone())
            });
            tray.update(TrayState::from_headset(
                &self.state,
                matched,
                preset_names,
                output_switch_target,
            ));
        }
    }

    fn handle_external_command(
        &mut self,
        cmd: ExternalCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match cmd {
            ExternalCommand::SetNoiseMode(mode) => self.set_noise_mode(mode, cx),
            ExternalCommand::CycleNoiseMode => {
                let next = match self.state.active_noise_mode() {
                    NoiseMode::AdaptiveAnc => NoiseMode::CustomAnc,
                    NoiseMode::CustomAnc => NoiseMode::Transparency,
                    NoiseMode::Transparency => NoiseMode::Off,
                    NoiseMode::Off => NoiseMode::AdaptiveAnc,
                };
                self.set_noise_mode(next, cx);
            }
            ExternalCommand::SetEqPreset(name) => {
                if let Some(found) = self
                    .presets
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                    .cloned()
                {
                    self.apply_preset(found, window, cx);
                }
            }
            ExternalCommand::SetBassBoost(enabled) => {
                self.state.bass_boost = enabled;
                self.run_command(
                    format!("Bass Boost → {}", if enabled { "On" } else { "Off" }),
                    move |c| c.set_bass_boost(enabled),
                    cx,
                );
            }
            ExternalCommand::SetSpatialAudio(enabled) => {
                if self.state.capabilities.spatial_audio {
                    self.state.immersive_audio = enabled;
                    self.run_command(
                        format!("Spatial Audio → {}", if enabled { "On" } else { "Off" }),
                        move |c| c.set_immersive_audio(enabled),
                        cx,
                    );
                }
            }
            ExternalCommand::SetDefaultOutput { sink_id, sink_name } => {
                self.switch_default_output(sink_id, sink_name, cx);
            }
            ExternalCommand::ShowWindow => {
                window.activate_window();
            }
            ExternalCommand::Refresh => self.refresh_state(window, cx),
            ExternalCommand::Quit => {
                self.allow_quit.store(true, Ordering::SeqCst);
                cx.quit();
            }
        }
    }

    fn connected_mac(&self) -> Option<String> {
        if let Some(mac) = self.settings.preferred_mac.as_deref()
            && self
                .discovered
                .iter()
                .any(|d| d.connected && d.mac.eq_ignore_ascii_case(mac))
        {
            return Some(mac.to_ascii_uppercase());
        }
        self.discovered
            .iter()
            .find(|d| d.connected && d.is_likely_sennheiser)
            .map(|d| d.mac.to_ascii_uppercase())
            .or_else(|| self.settings.preferred_mac.as_ref().map(|m| m.to_ascii_uppercase()))
    }

    fn evaluate_output_switch_prompt(&mut self, snap: &PipeWireSnapshot) {
        if !snap.available {
            return;
        }
        let target_mac = self.connected_mac();
        let Some(sink) = snap.find_sennheiser_sink(target_mac.as_deref()) else {
            let changed = self.output_switch_prompt.take().is_some();
            self.prompted_output_sink = None;
            if changed {
                self.sync_external_surfaces();
            }
            return;
        };

        let is_default = snap
            .default_sink_name
            .as_deref()
            .is_some_and(|d| d == sink.name);
        if is_default {
            let changed = self.output_switch_prompt.take().is_some();
            self.prompted_output_sink = Some(sink.name.clone());
            if changed {
                self.sync_external_surfaces();
            }
            return;
        }

        if self.prompted_output_sink.as_deref() == Some(sink.name.as_str()) {
            return;
        }

        let device_name = if self.state.connected && !self.state.simulated {
            self.state.model.display_name().to_string()
        } else {
            sink.description.clone()
        };
        let current_default = snap
            .default_sink_description()
            .unwrap_or("—")
            .to_string();
        let sink_id = sink.id;
        let sink_name = sink.name.clone();
        let prompt = OutputSwitchPrompt {
            device_name: device_name.clone(),
            sink_id,
            sink_name: sink_name.clone(),
            current_default: current_default.clone(),
        };

        let (title, body, switch_label, open_label) = match self.settings.language {
            Language::En => (
                format!("{device_name} is not default output"),
                format!(
                    "Current output: {current_default}. Switch default audio output to {device_name}?"
                ),
                "Set as Default".to_string(),
                "Open App".to_string(),
            ),
            Language::Tr => (
                format!("{device_name} varsayılan ses çıkışı değil"),
                format!(
                    "Mevcut çıkış: {current_default}. Varsayılan ses çıkışını {device_name} olarak değiştirmek ister misiniz?"
                ),
                "Varsayılan Yap".to_string(),
                "Uygulamayı Aç".to_string(),
            ),
        };

        self.prompted_output_sink = Some(sink_name.clone());
        self.output_switch_prompt = Some(prompt);
        self.sync_external_surfaces();

        send_switch_output_notification(
            title,
            body,
            switch_label,
            open_label,
            sink_id,
            sink_name,
            self.ext_tx.clone(),
        );
    }

    fn maybe_prompt_default_output(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target_mac = self.connected_mac();
        cx.spawn_in(window, async move |this, cx| {
            let mac_q = target_mac.clone();
            let snap = cx
                .background_executor()
                .spawn(async move { query_pipewire_for_mac(mac_q.as_deref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.evaluate_output_switch_prompt(&snap);
                this.pipewire = snap;
                cx.notify();
            });
        })
        .detach();
    }

    fn switch_default_output(
        &mut self,
        sink_id: u32,
        sink_name: String,
        cx: &mut Context<Self>,
    ) {
        let lang = self.settings.language;
        let device_name = self
            .output_switch_prompt
            .as_ref()
            .map(|p| p.device_name.clone())
            .unwrap_or_else(|| self.state.model.display_name().to_string());
        self.output_switch_prompt = None;
        self.sync_external_surfaces();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { set_default_audio_sink(sink_id, &sink_name) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.status_message = match lang {
                            Language::En => {
                                format!("Default audio output switched to {device_name}")
                            }
                            Language::Tr => {
                                format!("Varsayılan ses çıkışı {device_name} olarak değiştirildi")
                            }
                        };
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        this.status_message = match lang {
                            Language::En => format!("Failed to switch audio output: {err}"),
                            Language::Tr => format!("Ses çıkışı değiştirilemedi: {err}"),
                        };
                        this.is_error_status = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_output_switch_popup(
        &self,
        prompt: &OutputSwitchPrompt,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let title = match lang {
            Language::En => format!("Switch audio output to {}?", prompt.device_name),
            Language::Tr => format!("Ses çıkışı {} olarak değiştirilsin mi?", prompt.device_name),
        };
        let subtitle = match lang {
            Language::En => format!(
                "Current default output is {}. Click below to route audio to your headset.",
                prompt.current_default
            ),
            Language::Tr => format!(
                "Mevcut varsayılan çıkış: {}. Sesi kulaklığınıza yönlendirmek için aşağıya tıklayın.",
                prompt.current_default
            ),
        };
        let switch_label = t(lang, "Set as Default", "Varsayılan Yap");
        let dismiss_label = t(lang, "Not Now", "Şimdi Değil");
        let sink_id = prompt.sink_id;
        let sink_name = prompt.sink_name.clone();

        div()
            .mx_6()
            .mb_3()
            .p_3p5()
            .rounded_xl()
            .border_1()
            .border_color(pal.amber.opacity(0.45))
            .bg(pal.card_elevated)
            .shadow_md()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.fg)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_shrink_0()
                            .child(
                                Button::new("dismiss-output-prompt")
                                    .label(dismiss_label)
                                    .small()
                                    .ghost()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.output_switch_prompt = None;
                                        this.sync_external_surfaces();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("switch-output-prompt")
                                    .label(switch_label)
                                    .small()
                                    .primary()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.switch_default_output(sink_id, sink_name.clone(), cx);
                                    })),
                            ),
                    ),
            )
    }

    fn apply_new_state(&mut self, state: HeadsetState, window: &mut Window, cx: &mut Context<Self>) {
        if state.connected && !state.simulated
            && let Some(level) = state.battery
        {
            record_sample(state.model.display_name(), level, state.charging);
            self.cached_battery_history = crate::history::load_history();
        }
        self.notifier.process(&state);

        let band_count_changed = self.eq_sliders.len() != state.eq_config.band_count;
        self.last_confirmed_state = state.clone();
        self.state = state;
        if band_count_changed {
            self.eq_history.clear();
            self.eq_drag_origin = None;
            self.eq_ab_inactive = None;
            self.eq_ab_slot = 'A';
            self.rebuild_eq_sliders(cx);
        }
        self.sync_sliders_from_state(window, cx);
        self.sync_external_surfaces();
        if self.state.connected && !self.state.simulated {
            self.maybe_prompt_default_output(window, cx);
        } else if !self.state.connected {
            self.output_switch_prompt = None;
            self.prompted_output_sink = None;
        }
    }

    fn initial_connection(
        discovered: &[DiscoveredDevice],
        preferred_mac: Option<&str>,
    ) -> (Option<HeadsetClient>, HeadsetState, String) {
        let target = preferred_mac
            .and_then(|mac| {
                discovered
                    .iter()
                    .find(|d| d.connected && d.mac.eq_ignore_ascii_case(mac))
            })
            .or_else(|| {
                discovered
                    .iter()
                    .find(|d| d.connected && d.is_likely_sennheiser)
            });
        if let Some(dev) = target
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
            "Simulator active (MOMENTUM 5) — open Connections to pair hardware.".into(),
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
        F: FnOnce(&mut HeadsetClient) -> Result<(), crate::transport::TransportError>
            + Send
            + 'static,
    {
        self.command_seq = self.command_seq.wrapping_add(1);
        let seq = self.command_seq;
        let client = Arc::clone(&self.client);

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut guard = client.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_mut() {
                        Some(client) => op(client),
                        None => Err(crate::transport::TransportError::Disconnected),
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        if seq == this.command_seq {
                            this.last_confirmed_state = this.state.clone();
                        }
                        this.status_message = ok_msg;
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        if seq == this.command_seq {
                            this.state = this.last_confirmed_state.clone();
                        }
                        this.status_message = match this.settings.language {
                            Language::En => format!("Command failed: {err}"),
                            Language::Tr => format!("Komut başarısız: {err}"),
                        };
                        this.is_error_status = true;
                    }
                }
                this.sync_external_surfaces();
                cx.notify();
            });
        })
        .detach();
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
        if !self.state.simulated
            && let Some(mac) = self.settings.preferred_mac.clone()
        {
            self.settings.record_device_noise_mode(&mac, mode);
            let _ = save_settings(&self.settings);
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
        self.status_message = t(
            self.settings.language,
            "Syncing headset state...",
            "Kulaklık durumu eşitleniyor...",
        )
        .into();
        self.is_error_status = false;
        cx.notify();

        let client = Arc::clone(&self.client);
        cx.spawn_in(window, async move |this, cx| {
            let read_res = cx
                .background_executor()
                .spawn(async move {
                    let mut guard = client.lock().unwrap_or_else(|e| e.into_inner());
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
                        this.status_message = match this.settings.language {
                            Language::En => format!("Synced {name}"),
                            Language::Tr => format!("{name} eşitlendi"),
                        };
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        this.status_message = match this.settings.language {
                            Language::En => format!("Refresh failed: {err}"),
                            Language::Tr => format!("Yenileme başarısız: {err}"),
                        };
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
                *self.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client);
                self.apply_new_state(state, window, cx);
                self.status_message = match self.settings.language {
                    Language::En => format!(
                        "Simulator switched to {} ({})",
                        model.display_name(),
                        model.form_factor()
                    ),
                    Language::Tr => format!(
                        "Simülatör {} ({}) modeline geçirildi",
                        model.display_name(),
                        model.form_factor()
                    ),
                };
                self.is_error_status = false;
            }
            Err(err) => {
                self.status_message = match self.settings.language {
                    Language::En => format!("Simulator error: {err}"),
                    Language::Tr => format!("Simülatör hatası: {err}"),
                };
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
        self.status_message = match self.settings.language {
            Language::En => format!("Connecting to {mac}..."),
            Language::Tr => format!("{mac} cihazına bağlanılıyor..."),
        };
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
                        *this.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client);
                        this.apply_new_state(state, window, cx);
                        this.settings.preferred_mac = Some(mac.clone());
                        let _ = save_settings(&this.settings);
                        this.status_message = match this.settings.language {
                            Language::En => format!("Connected to {name} ({mac})"),
                            Language::Tr => format!("{name} ({mac}) cihazına bağlanıldı"),
                        };
                        this.is_error_status = false;
                    }
                    Err(err) => {
                        this.status_message = match this.settings.language {
                            Language::En => format!("Bluetooth connection failed: {err}"),
                            Language::Tr => format!("Bluetooth bağlantısı başarısız: {err}"),
                        };
                        this.is_error_status = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scan_bluetooth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_message = t(
            self.settings.language,
            "Scanning Bluetooth devices...",
            "Bluetooth cihazları taranıyor...",
        )
        .into();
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
                this.status_message = match this.settings.language {
                    Language::En => format!("Discovered {count} Bluetooth device(s)"),
                    Language::Tr => format!("{count} Bluetooth cihaz bulundu"),
                };
                this.is_error_status = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn push_eq_history(&mut self, previous: Vec<f32>) {
        if self.state.eq_gains == previous {
            return;
        }
        if self.eq_history.last() == Some(&previous) {
            return;
        }
        self.eq_history.push(previous);
        if self.eq_history.len() > 20 {
            self.eq_history.remove(0);
        }
    }

    fn undo_eq(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prev) = self.eq_history.pop() else {
            return;
        };
        let band_count = self.state.eq_config.band_count;
        let gains = resample_gains(&prev, band_count);
        self.state.eq_gains = gains.clone();
        self.sync_sliders_from_state(window, cx);
        self.run_command(
            "EQ change undone".into(),
            move |c| c.apply_eq_curve(&gains),
            cx,
        );
    }

    fn toggle_eq_ab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let band_count = self.state.eq_config.band_count;
        let current = self.state.eq_gains.clone();
        let next = self
            .eq_ab_inactive
            .take()
            .map(|g| resample_gains(&g, band_count))
            .unwrap_or_else(|| vec![0.0; band_count]);
        self.eq_ab_inactive = Some(current);
        self.eq_ab_slot = if self.eq_ab_slot == 'A' { 'B' } else { 'A' };
        let slot = self.eq_ab_slot;
        self.state.eq_gains = next.clone();
        self.sync_sliders_from_state(window, cx);
        self.run_command(
            format!("EQ compare → Slot {slot}"),
            move |c| c.apply_eq_curve(&next),
            cx,
        );
    }

    fn apply_preset(&mut self, preset: EqPreset, window: &mut Window, cx: &mut Context<Self>) {
        let band_count = self.state.eq_config.band_count;
        let gains = resample_gains(&preset.gains, band_count);
        let prev = self.state.eq_gains.clone();
        self.state.eq_gains = gains.clone();
        self.push_eq_history(prev);
        self.sync_sliders_from_state(window, cx);
        let name = preset.name.clone();
        if !self.state.simulated
            && let Some(mac) = self.settings.preferred_mac.clone()
        {
            self.settings.record_device_eq_preset(&mac, &name);
            let _ = save_settings(&self.settings);
        }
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

    // ---- Kopuz Glass Primitives ----

    fn glass_card(&self, pal: Palette) -> Div {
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

    fn stat_card(&self, label: &'static str, value: String, sub: String, value_color: Hsla, pal: Palette) -> Div {
        v_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap_1()
            .px_3p5()
            .py_3()
            .rounded_lg()
            .border_1()
            .border_color(pal.border)
            .bg(pal.card)
            .child(div().text_xs().text_color(pal.muted).child(label))
            .child(
                div()
                    .text_base()
                    .font_semibold()
                    .text_color(value_color)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(value),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(pal.dim)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(sub),
            )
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

    #[allow(clippy::too_many_arguments)]
    fn pill_button(
        &self,
        id: SharedString,
        label: impl Into<SharedString>,
        active: bool,
        disabled: bool,
        pal: Palette,
        on_click: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .flex_shrink_0()
            .px_3()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(if active { pal.cta_bg } else { pal.border })
            .bg(pal.pill_bg(active))
            .text_xs()
            .font_medium()
            .text_color(pal.pill_fg(active))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(|s| {
                        s.bg(if active {
                            pal.cta_bg.opacity(0.88)
                        } else {
                            pal.border_strong
                        })
                    })
                    .on_click(cx.listener(on_click))
            })
            .when(disabled, |el| el.opacity(0.4))
            .child(label.into())
    }

    // ---- Kopuz Shell Chrome: Topbar, Sidebar, Bottom Dock ----

    fn render_topbar(&self, viewport_w: f32, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let conn_label = if self.state.simulated {
            "SIM"
        } else if self.state.connected {
            "BT"
        } else {
            "OFF"
        };
        let conn_dot = if self.state.simulated {
            pal.amber
        } else if self.state.connected {
            pal.good
        } else {
            pal.danger
        };

        h_flex()
            .w_full()
            .h(px(42.0))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_3()
            .px_4()
            .border_b_1()
            .border_color(pal.border)
            .bg(pal.chrome)
            // Left wordmark
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        div()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded_full()
                            .bg(pal.amber),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(pal.fg)
                            .child("Sennheiser Control"),
                    ),
            )
            // Center command-palette-style live device capsule (Kopuz signature!)
            .when(viewport_w >= 760.0, |el| {
                el.child(
                    h_flex()
                        .id("top-device-capsule")
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .px_3p5()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.card)
                        .max_w(px(360.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(pal.card_elevated))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.nav = NavSection::Connections;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(conn_dot),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_medium()
                                .text_color(pal.fg)
                                .whitespace_nowrap()
                                .child(self.state.local_name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.dim)
                                .whitespace_nowrap()
                                .child(format!("· {}", self.state.codec.label())),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(pal.card_elevated)
                                .text_xs()
                                .text_color(pal.muted)
                                .child("GAIA v3"),
                        ),
                )
            })
            // Right utility actions
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card)
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(conn_dot),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(pal.amber)
                                    .child(conn_label),
                            ),
                    )
                    .child(
                        div()
                            .id("top-sync-btn")
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card)
                            .text_xs()
                            .text_color(pal.fg)
                            .when(!self.is_busy, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(pal.card_elevated))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.refresh_state(window, cx);
                                    }))
                            })
                            .when(self.is_busy, |el| el.opacity(0.5))
                            .child(if self.is_busy { "Syncing…" } else { "Sync" }),
                    )
                    .child(
                        div()
                            .id("top-lang-btn")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card)
                            .text_xs()
                            .text_color(pal.muted)
                            .hover(|s| s.bg(pal.card_elevated).text_color(pal.fg))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.language = this.settings.language.toggled();
                                let _ = save_settings(&this.settings);
                                cx.notify();
                            }))
                            .child(self.settings.language.code()),
                    )
                    .child(
                        div()
                            .id("top-theme-btn")
                            .cursor_pointer()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(pal.border)
                            .bg(pal.card)
                            .text_xs()
                            .text_color(pal.muted)
                            .hover(|s| s.bg(pal.card_elevated).text_color(pal.fg))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dark_mode = !this.dark_mode;
                                this.settings.dark_mode = this.dark_mode;
                                let _ = save_settings(&this.settings);
                                apply_kopuz_theme(this.dark_mode, Some(window), cx);
                                cx.notify();
                            }))
                            .child(if self.dark_mode { "Light" } else { "Dark" }),
                    ),
            )
    }

    fn render_sidebar_nav_item(
        &self,
        section: NavSection,
        badge: Option<String>,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.nav == section;
        div()
            .id(SharedString::from(format!("nav-{section:?}")))
            .cursor_pointer()
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .bg(if active {
                pal.card_elevated
            } else {
                transparent_black()
            })
            .hover(|s| {
                s.bg(if active {
                    pal.card_elevated
                } else {
                    pal.card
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
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(5.0))
                                    .h(px(5.0))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(if active { pal.amber } else { pal.dim.opacity(0.45) }),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .text_color(if active { pal.fg } else { pal.muted })
                                    .whitespace_nowrap()
                                    .child(section.title_localized(self.settings.language)),
                            ),
                    )
                    .when_some(badge, |el, text| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(if active { pal.amber } else { pal.dim })
                                .whitespace_nowrap()
                                .child(text),
                        )
                    }),
            )
    }

    fn render_sidebar(&self, sidebar_w: f32, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let noise_mode = self.state.active_noise_mode();
        let accent = pal.noise_accent(noise_mode);
        let is_earbuds = self.state.model.form_factor() == "True Wireless";
        let battery_pct = self.state.battery.unwrap_or(0);
        let battery_color = if battery_pct <= 20 {
            pal.danger
        } else {
            pal.amber
        };
        let eq_badge = match_preset(&self.presets, &self.state.eq_gains)
            .unwrap_or("Custom")
            .to_string();
        let noise_badge = match noise_mode {
            NoiseMode::AdaptiveAnc => "Auto",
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

        v_flex()
            .w(px(sidebar_w))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .justify_between()
            .px_3()
            .py_3()
            .border_r_1()
            .border_color(pal.border)
            .bg(pal.chrome)
            .child(
                v_flex()
                    .gap_4()
                    // Primary Studio Navigation
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .px_2p5()
                                    .pb_1()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(pal.dim)
                                    .child("Studio"),
                            )
                            .child(self.render_sidebar_nav_item(NavSection::Overview, None, pal, cx))
                            .child(self.render_sidebar_nav_item(
                                NavSection::NoiseControl,
                                Some(noise_badge.into()),
                                pal,
                                cx,
                            ))
                            .child(self.render_sidebar_nav_item(
                                NavSection::Equalizer,
                                Some(eq_badge),
                                pal,
                                cx,
                            )),
                    )
                    // Hardware Navigation
                    .child(
                        v_flex()
                            .gap_0p5()
                            .pt_2()
                            .border_t_1()
                            .border_color(pal.border)
                            .child(
                                div()
                                    .px_2p5()
                                    .pb_1()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(pal.dim)
                                    .child("Hardware"),
                            )
                            .child(self.render_sidebar_nav_item(NavSection::Controls, None, pal, cx))
                            .child(self.render_sidebar_nav_item(
                                NavSection::Connections,
                                Some(conn_badge.into()),
                                pal,
                                cx,
                            )),
                    ),
            )
            // Bottom Pinned Active Headset Card (like Kopuz's Pinned Liked Music card)
            .child(if self.is_busy && !self.state.connected {
                v_flex()
                    .gap_2()
                    .p_2p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.card)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(Skeleton::new().w(px(36.0)).h(px(36.0)).rounded_full())
                            .child(
                                v_flex()
                                    .gap_1p5()
                                    .flex_1()
                                    .child(Skeleton::new().w(px(88.0)).h(px(11.0)).rounded_md())
                                    .child(Skeleton::new().secondary().w(px(62.0)).h(px(9.0)).rounded_md()),
                            ),
                    )
                    .child(Skeleton::new().w_full().h(px(4.0)).rounded_full())
                    .into_any_element()
            } else {
                v_flex()
                    .gap_2p5()
                    .p_2p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.card)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(headset_emblem_sized(is_earbuds, accent, pal.fg, 38.0))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(pal.fg)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(self.state.local_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.dim)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(format!("{} · {fw_label}", self.state.codec.label())),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .text_xs()
                                    .child(
                                        div()
                                            .text_color(pal.muted)
                                            .child(if self.state.charging { "Charging" } else { "Battery" }),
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
                                    .h(px(3.5))
                                    .rounded_full()
                                    .bg(pal.card_sunken)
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
                    .into_any_element()
            })
    }

    /// Persistent bottom transport-inspired control dock (Kopuz signature!).
    fn render_bottom_dock(&self, viewport_w: f32, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let is_earbuds = self.state.model.form_factor() == "True Wireless";
        let active_mode = self.state.active_noise_mode();
        let battery_pct = self.state.battery.unwrap_or(0);
        let anc_adaptive = self.state.capabilities.anc_adaptive;

        let mode_btns = [
            (NoiseMode::AdaptiveAnc, "Adaptive", !anc_adaptive),
            (NoiseMode::CustomAnc, "Custom", false),
            (NoiseMode::Transparency, "Ambient", false),
            (NoiseMode::Off, "Off", false),
        ];

        h_flex()
            .w_full()
            .h(px(58.0))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_4()
            .px_4()
            .border_t_1()
            .border_color(pal.border)
            .bg(pal.chrome)
            // Left: mini headset emblem + model + live status
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2p5()
                    .child(headset_emblem_sized(
                        is_earbuds,
                        pal.noise_accent(active_mode),
                        pal.fg,
                        32.0,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(pal.fg)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(self.state.local_name.clone()),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .w(px(5.0))
                                            .h(px(5.0))
                                            .rounded_full()
                                            .flex_shrink_0()
                                            .bg(if self.is_error_status {
                                                pal.danger
                                            } else {
                                                pal.good
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(if self.is_error_status {
                                                pal.danger
                                            } else {
                                                pal.muted
                                            })
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(self.status_message.clone()),
                                    ),
                            ),
                    ),
            )
            // Center: segmented quick Noise Control switcher
            .when(viewport_w >= 760.0, |el| {
                el.child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1()
                        .p_1()
                        .rounded_full()
                        .border_1()
                        .border_color(pal.border)
                        .bg(pal.card)
                        .children(mode_btns.into_iter().map(|(mode, label, disabled)| {
                            let selected = active_mode == mode;
                            div()
                                .id(SharedString::from(format!("dock-mode-{mode:?}")))
                                .px_2p5()
                                .py_1()
                                .rounded_full()
                                .bg(if selected {
                                    pal.card_elevated
                                } else {
                                    transparent_black()
                                })
                                .text_xs()
                                .font_medium()
                                .text_color(if selected { pal.amber } else { pal.muted })
                                .when(!disabled, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| s.text_color(pal.fg).bg(pal.card_elevated))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_noise_mode(mode, cx);
                                        }))
                                })
                                .when(disabled, |el| el.opacity(0.35))
                                .child(label)
                        })),
                )
            })
            // Right: slim golden battery meter + Local RFCOMM label
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_3()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(72.0))
                                    .h(px(3.5))
                                    .rounded_full()
                                    .bg(pal.card_elevated)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(f32::from(battery_pct) / 100.0))
                                            .rounded_full()
                                            .bg(if battery_pct <= 20 {
                                                pal.danger
                                            } else {
                                                pal.amber
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(pal.fg)
                                    .child(match self.state.battery {
                                        Some(p) => format!("{p}%"),
                                        None => "—%".into(),
                                    }),
                            ),
                    )
                    .when(viewport_w >= 900.0, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(pal.dim)
                                .whitespace_nowrap()
                                .child("Local RFCOMM"),
                        )
                    }),
            )
    }

    // ---- Shared Tiles ----

    fn render_noise_mode_tile(
        &self,
        mode: NoiseMode,
        desc: &'static str,
        disabled: bool,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.state.active_noise_mode() == mode;

        div()
            .id(SharedString::from(format!("mode-tile-{mode:?}")))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(if active {
                pal.amber.opacity(0.65)
            } else {
                pal.border
            })
            .bg(if active {
                pal.amber.opacity(0.11)
            } else {
                pal.card_sunken
            })
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(|s| {
                        s.bg(if active {
                            pal.amber.opacity(0.15)
                        } else {
                            pal.card_elevated
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_noise_mode(mode, cx);
                    }))
            })
            .when(disabled, |el| el.opacity(0.35))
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
                                    .text_color(if active { pal.amber } else { pal.fg })
                                    .child(mode.label()),
                            )
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(if active { pal.amber } else { pal.border_strong }),
                            ),
                    )
                    .child(div().text_xs().text_color(pal.muted).child(desc)),
            )
    }

    #[allow(clippy::too_many_arguments)]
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
            .rounded_lg()
            .border_1()
            .border_color(if active {
                accent.opacity(0.55)
            } else {
                pal.border
            })
            .bg(if active {
                accent.opacity(0.10)
            } else {
                pal.card_sunken
            })
            .hover(|s| {
                s.bg(if active {
                    accent.opacity(0.15)
                } else {
                    pal.card_elevated
                })
            })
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
                                        accent.opacity(0.22)
                                    } else {
                                        pal.card_elevated
                                    })
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(if active { accent } else { pal.dim })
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
        let mode_tile_skel = || Skeleton::new().flex_1().h(px(62.0)).rounded_lg();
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

        v_flex()
            .w_full()
            .gap_4()
            .child(
                self.glass_card(pal).child(
                    h_flex()
                        .items_center()
                        .gap_4()
                        .child(Skeleton::new().w(px(58.0)).h(px(58.0)).rounded_full())
                        .child(
                            v_flex()
                                .gap_2()
                                .flex_1()
                                .child(Skeleton::new().w(px(180.0)).h(px(18.0)).rounded_md())
                                .child(Skeleton::new().secondary().w(px(240.0)).h(px(12.0)).rounded_md()),
                        ),
                ),
            )
            .child(
                self.glass_card(pal)
                    .child(mode_grid)
                    .child(Skeleton::new().secondary().w_full().h(px(10.0)).rounded_full()),
            )
    }

    // ---- Pages ----

}

impl Render for SennheiserApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::new(self.dark_mode);
        let active_mode = self.state.active_noise_mode();
        let (glow, mid_glow) = pal.ambient_glows(active_mode);
        let viewport_w = f32::from(window.viewport_size().width);
        let sidebar_w = if viewport_w < 920.0 { 184.0 } else { 206.0 };
        let content_w = (viewport_w - sidebar_w).max(320.0);

        v_flex()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let mods = event.keystroke.modifiers;
                if !mods.control && !mods.platform {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "1" => {
                        this.nav = NavSection::Overview;
                        cx.notify();
                    }
                    "2" => {
                        this.nav = NavSection::NoiseControl;
                        cx.notify();
                    }
                    "3" => {
                        this.nav = NavSection::Equalizer;
                        cx.notify();
                    }
                    "4" => {
                        this.nav = NavSection::Controls;
                        cx.notify();
                    }
                    "5" => {
                        this.nav = NavSection::Connections;
                        cx.notify();
                    }
                    "r" | "R" => {
                        this.refresh_state(window, cx);
                    }
                    "z" | "Z"
                        if this.nav == NavSection::Equalizer && !this.eq_history.is_empty() =>
                    {
                        this.undo_eq(window, cx);
                    }
                    _ => {}
                }
            }))
            .bg(pal.base)
            .text_color(pal.fg)
            // Unified Kopuz Top Titlebar / Toolbar
            .child(self.render_topbar(viewport_w, pal, cx))
            // Center Workspace: Sidebar + Atmospheric Main Canvas
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_sidebar(sidebar_w, pal, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .overflow_hidden()
                            // Ambient Kopuz radial glow backdrop behind scrollable glass cards
                            .child(ambient_backdrop(glow, mid_glow, pal.base))
                            .child(
                                v_flex()
                                    .relative()
                                    .size_full()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .justify_between()
                                            .items_end()
                                            .gap_3()
                                            .px_6()
                                            .pt_5()
                                            .pb_3()
                                            .child(
                                                v_flex()
                                                    .gap_0p5()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .text_2xl()
                                                            .font_semibold()
                                                            .text_color(pal.fg)
                                                            .child(self.nav.title_localized(self.settings.language)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(pal.muted)
                                                            .child(self.nav.subtitle_localized(self.settings.language)),
                                                    ),
                                            ),
                                    )
                                    .when_some(
                                        self.output_switch_prompt.clone(),
                                        |this, prompt| {
                                            this.child(
                                                self.render_output_switch_popup(&prompt, pal, cx),
                                            )
                                        },
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_y_scrollbar()
                                            .px_6()
                                            .pb_6()
                                            .child(if self.is_busy
                                                && !self.state.connected
                                                && self.nav != NavSection::Connections
                                            {
                                                self.render_loading_skeleton(content_w, pal)
                                                    .into_any_element()
                                            } else {
                                                match self.nav {
                                                    NavSection::Overview => self
                                                        .render_overview_page(content_w, pal, cx)
                                                        .into_any_element(),
                                                    NavSection::NoiseControl => self
                                                        .render_noise_control_page(
                                                            content_w, pal, cx,
                                                        )
                                                        .into_any_element(),
                                                    NavSection::Equalizer => self
                                                        .render_equalizer_page(content_w, pal, cx)
                                                        .into_any_element(),
                                                    NavSection::Controls => self
                                                        .render_controls_page(content_w, pal, cx)
                                                        .into_any_element(),
                                                    NavSection::Connections => self
                                                        .render_connections_page(content_w, pal, cx)
                                                        .into_any_element(),
                                                }
                                            }),
                                    ),
                            ),
                    ),
            )
            // Persistent Bottom Control Dock
            .child(self.render_bottom_dock(viewport_w, pal, cx))
    }
}
