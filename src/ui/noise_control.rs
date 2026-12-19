use super::*;

impl SennheiserApp {
    pub(super) fn render_noise_control_page(
        &self,
        content_w: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.settings.language;
        let caps = self.state.capabilities.clone();
        let current_wind = self.state.anc_modes.anti_wind.unwrap_or(AntiWindMode::Off);

        let mut page = v_flex().w_full().gap_4();

        page = page.child(
            self.glass_card(pal)
                .child(self.section_heading(
                    t(lang, "Active Noise Control Mode", "Aktif Gürültü Kontrol Modu"),
                    t(
                        lang,
                        "Choose how your headset filters or passes ambient sound",
                        "Kulaklığınızın ortam sesini nasıl filtreleyeceğini seçin",
                    ),
                    pal,
                ))
                .child(self.render_noise_mode_grid(
                    content_w,
                    caps.anc_adaptive,
                    [
                        t(
                            lang,
                            "Dynamically adapts to ambient noise",
                            "Ortam gürültüsüne dinamik uyum sağlar",
                        ),
                        t(
                            lang,
                            "Fine-tune isolation manually",
                            "Yalıtımı manuel olarak ayarlayın",
                        ),
                        t(
                            lang,
                            "Natural ambient pass-through",
                            "Doğal ortam sesi geçişi",
                        ),
                        t(
                            lang,
                            "Disable active processing",
                            "Aktif işlemeyi kapat",
                        ),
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
                                t(lang, "ANC ↔ Transparency Balance", "ANC ↔ Şeffaflık Dengesi"),
                                t(
                                    lang,
                                    "Continuous hardware blend between cancellation and ambient sound",
                                    "Gürültü engelleme ile ortam sesi arasında sürekli donanım geçişi",
                                ),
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
                                    .child(div().text_color(pal.muted).child(t(
                                        lang,
                                        "0% · Full ANC",
                                        "0% · Tam ANC",
                                    )))
                                    .child(div().text_color(pal.dim).child(t(
                                        lang,
                                        "50% · Balanced",
                                        "50% · Dengeli",
                                    )))
                                    .child(div().text_color(pal.muted).child(t(
                                        lang,
                                        "100% · Full Transparency",
                                        "100% · Tam Şeffaflık",
                                    ))),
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
                                t(
                                    lang,
                                    "Dedicated Transparency Level",
                                    "Ayrı Şeffaflık Seviyesi",
                                ),
                                t(
                                    lang,
                                    "Independent ambient gain supported on MOMENTUM 5 and MTW models",
                                    "MOMENTUM 5 ve MTW modellerinde desteklenen bağımsız ortam kazancı",
                                ),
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
                    t(
                        lang,
                        "Wind Noise Reduction & Ambient Behavior",
                        "Rüzgar Gürültüsü Azaltma & Ortam Davranışı",
                    ),
                    t(
                        lang,
                        "Reduce outdoor wind turbulence and configure transparency pause",
                        "Dış ortam rüzgar uğultusunu azaltın ve şeffaflık duraklatmayı ayarlayın",
                    ),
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
                                        .child(t(
                                            lang,
                                            "Anti-Wind Reduction",
                                            "Rüzgar Azaltma",
                                        )),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.muted)
                                        .child(t(
                                            lang,
                                            "Available modes automatically match your headset",
                                            "Kullanılabilir modlar kulaklığınıza göre otomatik seçilir",
                                        )),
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
                                            .child(t(
                                                lang,
                                                "Pause Audio on Transparency",
                                                "Şeffaflıkta Sesi Duraklat",
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.muted)
                                            .child(t(
                                                lang,
                                                "Automatically pause playback when activating Transparency",
                                                "Şeffaflık modu açıldığında oynatmayı otomatik duraklat",
                                            )),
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
