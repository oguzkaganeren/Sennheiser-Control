use super::*;

impl SennheiserApp {
    pub(super) fn render_connections_page(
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
            .glass_card(pal)
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(self.section_heading(
                        "Bluetooth RFCOMM Devices",
                        "Local BlueZ discovery — connects directly over GAIA v3",
                        pal,
                    ))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .max_w(px(220.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .px_2p5()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(pal.border)
                                    .bg(pal.card_sunken)
                                    .text_xs()
                                    .text_color(pal.muted)
                                    .child(self.state.transport_info.clone()),
                            )
                            .child(self.pill_button(
                                "scan-bt-btn".into(),
                                "Scan Devices",
                                true,
                                false,
                                pal,
                                |this, _, window, cx| {
                                    this.scan_bluetooth(window, cx);
                                },
                                cx,
                            )),
                    ),
            );

        if self.discovered.is_empty() {
            bt_card = bt_card.child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(pal.card_sunken)
                    .border_1()
                    .border_color(pal.border)
                    .text_xs()
                    .text_color(pal.muted)
                    .child("No paired or connected Bluetooth devices found via bluetoothctl. Pair your Sennheiser headset in system Bluetooth settings, then click Scan Devices."),
            );
        } else {
            for dev in &self.discovered {
                let mac = dev.mac.clone();
                let is_active_session = self.state.connected
                    && !self.state.simulated
                    && self
                        .state
                        .transport_info
                        .to_ascii_uppercase()
                        .contains(&dev.mac.to_ascii_uppercase());
                bt_card = bt_card.child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(if dev.is_likely_sennheiser {
                            pal.amber.opacity(0.45)
                        } else {
                            pal.border
                        })
                        .bg(pal.card_sunken)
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
                                            el.child(Tag::warning().small().child("Sennheiser"))
                                        })
                                        .when(dev.connected, |el| {
                                            el.child(Tag::success().small().child("Connected"))
                                        }),
                                )
                                .child(div().text_xs().text_color(pal.dim).child(dev.mac.clone())),
                        )
                        .when(!is_active_session, |el| {
                            el.child(
                                Button::new(SharedString::from(format!("connect-{mac}")))
                                    .small()
                                    .primary()
                                    .label("Connect")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.connect_bluetooth(mac.clone(), window, cx);
                                    })),
                            )
                        }),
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
                    .hover(|s| {
                        s.bg(if active {
                            pal.amber.opacity(0.16)
                        } else {
                            pal.card_elevated
                        })
                    })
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
                                    .text_color(if active { pal.amber } else { pal.fg })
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
            .glass_card(pal)
            .child(self.section_heading(
                "Virtual Headset Simulator",
                "Preview model-specific capabilities without physical hardware",
                pal,
            ))
            .child(sim_grid);

        let mut mp_card = self.glass_card(pal).child(self.section_heading(
            "Headset Multipoint List",
            "Paired hosts reported by the headset (read-only)",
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
                        .border_color(pal.border)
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
