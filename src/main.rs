mod device;
mod protocol;
mod transport;
mod ui;

use gpui_kit::*;

use crate::ui::SennheiserApp;

fn main() {
    tracing_subscriber::fmt::init();

    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);

        let bounds = Bounds::centered(None, size(px(1060.0), px(740.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(640.0), px(520.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("Sennheiser Control".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| SennheiserApp::new(window, cx))
        })
        .expect("failed to open Sennheiser Control window");
    });
}
