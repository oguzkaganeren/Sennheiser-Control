use super::*;

impl SennheiserApp {
    pub(super) fn render_equalizer_page(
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

        page = page.child(
            self.glass_card(pal)
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .child(self.section_heading(
                            "Parametric Equalizer Studio",
                            "Drag faders to sculpt your frequency response (0.5 dB precision)",
                            pal,
                        ))
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_shrink_0()
                                .child(self.pill_button(
                                    "eq-ab-btn".into(),
                                    if self.eq_ab_slot == 'A' {
                                        "Slot A ⇄ B"
                                    } else {
                                        "Slot B ⇄ A"
                                    },
                                    self.eq_ab_slot == 'B',
                                    eq_disabled,
                                    pal,
                                    |this, _, window, cx| {
                                        this.toggle_eq_ab(window, cx);
                                    },
                                    cx,
                                ))
                                .child(self.pill_button(
                                    "eq-undo-btn".into(),
                                    "Undo",
                                    false,
                                    eq_disabled || self.eq_history.is_empty(),
                                    pal,
                                    |this, _, window, cx| {
                                        this.undo_eq(window, cx);
                                    },
                                    cx,
                                ))
                                .child(self.pill_button(
                                    "save-custom-preset".into(),
                                    "+ Save Preset",
                                    false,
                                    eq_disabled,
                                    pal,
                                    |this, _, _, cx| {
                                        this.save_current_as_custom_preset(cx);
                                    },
                                    cx,
                                ))
                                .child(self.pill_button(
                                    "reset-eq-btn".into(),
                                    "Reset 0 dB",
                                    false,
                                    eq_disabled,
                                    pal,
                                    |this, _, window, cx| {
                                        let flat = EqPreset {
                                            name: "Neutral".into(),
                                            gains: vec![0.0; this.state.eq_config.band_count],
                                            builtin: true,
                                        };
                                        this.apply_preset(flat, window, cx);
                                    },
                                    cx,
                                )),
                        ),
                )
                // Sunken dark glass EQ curve viewport
                .child(
                    div()
                        .w_full()
                        .rounded_xl()
                        .bg(pal.card_sunken)
                        .border_1()
                        .border_color(pal.border)
                        .p_2()
                        .child(eq_curve_canvas(
                            self.state.eq_gains.clone(),
                            self.state.eq_config.min_gain_db,
                            self.state.eq_config.max_gain_db,
                            pal.amber,
                            pal.border,
                            pal.muted.opacity(0.45),
                            eq_disabled,
                            152.0,
                        )),
                )
                // Vertical Band Faders in recessed glass well
                .child(
                    h_flex()
                        .w_full()
                        .justify_around()
                        .items_center()
                        .py_4()
                        .px_2()
                        .rounded_xl()
                        .bg(pal.card_sunken)
                        .border_1()
                        .border_color(pal.border)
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
                                            pal.amber.opacity(0.16)
                                        } else {
                                            pal.card_elevated
                                        })
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(if active_gain {
                                            pal.amber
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
                                        .h(px(148.0))
                                        .flex()
                                        .justify_center()
                                        .child(Slider::new(slider).vertical().disabled(eq_disabled)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(pal.fg)
                                        .child(label),
                                )
                        })),
                )
                // Kopuz-style Pill Presets Row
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
                                    self.pill_button(
                                        SharedString::from(format!("preset-{name}")),
                                        name,
                                        is_active,
                                        eq_disabled,
                                        pal,
                                        move |this, _, window, cx| {
                                            this.apply_preset(preset.clone(), window, cx);
                                        },
                                        cx,
                                    )
                                }),
                            ),
                        ),
                ),
        );

        let mut bottom_row = if content_w >= 680.0 {
            h_flex().w_full().gap_4().items_stretch()
        } else {
            v_flex().w_full().gap_4()
        };

        bottom_row = bottom_row.child(
            self.glass_card(pal)
                .flex_1()
                .child(self.section_heading(
                    "Sound Mode & Bass",
                    "Hardware DSP profile and sub-bass enhancement",
                    pal,
                ))
                .child(
                    h_flex().gap_1p5().children(
                        [SoundMode::Equalizer, SoundMode::Podcast, SoundMode::Off]
                            .into_iter()
                            .map(|mode| {
                                let selected = self.state.sound_mode == mode;
                                self.pill_button(
                                    SharedString::from(format!("sound-mode-{mode:?}")),
                                    mode.label(),
                                    selected,
                                    false,
                                    pal,
                                    move |this, _, _, cx| {
                                        this.state.sound_mode = mode;
                                        this.run_command(
                                            format!("Sound Mode → {}", mode.label()),
                                            move |c| c.set_sound_mode(mode),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
                            }),
                    ),
                )
                .when(caps.bass_boost, |el| {
                    el.child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .pt_2p5()
                            .border_t_1()
                            .border_color(pal.border)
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
                self.glass_card(pal)
                    .flex_1()
                    .border_color(if self.state.immersive_audio {
                        pal.spatial.opacity(0.45)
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
                                .pt_2p5()
                                .border_t_1()
                                .border_color(pal.border)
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

}
