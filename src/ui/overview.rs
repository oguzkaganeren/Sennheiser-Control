use super::*;

impl SennheiserApp {
    pub(super) fn render_overview_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let caps = self.state.capabilities.clone();
        let active_mode = self.state.active_noise_mode();
        let is_earbuds = self.state.model.form_factor() == "True Wireless";
        let matched = match_preset(&self.presets, &self.state.eq_gains)
            .unwrap_or("Custom")
            .to_string();
        let fw_label = self
            .state
            .firmware
            .map(|f| format!("v{f}"))
            .unwrap_or_else(|| "v—".into());

        // Kopuz "Continue" Hero Card
        let hero_card = self
            .glass_card(pal)
            .p_5()
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap_4()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_4()
                            .min_w_0()
                            .flex_1()
                            .child(headset_emblem_sized(
                                is_earbuds,
                                pal.noise_accent(active_mode),
                                pal.fg,
                                60.0,
                            ))
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_medium()
                                            .text_color(pal.amber)
                                            .child(if self.state.simulated {
                                                t(lang, "Active Simulator", "Aktif Simülatör")
                                            } else {
                                                t(lang, "Connected Headset", "Bağlı Kulaklık")
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xl()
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
                                            .text_color(pal.muted)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(format!(
                                                "{} · {} · {fw_label}",
                                                self.state.model_id,
                                                self.state.model.form_factor()
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .flex_shrink_0()
                            .child(self.pill_button(
                                "hero-tune-eq".into(),
                                t(lang, "Tune EQ", "EQ Ayarla"),
                                true,
                                false,
                                pal,
                                |this, _, _, cx| {
                                    this.nav = NavSection::Equalizer;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_button(
                                "hero-sync".into(),
                                t(lang, "Refresh", "Yenile"),
                                false,
                                self.is_busy,
                                pal,
                                |this, _, window, cx| {
                                    this.refresh_state(window, cx);
                                },
                                cx,
                            )),
                    ),
            );

        // Kopuz Library 4-Stat Summary Row
        let battery_str = match (self.state.battery, self.state.charging) {
            (Some(p), true) => format!("{p}% ⚡"),
            (Some(p), false) => format!("{p}%"),
            (None, _) => "—%".into(),
        };
        let stat_row: AnyElement = if content_w >= 640.0 {
            h_flex()
                .w_full()
                .gap_3()
                .child(self.stat_card(
                    t(lang, "Battery", "Pil"),
                    battery_str,
                    if self.state.battery_protection {
                        t(lang, "80% cap active", "%80 sınırı aktif").into()
                    } else {
                        t(lang, "Standard charge", "Standart şarj").into()
                    },
                    if self.state.battery.unwrap_or(100) <= 20 {
                        pal.danger
                    } else {
                        pal.fg
                    },
                    pal,
                ))
                .child(self.stat_card(
                    t(lang, "Noise Mode", "Gürültü Modu"),
                    active_mode.label().into(),
                    format!("{} {}%", t(lang, "Blend", "Denge"), self.state.anc_level),
                    pal.amber,
                    pal,
                ))
                .child(self.stat_card(
                    t(lang, "EQ Profile", "EQ Profili"),
                    matched.clone(),
                    format!(
                        "{}-{} DSP",
                        self.state.eq_config.band_count,
                        t(lang, "band", "bant")
                    ),
                    pal.fg,
                    pal,
                ))
                .child(self.stat_card(
                    t(lang, "Audio Codec", "Ses Kodeki"),
                    self.state.codec.label().into(),
                    fw_label,
                    pal.fg,
                    pal,
                ))
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_2p5()
                .child(
                    h_flex()
                        .w_full()
                        .gap_2p5()
                        .child(self.stat_card(
                            "Battery",
                            battery_str,
                            "Headset".into(),
                            pal.fg,
                            pal,
                        ))
                        .child(self.stat_card(
                            "Noise Mode",
                            active_mode.label().into(),
                            format!("Blend {}%", self.state.anc_level),
                            pal.amber,
                            pal,
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap_2p5()
                        .child(self.stat_card(
                            "EQ Profile",
                            matched.clone(),
                            format!("{}-band", self.state.eq_config.band_count),
                            pal.fg,
                            pal,
                        ))
                        .child(self.stat_card(
                            "Audio Codec",
                            self.state.codec.label().into(),
                            fw_label,
                            pal.fg,
                            pal,
                        )),
                )
                .into_any_element()
        };

        let quick_presets: Vec<EqPreset> = self.presets.iter().take(5).cloned().collect();

        let eq_card = self
            .glass_card(pal)
            .flex_1()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(self.section_heading(
                        t(lang, "Sound & Equalizer", "Ses & Ekolayzer"),
                        t(
                            lang,
                            "Live hardware frequency response",
                            "Canlı donanım frekans eğrisi",
                        ),
                        pal,
                    ))
                    .child(
                        div()
                            .id("open-eq-link")
                            .cursor_pointer()
                            .text_xs()
                            .font_medium()
                            .text_color(pal.amber)
                            .hover(|s| s.opacity(0.8))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.nav = NavSection::Equalizer;
                                cx.notify();
                            }))
                            .child(t(lang, "Tune →", "Ayarla →")),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .rounded_lg()
                    .bg(pal.card_sunken)
                    .border_1()
                    .border_color(pal.border)
                    .child(eq_curve_canvas(
                        self.state.eq_gains.clone(),
                        self.state.eq_config.min_gain_db,
                        self.state.eq_config.max_gain_db,
                        pal.amber,
                        pal.border,
                        pal.muted.opacity(0.45),
                        self.state.sound_mode == SoundMode::Podcast,
                        116.0,
                    )),
            )
            .child(
                h_flex().w_full().flex_wrap().gap_1p5().children(
                    quick_presets.into_iter().map(|preset| {
                        let is_active = matched == preset.name;
                        let name = preset.name.clone();
                        self.pill_button(
                            SharedString::from(format!("ov-preset-{name}")),
                            name,
                            is_active,
                            false,
                            pal,
                            move |this, _, window, cx| {
                                this.apply_preset(preset.clone(), window, cx);
                            },
                            cx,
                        )
                    }),
                ),
            );

        let quick_controls_card = self
            .glass_card(pal)
            .flex_1()
            .child(self.section_heading(
                t(lang, "Quick Controls", "Hızlı Kontroller"),
                t(
                    lang,
                    "One-click hardware feature toggles",
                    "Tek tıkla donanım özellik anahtarları",
                ),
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
                                t(lang, "Bass Boost", "Bas Güçlendirme"),
                                t(lang, "Low-end warmth", "Alt frekans sıcaklığı"),
                                self.state.bass_boost,
                                pal.amber,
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
                                t(lang, "Touch Surface", "Dokunmatik Yüzey"),
                                t(lang, "Earcup gestures", "Kulaklık hareketleri"),
                                self.state.touch_controls_enabled,
                                pal.good,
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
                                    t(lang, "Immersive Audio", "Sarmalayıcı Ses"),
                                    t(lang, "3D soundstage", "3B ses sahnesi"),
                                    self.state.immersive_audio,
                                    pal.spatial,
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
                                    t(lang, "Smart Pause", "Akıllı Duraklatma"),
                                    t(lang, "Pause on take-off", "Çıkarınca duraklat"),
                                    self.state.smart_pause,
                                    pal.amber,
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
                                    t(lang, "80% Charge Cap", "%80 Şarj Sınırı"),
                                    t(lang, "Battery protection", "Pil koruması"),
                                    self.state.battery_protection,
                                    pal.good,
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
                                    t(lang, "On-Head Sensor", "Takma Sensörü"),
                                    t(lang, "Wear detection", "Takılı algılama"),
                                    self.state.on_head_detection,
                                    pal.good,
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
            .child(hero_card)
            .child(stat_row)
            .child(
                self.glass_card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(self.section_heading(
                                t(lang, "Noise Control", "Gürültü Kontrolü"),
                                t(
                                    lang,
                                    "Instant switching between isolation and ambient awareness",
                                    "Yalıtım ile ortam farkındalığı arasında anında geçiş",
                                ),
                                pal,
                            ))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2p5()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(pal.amber.opacity(0.14))
                                    .border_1()
                                    .border_color(pal.amber.opacity(0.32))
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(pal.amber)
                                    .child(active_mode.label()),
                            ),
                    )
                    .child(self.render_noise_mode_grid(
                        content_w,
                        caps.anc_adaptive,
                        [
                            t(
                                lang,
                                "Auto-adjusts to surroundings",
                                "Ortama otomatik uyum sağlar",
                            ),
                            t(lang, "Manual ANC blend level", "Manuel ANC denge seviyesi"),
                            t(
                                lang,
                                "Hear voices & environment",
                                "Sesleri & ortamı duyun",
                            ),
                            t(lang, "Passive isolation only", "Yalnızca pasif yalıtım"),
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
                                                .text_color(pal.muted)
                                                .child(t(lang, "Full ANC", "Tam ANC")),
                                        )
                                        .child(
                                            div()
                                                .font_semibold()
                                                .text_color(pal.amber)
                                                .child(format!(
                                                    "{} {lvl}%",
                                                    t(lang, "Balance", "Denge")
                                                )),
                                        )
                                        .child(
                                            div()
                                                .font_medium()
                                                .text_color(pal.muted)
                                                .child(t(
                                                    lang,
                                                    "Full Transparency",
                                                    "Tam Şeffaflık",
                                                )),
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

}
