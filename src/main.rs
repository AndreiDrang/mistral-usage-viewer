mod app_state;
mod billing_sync;
pub mod local_usage;
pub mod mistral;
mod ui;

use gpui::{prelude::*, px, App, Bounds, KeyBinding, Size, WindowBounds, WindowOptions};
use ui::text_input::{Backspace, Copy, Cut, Delete, End, Home, Left, Paste, Right, SelectAll};

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("backspace", Backspace, None),
            KeyBinding::new("delete", Delete, None),
            KeyBinding::new("left", Left, None),
            KeyBinding::new("right", Right, None),
            KeyBinding::new("home", Home, None),
            KeyBinding::new("end", End, None),
            KeyBinding::new("ctrl-a", SelectAll, None),
            KeyBinding::new("cmd-a", SelectAll, None),
            KeyBinding::new("ctrl-v", Paste, None),
            KeyBinding::new("cmd-v", Paste, None),
            KeyBinding::new("ctrl-c", Copy, None),
            KeyBinding::new("cmd-c", Copy, None),
            KeyBinding::new("ctrl-x", Cut, None),
            KeyBinding::new("cmd-x", Cut, None),
        ]);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    Size {
                        width: px(1100.0),
                        height: px(800.0),
                    },
                    cx,
                ))),
                ..Default::default()
            },
            |_, cx| cx.new(ui::RootView::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
