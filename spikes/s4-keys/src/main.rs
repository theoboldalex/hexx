//! Spike S4: logs every key down/up GPUI delivers, with the active keyboard layout.
//! Each event is printed to stdout and shown in the window (newest first).

use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, Subscription, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_platform::application;

struct KeyLog {
    focus: FocusHandle,
    lines: Vec<String>,
    _layout_watch: Subscription,
}

impl KeyLog {
    fn push(&mut self, line: String, cx: &mut Context<Self>) {
        println!("{line}");
        self.lines.insert(0, line);
        self.lines.truncate(40);
        cx.notify();
    }
}

fn layout(cx: &App) -> String {
    let l = cx.keyboard_layout();
    format!("layout: {} ({})", l.name(), l.id())
}

impl Render for KeyLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus, cx);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                let k = &e.keystroke;
                let line = format!(
                    "down code={:?} key={:?} key_char={:?} mods={:?} held={} prefer_char={}",
                    e.native_code,
                    k.key,
                    k.key_char,
                    k.modifiers,
                    e.is_held,
                    e.prefer_character_input
                );
                this.push(line, cx);
            }))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                this.push(
                    format!(
                        "up   code={:?} key={:?} key_char={:?}",
                        e.native_code, e.keystroke.key, e.keystroke.key_char
                    ),
                    cx,
                );
            }))
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .bg(rgb(0x0a0e14))
            .text_color(rgb(0xd8e0ec))
            .font_family("Menlo")
            .text_sm()
            .child(format!(
                "{}  ·  press keys; switch layouts to compare",
                layout(cx)
            ))
            .children(self.lines.iter().cloned())
    }
}

fn main() {
    application().run(|cx: &mut App| {
        println!("{}", layout(cx));
        let bounds = Bounds::centered(None, size(px(900.0), px(700.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx: &mut Context<KeyLog>| {
                    let watch = cx.on_keyboard_layout_change(|cx| println!("{}", layout(cx)));
                    KeyLog {
                        focus: cx.focus_handle(),
                        lines: Vec::new(),
                        _layout_watch: watch,
                    }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
