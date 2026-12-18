use super::*;

impl SennheiserApp {
    pub(super) fn render_noise_control_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let caps = self.state.capabilities.clone();
        let current_wind = self.state.anc_modes.anti_wind.unwrap_or(AntiWindMode::Off);

        let mut page = v_flex().w_full().gap_4();

        page = page.child(
            self.glass_card(pal)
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
                self.glass_card(pal)
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(self.section_heading(
                                "ANC ↔ Transparency Balance",
                                "Continuous hardware blend between cancellation and ambient sound",
                                pal,
                            ))
                            .child(
                                div()
                                    .px_3()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(pal.card_elevated)
                                    .border_1()
                                    .border_color(pal.border)
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.amber)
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
                                    .child(div().text_color(pal.muted).child("0% · Full ANC"))
                                    .child(div().text_color(pal.dim).child("50% · Balanced"))
                                    .child(
                                        div()
                                            .text_color(pal.muted)
                                            .child("100% · Full Transparency"),
                                    ),
                            ),
                    ),
            );
        }

        if caps.separate_transparency_level {
            let tr_level = self.state.transparency_level;
            page = page.child(
                self.glass_card(pal)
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
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(pal.amber.opacity(0.14))
                                    .border_1()
                                    .border_color(pal.amber.opacity(0.32))
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.amber)
                                    .child(format!("{tr_level}%")),
                            ),
                    )
                    .child(Slider::new(&self.transparency_slider)),
            );
        }

        page = page.child(
            self.glass_card(pal)
                .child(self.section_heading(
                    "Wind Noise Reduction & Ambient Behavior",
                    "Reduce outdoor wind turbulence and configure transparency pause",
                    pal,
                ))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_3()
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
                        .child(h_flex().gap_1p5().children(
                            caps.anti_wind_modes.iter().copied().map(|mode| {
                                let selected = current_wind == mode;
                                self.pill_button(
                                    SharedString::from(format!("anti-wind-{mode:?}")),
                                    mode.label(),
                                    selected,
                                    false,
                                    pal,
                                    move |this, _, _, cx| {
                                        let table = this.state.anc_modes.clone();
                                        this.state.anc_modes.anti_wind = Some(mode);
                                        this.run_command(
                                            format!("Anti-Wind → {}", mode.label()),
                                            move |c| c.set_anti_wind(mode, &table),
                                            cx,
                                        );
                                    },
                                    cx,
                                )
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
                            .border_color(pal.border)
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

}
