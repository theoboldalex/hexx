//! Spike S1: draws a 32-channel x 64-row pattern that scrolls every frame, and measures
//! how long each frame takes to build and how often frames are presented.
//!
//! Usage: s1-grid [--seconds N] [--all] [--no-cache] [--speed ROWS_PER_FRAME] [--on-top]
//!   --all       paint all 32 channels, even those past the window's right edge
//!   --no-cache  shape every cell's text every frame instead of caching shaped lines
//!   --font PX   font size (default 12); 6 fits all 32 channels and 64 rows on a laptop screen
//!   --skip-empty  don't draw empty cells' dots, to measure what they cost
//!   --empty     draw no grid, only the background and stats (a baseline)
//!   --on-top    keep the window above others: GPUI stops drawing a covered window

use gpui::{
    App, Bounds, Context, Font, Pixels, ShapedLine, SharedString, TextAlign, TextRun, Window,
    WindowBounds, WindowKind, WindowOptions, canvas, div, fill, font, point, prelude::*, px, rgb,
    size,
};
use gpui_platform::application;
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

const CHANNELS: usize = 32;
const ROWS: usize = 64;

#[cfg(target_os = "macos")]
const FAMILY: &str = "Menlo";
#[cfg(target_os = "windows")]
const FAMILY: &str = "Consolas";
#[cfg(target_os = "linux")]
const FAMILY: &str = "DejaVu Sans Mono";

struct Opts {
    seconds: f32,
    all: bool,
    cache: bool,
    speed: f32,
    on_top: bool,
    empty: bool,
    font_size: f32,
    skip_empty: bool,
}

struct State {
    opts: Opts,
    pattern: Vec<Vec<SharedString>>,
    font: Font,
    cache: HashMap<SharedString, ShapedLine>,
    play_row: f32,
    started: Instant,
    frame_start: Instant,
    last_present: Option<Instant>,
    window_start: Instant,
    paints: Vec<f32>,     // ms in paint_grid only, this 1 s window
    builds: Vec<f32>,     // ms per frame, this 1 s window
    intervals: Vec<f32>,  // ms between frames, this 1 s window
    all_builds: Vec<f32>, // after the first second (warm-up)
    all_intervals: Vec<f32>,
    overlay: String,
}

/// A deterministic pattern: about 40% of cells hold a note, the rest are empty.
fn make_pattern() -> Vec<Vec<SharedString>> {
    const NOTES: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    let mut seed = 0x2545_F491_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    (0..ROWS)
        .map(|_| {
            (0..CHANNELS)
                .map(|_| {
                    let r = next();
                    if r % 10 < 4 {
                        let vol = if r & 0x100 != 0 {
                            format!("{:02X}", (r >> 9) % 0x41)
                        } else {
                            "..".into()
                        };
                        let fx = if r & 0x200 != 0 {
                            format!("{:X}{:02X}", (r >> 16) % 16, (r >> 20) % 256)
                        } else {
                            "...".into()
                        };
                        format!(
                            "{}{} {:02X} {} {}",
                            NOTES[(r >> 4) as usize % 12],
                            1 + (r >> 8) % 7,
                            1 + (r >> 12) % 31,
                            vol,
                            fx
                        )
                        .into()
                    } else {
                        "... .. .. ...".into()
                    }
                })
                .collect()
        })
        .collect()
}

fn run(len: usize, font: &Font, color: u32) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color: rgb(color).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Cells ("C-4 01 40 A0F") get one colour each for note, instrument, volume and effect.
fn shape(text: SharedString, font: &Font, font_size: f32, window: &Window) -> ShapedLine {
    let runs = if text.len() == 13 {
        vec![
            run(4, font, 0xd8e0ec),
            run(3, font, 0x7fb4ff),
            run(3, font, 0x8bd49c),
            run(3, font, 0xf0a868),
        ]
    } else {
        vec![run(text.len(), font, 0x5c6b80)]
    };
    window
        .text_system()
        .shape_line(text, px(font_size), &runs, None)
}

fn percentile(v: &mut [f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * p).round() as usize]
}

fn summary(label: &str, builds: &mut [f32], intervals: &mut [f32]) -> String {
    let fps = if intervals.is_empty() {
        0.0
    } else {
        1000.0 * intervals.len() as f32 / intervals.iter().sum::<f32>()
    };
    let avg = builds.iter().sum::<f32>() / builds.len().max(1) as f32;
    format!(
        "{label}: {fps:.0} fps | build avg {avg:.2} ms, p99 {:.2}, max {:.2} | interval p99 {:.2} ms, max {:.2} | frames {}",
        percentile(builds, 0.99),
        percentile(builds, 1.0),
        percentile(intervals, 0.99),
        percentile(intervals, 1.0),
        builds.len()
    )
}

fn paint_grid(
    bounds: Bounds<Pixels>,
    state: &Rc<RefCell<State>>,
    window: &mut Window,
    cx: &mut App,
) {
    let paint_start = Instant::now();
    let mut s = state.borrow_mut();
    let s = &mut *s;
    window.paint_quad(fill(bounds, rgb(0x0a0e14)));

    let char_w = shape("0".into(), &s.font, s.opts.font_size, window).width();
    let header_w = char_w * 3.0;
    let chan_w = char_w * 14.0;
    let row_h = px(s.opts.font_size * 4.0 / 3.0);
    let visible_rows =
        (f32::from(bounds.size.height / row_h).ceil() as i64 + 1).min(ROWS as i64 + 1);
    let center = visible_rows / 2;
    // The playing row stays in the middle; the pattern moves under it, by fractions of a row.
    let frac = s.play_row.fract();
    let play = s.play_row.floor() as i64;
    let mut cells = 0;

    for i in 0..if s.opts.empty { 0 } else { visible_rows } {
        let y = bounds.origin.y + row_h * (i as f32 - frac);
        let row = (play + i - center).rem_euclid(ROWS as i64) as usize;
        let band = if i == center {
            0x24324a
        } else if row % 16 == 0 {
            0x1a2230
        } else if row % 4 == 0 {
            0x121822
        } else {
            0x0a0e14
        };
        if band != 0x0a0e14 {
            window.paint_quad(fill(
                Bounds::new(point(bounds.origin.x, y), size(bounds.size.width, row_h)),
                rgb(band),
            ));
        }
        let num: SharedString = format!("{row:02X}").into();
        let num = s
            .cache
            .entry(num.clone())
            .or_insert_with(|| shape(num, &s.font, s.opts.font_size, window))
            .clone();
        num.paint(
            point(bounds.origin.x + char_w * 0.5, y),
            row_h,
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();

        for c in 0..CHANNELS {
            let x = bounds.origin.x + header_w + chan_w * c as f32;
            if !s.opts.all && x > bounds.origin.x + bounds.size.width {
                break;
            }
            let text = s.pattern[row][c].clone();
            if s.opts.skip_empty && text.starts_with('.') {
                continue;
            }
            let line = if s.opts.cache {
                s.cache
                    .entry(text.clone())
                    .or_insert_with(|| shape(text, &s.font, s.opts.font_size, window))
                    .clone()
            } else {
                shape(text, &s.font, s.opts.font_size, window)
            };
            line.paint(
                point(x + char_w * 0.5, y),
                row_h,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
            cells += 1;
        }
    }
    // Channel separators.
    for c in 0..CHANNELS {
        let x = bounds.origin.x + header_w + chan_w * c as f32;
        if x > bounds.origin.x + bounds.size.width {
            break;
        }
        window.paint_quad(fill(
            Bounds::new(point(x, bounds.origin.y), size(px(1.0), bounds.size.height)),
            rgb(0x1e2633),
        ));
    }

    // Overlay with the previous window's stats.
    let overlay_bounds = Bounds::new(
        point(
            bounds.origin.x + bounds.size.width - px(620.0),
            bounds.origin.y + px(8.0),
        ),
        size(px(612.0), px(22.0)),
    );
    window.paint_quad(fill(overlay_bounds, rgb(0x000000)));
    let text: SharedString = s.overlay.clone().into();
    let overlay = run(text.len(), &s.font, 0xffffff);
    window
        .text_system()
        .shape_line(text, px(s.opts.font_size), &[overlay], None)
        .paint(
            overlay_bounds.origin + point(px(6.0), px(3.0)),
            row_h,
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();

    // Timing: build = render start to end of this paint; interval = between consecutive paints.
    let now = Instant::now();
    s.builds.push((now - s.frame_start).as_secs_f32() * 1000.0);
    s.paints.push((now - paint_start).as_secs_f32() * 1000.0);
    if let Some(last) = s.last_present {
        s.intervals.push((now - last).as_secs_f32() * 1000.0);
    }
    s.last_present = Some(now);
    s.play_row += s.opts.speed;

    if (now - s.window_start).as_secs_f32() >= 1.0 {
        let t = (now - s.started).as_secs_f32();
        let line = summary(
            &format!(
                "t={t:4.1}s {:.0}x{:.0} cells={cells} paint avg {:.2} ms",
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
                s.paints.iter().sum::<f32>() / s.paints.len().max(1) as f32
            ),
            &mut s.builds,
            &mut s.intervals,
        );
        println!("{line}");
        s.overlay = line;
        if t > 1.5 {
            s.all_builds.append(&mut s.builds);
            s.all_intervals.append(&mut s.intervals);
        }
        s.builds.clear();
        s.paints.clear();
        s.intervals.clear();
        s.window_start = now;
        if t >= s.opts.seconds {
            let (mut b, mut i) = (
                std::mem::take(&mut s.all_builds),
                std::mem::take(&mut s.all_intervals),
            );
            println!("{}", summary("SUMMARY (after 1 s warm-up)", &mut b, &mut i));
            cx.quit();
        }
    }
}

struct Bench {
    state: Rc<RefCell<State>>,
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.state.borrow_mut().frame_start = Instant::now();
        window.request_animation_frame();
        let state = self.state.clone();
        div().size_full().child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| paint_grid(bounds, &state, window, cx),
            )
            .size_full(),
        )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str, default: f32| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let opts = Opts {
        seconds: value("--seconds", 10.0),
        all: args.iter().any(|a| a == "--all"),
        cache: !args.iter().any(|a| a == "--no-cache"),
        speed: value("--speed", 0.25),
        on_top: args.iter().any(|a| a == "--on-top"),
        empty: args.iter().any(|a| a == "--empty"),
        font_size: value("--font", 12.0),
        skip_empty: args.iter().any(|a| a == "--skip-empty"),
    };
    println!(
        "s1-grid: {}x{} pattern, all={}, cache={}, speed={} rows/frame",
        CHANNELS, ROWS, opts.all, opts.cache, opts.speed
    );

    // A covered window gets no frames, so the run would never finish: give up instead.
    let limit = opts.seconds + 10.0;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs_f32(limit));
        eprintln!(
            "s1-grid: no result after {limit} s; was the window covered or minimised? Try --on-top."
        );
        std::process::exit(2);
    });
    let kind = if opts.on_top {
        WindowKind::PopUp
    } else {
        WindowKind::Normal
    };

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1600.0), px(1000.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind,
                ..Default::default()
            },
            move |_, cx| {
                let now = Instant::now();
                let state = State {
                    opts,
                    pattern: make_pattern(),
                    font: font(FAMILY),
                    cache: HashMap::new(),
                    play_row: 0.0,
                    started: now,
                    frame_start: now,
                    last_present: None,
                    window_start: now,
                    paints: Vec::new(),
                    builds: Vec::new(),
                    intervals: Vec::new(),
                    all_builds: Vec::new(),
                    all_intervals: Vec::new(),
                    overlay: "measuring…".into(),
                };
                cx.new(|_| Bench {
                    state: Rc::new(RefCell::new(state)),
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
