use super::*;

impl SennheiserApp {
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
            .py_2p5()
            .border_b_1()
            .border_color(pal.border)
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

    pub(super) fn render_controls_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();

        let mut left_col = self.glass_card(pal).flex_1().child(self.section_heading(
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

        let mut right_col = self.glass_card(pal).flex_1().child(self.section_heading(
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
                        .child("Tone & Voice Prompts"),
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
        // Standalone card (not nested in a column card), stacked under the shorter left column.
        let desktop_card = self.glass_card(pal)
                .child(self.section_heading(
                    "Desktop Integration",
                    "Linux notifications for low battery, full charge, and codec changes",
                    pal,
                ))
                .child(self.render_toggle_row(
                    "desktop-notifications",
                    "Desktop Notifications",
                    "Send alerts via notify-send when hardware state changes",
                    notifications_on,
                    pal,
                    |this, &checked, _, cx| {
                        this.notifier.set_enabled(checked);
                        this.status_message = if checked {
                            "Desktop notifications enabled".into()
                        } else {
                            "Desktop notifications muted".into()
                        };
                        this.is_error_status = false;
                        cx.notify();
                    },
                    cx,
                ));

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
                .child(right_col)
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(left_col)
                .child(right_col)
                .child(desktop_card)
                .into_any_element()
        }
    }

}
