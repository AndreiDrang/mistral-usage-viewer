use gpui::{
    App, Application, Bounds, Context, Size, Window, WindowBounds, WindowOptions, div,
    prelude::*, px,
};

struct RootView;

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("Mistral usage viewer")
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    Size {
                        width: px(900.0),
                        height: px(640.0),
                    },
                    cx,
                ))),
                ..Default::default()
            },
            |_, cx| cx.new(|_| RootView),
        )
        .unwrap();
        cx.activate(true);
    });
}
