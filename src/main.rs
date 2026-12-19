mod cli;
mod dbus;
mod desktop;
mod device;
mod firmware;
mod history;
mod i18n;
mod inspector;
mod pipewire;
mod protocol;
mod scheduler;
mod settings;
mod transport;
mod tray;
mod ui;

use gpui_kit::*;

use crate::ui::SennheiserApp;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse_args(&args) {
        Ok(Some(opts)) => {
            if let Err(err) = cli::run(opts) {
                eprintln!("error: {err}");
                std::process::exit(1);
            }
            return;
        }
        Ok(None) => {}
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    }

    tracing_subscriber::fmt::init();

    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);

        let bounds = Bounds::centered(None, size(px(1140.0), px(760.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(700.0), px(540.0))),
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
