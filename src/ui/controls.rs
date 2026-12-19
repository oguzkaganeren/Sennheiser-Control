use super::*;

impl SennheiserApp {
    #[allow(clippy::too_many_arguments)]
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
            .min_w_0()
            .justify_between()
            .items_center()
            .gap_3()
            .py_2p5()
            .border_b_1()
            .border_color(pal.border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_medium().text_color(pal.fg).child(title))
                    .child(div().text_xs().text_color(pal.muted).child(desc)),
            )
            .child(
                div().flex_shrink_0().child(
                    Switch::new(id)
                        .checked(checked)
                        .on_change(cx.listener(on_change)),
                ),
            )
    }

    pub(super) fn render_controls_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let caps = self.state.capabilities.clone();

        let mut left_col = self.glass_card(pal).flex_1().child(self.section_heading(
            t(lang, "Sensors & Gestures", "Sensörler & Hareketler"),
            t(
                lang,
                "Touch surfaces, wear detection, and battery longevity",
                "Dokunmatik yüzeyler, takma algılama ve pil ömrü",
            ),
            pal,
        ));

        if caps.touch_controls {
            left_col = left_col.child(self.render_toggle_row(
                "touch-controls-sw",
                t(lang, "Touch Controls", "Dokunmatik Kontroller"),
                t(
                    lang,
                    "Enable earcup / earbud touch gestures",
                    "Kulaklık dokunmatik hareketlerini etkinleştir",
                ),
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
                t(lang, "On-Head Detection", "Takma Algılama"),
                t(
                    lang,
                    "Detect when headset is worn or removed",
                    "Kulaklığın takıldığını veya çıkarıldığını algıla",
                ),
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
                t(lang, "Smart Pause", "Akıllı Duraklatma"),
                t(
                    lang,
                    "Pause media automatically when removed",
                    "Çıkarıldığında medyayı otomatik duraklat",
                ),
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
                t(lang, "Battery Protection (80%)", "Pil Koruması (%80)"),
                t(
                    lang,
                    "Limit max charge to preserve battery health",
                    "Pil sağlığını korumak için maksimum şarjı sınırla",
                ),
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

        let mut right_col = self.glass_card(pal).flex_1().child(self.section_heading(
            t(lang, "Calls, Power & Prompts", "Çağrılar, Güç & Uyarılar"),
            t(
                lang,
                "Call comfort, sidetone, standby timer, and voice prompts",
                "Çağrı konforu, kendi sesini duyma, bekleme süresi ve sesli uyarılar",
            ),
            pal,
        ));

        if caps.auto_answer {
            right_col = right_col.child(self.render_toggle_row(
                "auto-answer-sw",
                t(lang, "Auto-Answer Calls", "Çağrıları Otomatik Yanıtla"),
                t(
                    lang,
                    "Answer incoming calls when putting on headset",
                    "Kulaklığı takınca gelen çağrıları otomatik yanıtla",
                ),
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
                t(lang, "Comfort Calls", "Konforlu Çağrılar"),
                t(
                    lang,
                    "Natural vocal soundstage during calls",
                    "Çağrı sırasında doğal ses sahnesi",
                ),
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

        let auto_off_options = [
            (0u16, t(lang, "Never", "Asla")),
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
                        .child(t(lang, "Auto Power Off", "Otomatik Kapanma")),
                )
                .child(h_flex().flex_wrap().gap_1p5().children(
                    auto_off_options.into_iter().map(|(sec, label)| {
                        let selected = self.state.auto_power_off_sec == sec;
                        self.pill_button(
                            SharedString::from(format!("auto-off-{sec}")),
                            label,
                            selected,
                            false,
                            pal,
                            move |this, _, _, cx| {
                                this.state.auto_power_off_sec = sec;
                                this.run_command(
                                    format!("Auto Power Off → {label}"),
                                    move |c| c.set_auto_power_off(sec),
                                    cx,
                                );
                            },
                            cx,
                        )
                    }),
                )),
        );

        right_col = right_col.child(
            v_flex()
                .gap_2()
                .pt_2()
                .child(
                    div()
                        .text_xs()
                        .font_medium()
                        .text_color(pal.muted)
                        .child(t(lang, "Tone & Voice Prompts", "Ton & Sesli Uyarılar")),
                )
                .child(h_flex().flex_wrap().gap_1p5().children(
                    [
                        AudioPromptMode::Off,
                        AudioPromptMode::TonesOnly,
                        AudioPromptMode::TonesAndVoice,
                    ]
                    .into_iter()
                    .map(|mode| {
                        let selected = self.state.audio_prompt_mode == mode;
                        self.pill_button(
                            SharedString::from(format!("prompt-{mode:?}")),
                            mode.label(),
                            selected,
                            false,
                            pal,
                            move |this, _, _, cx| {
                                this.state.audio_prompt_mode = mode;
                                this.run_command(
                                    format!("Audio Prompts → {}", mode.label()),
                                    move |c| c.set_audio_prompt_mode(mode),
                                    cx,
                                );
                            },
                            cx,
                        )
                    }),
                )),
        );

        if caps.sidetone {
            let sidetone_levels = [
                (0u8, t(lang, "Off", "Kapalı")),
                (1, t(lang, "Low", "Düşük")),
                (2, t(lang, "Mid", "Orta")),
                (3, t(lang, "High", "Yüksek")),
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
                            .child(t(lang, "Call Sidetone", "Çağrı Yan Sesi (Sidetone)")),
                    )
                    .child(h_flex().flex_wrap().gap_1p5().children(
                        sidetone_levels.into_iter().map(|(lvl, label)| {
                            let selected = self.state.sidetone == lvl;
                            self.pill_button(
                                SharedString::from(format!("sidetone-{lvl}")),
                                label,
                                selected,
                                false,
                                pal,
                                move |this, _, _, cx| {
                                    this.state.sidetone = lvl;
                                    this.run_command(
                                        format!("Sidetone → {label}"),
                                        move |c| c.set_sidetone(lvl),
                                        cx,
                                    );
                                },
                                cx,
                            )
                        }),
                    )),
            );
        }

        let notifications_on = self.notifier.is_enabled();
        let auto_reconnect_on = self.settings.auto_reconnect;
        let autostart_on = self.autostart_enabled;
        let auto_mic_on = self.settings.auto_mic_transparency;
        let auto_profiles_on = self.settings.auto_app_profiles;
        let schedule_on = self.settings.schedule_enabled;
        let pw_summary = if !self.pipewire.available {
            "PipeWire (pw-dump) not detected".to_string()
        } else {
            let apps = if self.pipewire.active_playback_apps.is_empty() {
                "No active audio apps".to_string()
            } else {
                format!("Apps: {}", self.pipewire.active_playback_apps.join(", "))
            };
            let mic = if self.pipewire.mic_active {
                "Mic: Active"
            } else {
                "Mic: Idle"
            };
            let codec = self
                .pipewire
                .formatted_codec()
                .map(|c| format!("Codec: {c}"))
                .unwrap_or_else(|| "Codec: —".to_string());
            format!("{apps} · {mic} · {codec}")
        };

        // Standalone card (not nested in a column card), stacked under the shorter left column.
        let desktop_card = self.glass_card(pal)
                .child(self.section_heading(
                    t(lang, "Desktop Integration", "Masaüstü Entegrasyonu"),
                    t(
                        lang,
                        "Notifications, auto-reconnect, autostart, and PipeWire automation",
                        "Bildirimler, otomatik yeniden bağlanma, başlangıç ve PipeWire otomasyonu",
                    ),
                    pal,
                ))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(pal.card_sunken)
                        .border_1()
                        .border_color(pal.border)
                        .text_xs()
                        .text_color(pal.muted)
                        .child(pw_summary),
                )
                .child(self.render_toggle_row(
                    "desktop-notifications",
                    t(lang, "Desktop Notifications", "Masaüstü Bildirimleri"),
                    t(
                        lang,
                        "Send alerts via D-Bus notifications when hardware state changes",
                        "Donanım durumu değiştiğinde D-Bus üzerinden bildirim gönder",
                    ),
                    notifications_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.notifier.set_enabled(checked);
                        this.settings.notifications_enabled = checked;
                        let _ = save_settings(&this.settings);
                        this.status_message = if checked {
                            "Desktop notifications enabled".into()
                        } else {
                            "Desktop notifications muted".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ))
                .child(self.render_toggle_row(
                    "auto-reconnect",
                    t(lang, "Auto-Reconnect", "Otomatik Yeniden Bağlan"),
                    t(
                        lang,
                        "Connect automatically when a paired headset appears on BlueZ",
                        "Eşleşmiş kulaklık BlueZ'da göründüğünde otomatik bağlan",
                    ),
                    auto_reconnect_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.settings.auto_reconnect = checked;
                        let _ = save_settings(&this.settings);
                        this.status_message = if checked {
                            "Auto-reconnect enabled".into()
                        } else {
                            "Auto-reconnect disabled".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ))
                .child(self.render_toggle_row(
                    "autostart-login",
                    t(lang, "Launch on Login", "Girişte Başlat"),
                    t(
                        lang,
                        "Write XDG autostart desktop entry (~/.config/autostart/)",
                        "XDG başlangıç kaydı oluştur (~/.config/autostart/)",
                    ),
                    autostart_on,
                    pal,
                    |this, &checked, _, cx| {
                        match set_autostart(checked) {
                            Ok(()) => {
                                this.autostart_enabled = checked;
                                this.status_message = if checked {
                                    "Autostart enabled".into()
                                } else {
                                    "Autostart disabled".into()
                                };
                                this.is_error_status = false;
                            }
                            Err(err) => {
                                this.status_message = format!("Autostart update failed: {err}");
                                this.is_error_status = true;
                            }
                        }
                        cx.notify();
                    },
                    cx,
                ))
                .child(self.render_toggle_row(
                    "auto-mic-transparency",
                    t(lang, "Auto Transparency on Mic", "Mikrofonda Otomatik Şeffaflık"),
                    t(
                        lang,
                        "Switch to Transparency during calls and restore afterward",
                        "Çağrıda Şeffaflık moduna geç ve sonrasında eski moda dön",
                    ),
                    auto_mic_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.settings.auto_mic_transparency = checked;
                        let _ = save_settings(&this.settings);
                        this.status_message = if checked {
                            "Auto Transparency on Mic enabled".into()
                        } else {
                            "Auto Transparency on Mic disabled".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ))
                .child(self.render_toggle_row(
                    "auto-app-profiles",
                    t(lang, "Per-App Audio Profiles", "Uygulamaya Özel Profiller"),
                    t(
                        lang,
                        "Apply EQ/ANC rules for active PipeWire apps",
                        "Aktif PipeWire uygulamaları için EQ/ANC kuralları uygula",
                    ),
                    auto_profiles_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.settings.auto_app_profiles = checked;
                        let _ = save_settings(&this.settings);
                        this.status_message = if checked {
                            "Per-app audio profiles enabled".into()
                        } else {
                            "Per-app audio profiles disabled".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ))
                .when(auto_profiles_on, |el| {
                    let mut list = v_flex().w_full().gap_1p5().pb_2();
                    for (idx, rule) in self.settings.app_profiles.iter().enumerate() {
                        let mode_label = rule
                            .noise_mode
                            .as_deref()
                            .unwrap_or("keep");
                        let pattern = rule.app_pattern.clone();
                        list = list.child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(pal.card_sunken)
                                .border_1()
                                .border_color(pal.border)
                                .child(
                                    div()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(pal.fg)
                                        .child(pattern),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(self.pill_button(
                                            format!("app-rule-mode-{idx}").into(),
                                            mode_label.to_string(),
                                            rule.noise_mode.is_some(),
                                            false,
                                            pal,
                                            move |this, _, _, cx| {
                                                if let Some(r) =
                                                    this.settings.app_profiles.get_mut(idx)
                                                {
                                                    r.noise_mode =
                                                        match r.noise_mode.as_deref() {
                                                            None => Some("adaptive".into()),
                                                            Some("adaptive") => {
                                                                Some("custom".into())
                                                            }
                                                            Some("custom") => {
                                                                Some("transparency".into())
                                                            }
                                                            Some("transparency") => {
                                                                Some("off".into())
                                                            }
                                                            _ => None,
                                                        };
                                                    let _ = save_settings(&this.settings);
                                                    cx.notify();
                                                }
                                            },
                                            cx,
                                        ))
                                        .child(
                                            div()
                                                .id(("app-rule-del", idx))
                                                .cursor_pointer()
                                                .px_1p5()
                                                .text_xs()
                                                .text_color(pal.muted)
                                                .hover(|s| s.text_color(pal.danger))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if idx < this.settings.app_profiles.len() {
                                                        this.settings.app_profiles.remove(idx);
                                                        let _ = save_settings(&this.settings);
                                                        cx.notify();
                                                    }
                                                }))
                                                .child("×"),
                                        ),
                                ),
                        );
                    }
                    if self.settings.app_profiles.is_empty() {
                        list = list.child(self.pill_button(
                            "app-rules-reset".into(),
                            t(lang, "Restore Default Rules", "Varsayılan Kuralları Yükle"),
                            false,
                            false,
                            pal,
                            |this, _, _, cx| {
                                this.settings.app_profiles =
                                    crate::pipewire::default_app_profiles();
                                let _ = save_settings(&this.settings);
                                cx.notify();
                            },
                            cx,
                        ));
                    }
                    el.child(list)
                })
                .child(self.render_toggle_row(
                    "scheduled-anc",
                    t(lang, "Scheduled ANC Profiles", "Zamanlanmış ANC Profilleri"),
                    t(
                        lang,
                        "Switch ANC automatically by local time window",
                        "Yerel saat dilimine göre ANC modunu otomatik değiştir",
                    ),
                    schedule_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.settings.schedule_enabled = checked;
                        let _ = save_settings(&this.settings);
                        this.status_message = if checked {
                            "Scheduled ANC profiles enabled".into()
                        } else {
                            "Scheduled ANC profiles disabled".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ))
                .when(schedule_on, |el| {
                    let mut list = v_flex().w_full().gap_1p5().pb_2();
                    for (idx, rule) in self.settings.schedule_rules.iter().enumerate() {
                        let mut summary = format!(
                            "{} · {:02}:{:02}–{:02}:{:02}",
                            rule.name,
                            rule.start_hour,
                            rule.start_minute,
                            rule.end_hour,
                            rule.end_minute
                        );
                        if !rule.days.is_empty() {
                            let names = match lang {
                                Language::En => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
                                Language::Tr => ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"],
                            };
                            let day_labels: Vec<&str> = rule
                                .days
                                .iter()
                                .filter_map(|&d| names.get(usize::from(d)).copied())
                                .collect();
                            if !day_labels.is_empty() {
                                summary.push_str(&format!(" · {}", day_labels.join(",")));
                            }
                        }
                        if let Some(eq) = rule.eq_preset.as_deref()
                            && !eq.trim().is_empty()
                        {
                            summary.push_str(&format!(" · EQ: {}", eq.trim()));
                        }
                        let mode_label = rule.noise_mode.clone();
                        list = list.child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(pal.card_sunken)
                                .border_1()
                                .border_color(pal.border)
                                .child(div().text_xs().text_color(pal.fg).child(summary))
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(self.pill_button(
                                            format!("sched-rule-mode-{idx}").into(),
                                            mode_label,
                                            true,
                                            false,
                                            pal,
                                            move |this, _, _, cx| {
                                                if let Some(r) =
                                                    this.settings.schedule_rules.get_mut(idx)
                                                {
                                                    r.noise_mode = match r.noise_mode.as_str() {
                                                        "adaptive" => "custom".into(),
                                                        "custom" => "transparency".into(),
                                                        "transparency" => "off".into(),
                                                        _ => "adaptive".into(),
                                                    };
                                                    let _ = save_settings(&this.settings);
                                                    cx.notify();
                                                }
                                            },
                                            cx,
                                        ))
                                        .child(
                                            div()
                                                .id(("sched-rule-del", idx))
                                                .cursor_pointer()
                                                .px_1p5()
                                                .text_xs()
                                                .text_color(pal.muted)
                                                .hover(|s| s.text_color(pal.danger))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if idx < this.settings.schedule_rules.len() {
                                                        this.settings.schedule_rules.remove(idx);
                                                        let _ = save_settings(&this.settings);
                                                        cx.notify();
                                                    }
                                                }))
                                                .child("×"),
                                        ),
                                ),
                        );
                    }
                    if self.settings.schedule_rules.is_empty() {
                        list = list.child(self.pill_button(
                            "sched-rules-reset".into(),
                            t(
                                lang,
                                "Restore Default Schedule",
                                "Varsayılan Zamanlamayı Yükle",
                            ),
                            false,
                            false,
                            pal,
                            |this, _, _, cx| {
                                this.settings.schedule_rules =
                                    crate::scheduler::default_schedule_rules();
                                let _ = save_settings(&this.settings);
                                cx.notify();
                            },
                            cx,
                        ));
                    }
                    el.child(list)
                });

        // Read-only Firmware Status + Battery Health Sparkline + GAIA Packet Inspector
        let fw_status = crate::firmware::check_firmware(self.state.model, self.state.firmware);
        let fw_is_update = matches!(fw_status, crate::firmware::FirmwareStatus::UpdateAvailable { .. });
        let samples = &self.cached_battery_history;
        let stats = crate::history::compute_stats(samples);
        let recent_samples: Vec<u8> = samples
            .iter()
            .rev()
            .take(24)
            .rev()
            .map(|s| s.battery)
            .collect();
        let packets = crate::inspector::recent_packets_filtered(8, self.inspector_filter);

        let mut sparkline = h_flex()
            .w_full()
            .h(px(44.0))
            .items_end()
            .gap_1()
            .px_2()
            .py_1p5()
            .rounded_md()
            .bg(pal.card_sunken)
            .border_1()
            .border_color(pal.border);
        if recent_samples.is_empty() {
            sparkline = sparkline.items_center().child(
                div()
                    .text_xs()
                    .text_color(pal.muted)
                    .child(t(
                        lang,
                        "No hardware battery samples recorded yet.",
                        "Henüz donanım pil örneği kaydedilmedi.",
                    )),
            );
        } else {
            for pct in recent_samples {
                let h = (f32::from(pct.clamp(5, 100)) / 100.0) * 30.0;
                let color = if pct <= 20 { pal.danger } else { pal.amber };
                sparkline = sparkline.child(
                    div()
                        .flex_1()
                        .h(px(h))
                        .rounded_sm()
                        .bg(color.opacity(0.85)),
                );
            }
        }

        let stats_line = match (stats.drain_pct_per_hour, stats.estimated_hours_left) {
            (Some(rate), Some(eta)) => format!(
                "{} samples · Drain {rate:.1}%/h · ETA ~{eta:.1}h",
                stats.sample_count
            ),
            _ => format!("{} samples recorded", stats.sample_count),
        };

        let mut inspector_list = v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(pal.card_sunken)
            .border_1()
            .border_color(pal.border);
        if packets.is_empty() {
            inspector_list = inspector_list.child(
                div()
                    .text_xs()
                    .text_color(pal.muted)
                    .child("No GAIA frames captured yet."),
            );
        } else {
            for pkt in packets {
                let dir_color = match pkt.direction {
                    crate::inspector::PacketDirection::Tx => pal.amber,
                    crate::inspector::PacketDirection::Rx => pal.good,
                    crate::inspector::PacketDirection::Blocked => pal.danger,
                };
                inspector_list = inspector_list.child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_semibold()
                                .text_color(dir_color)
                                .child(pkt.direction.label()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(pal.fg)
                                .child(format!("0x{:04X}", pkt.command)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(pal.muted)
                                .child(pkt.note.unwrap_or(pkt.payload_hex)),
                        ),
                );
            }
        }

        let diagnostics_card = self
            .glass_card(pal)
            .child(self.section_heading(
                t(lang, "Diagnostics & Battery Health", "Tanılama & Pil Sağlığı"),
                t(
                    lang,
                    "Read-only firmware check, battery history, and GAIA packet log",
                    "Salt okunur firmware kontrolü, pil geçmişi ve GAIA paket kaydı",
                ),
                pal,
            ))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .child(
                        div()
                            .text_color(pal.muted)
                            .child(t(lang, "Firmware", "Firmware")),
                    )
                    .child(
                        div()
                            .font_medium()
                            .text_color(if fw_is_update { pal.amber } else { pal.good })
                            .child(fw_status.label_localized(lang)),
                    ),
            )
            .child(sparkline)
            .child(div().text_xs().text_color(pal.muted).child(stats_line))
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(pal.fg)
                            .child(t(lang, "GAIA Packet Inspector", "GAIA Paket İnceleyici")),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(self.pill_button(
                                "gaia-flt-all".into(),
                                t(lang, "All", "Tümü"),
                                self.inspector_filter.is_none(),
                                false,
                                pal,
                                |this, _, _, cx| {
                                    this.inspector_filter = None;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_button(
                                "gaia-flt-tx".into(),
                                "TX",
                                self.inspector_filter == Some(crate::inspector::PacketDirection::Tx),
                                false,
                                pal,
                                |this, _, _, cx| {
                                    this.inspector_filter =
                                        Some(crate::inspector::PacketDirection::Tx);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_button(
                                "gaia-flt-rx".into(),
                                "RX",
                                self.inspector_filter == Some(crate::inspector::PacketDirection::Rx),
                                false,
                                pal,
                                |this, _, _, cx| {
                                    this.inspector_filter =
                                        Some(crate::inspector::PacketDirection::Rx);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_button(
                                "gaia-flt-blk".into(),
                                "BLK",
                                self.inspector_filter
                                    == Some(crate::inspector::PacketDirection::Blocked),
                                false,
                                pal,
                                |this, _, _, cx| {
                                    this.inspector_filter =
                                        Some(crate::inspector::PacketDirection::Blocked);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(
                                div()
                                    .id("export-gaia-log")
                                    .cursor_pointer()
                                    .pl_1()
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .hover(|s| s.text_color(pal.fg))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        match crate::inspector::export_packets_json() {
                                            Ok(path) => {
                                                let p = path.display();
                                                this.status_message = match this.settings.language {
                                                    Language::En => {
                                                        format!("Exported GAIA log → {p}")
                                                    }
                                                    Language::Tr => {
                                                        format!("GAIA günlüğü dışa aktarıldı → {p}")
                                                    }
                                                };
                                                this.is_error_status = false;
                                            }
                                            Err(err) => {
                                                this.status_message = match this.settings.language {
                                                    Language::En => {
                                                        format!("GAIA export failed: {err}")
                                                    }
                                                    Language::Tr => {
                                                        format!("GAIA dışa aktarım hatası: {err}")
                                                    }
                                                };
                                                this.is_error_status = true;
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(t(lang, "Export", "Dışa Aktar")),
                            )
                            .child(
                                div()
                                    .id("clear-gaia-log")
                                    .cursor_pointer()
                                    .pl_1()
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .hover(|s| s.text_color(pal.fg))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        crate::inspector::clear_packets();
                                        cx.notify();
                                    }))
                                    .child(t(lang, "Clear", "Temizle")),
                            ),
                    ),
            )
            .child(inspector_list);

        if content_w >= 680.0 {
            h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_4()
                        .child(left_col)
                        .child(desktop_card),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_4()
                        .child(right_col)
                        .child(diagnostics_card),
                )
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(left_col)
                .child(right_col)
                .child(desktop_card)
                .child(diagnostics_card)
                .into_any_element()
        }
    }

}
