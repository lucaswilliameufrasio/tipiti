//! Colours, type and small pieces shared by the screens
//! (docs/direcoes/linux.html).
use rune::{Color, Cursor, El, Icon, LineCap, Shape, TextStyle, canvas, el, icon, row, text};

pub const LOGO: &Icon = &Icon::svg(
    "tipiti",
    "<svg viewBox=\"30 18 48 72\"><path fill=\"currentColor\" d=\"M52.78,23.22Q54,22.1 55.22,23.22L60.38,27.98Q61.6,29.1 60.38,30.22L55.22,34.98Q54,36.1 52.78,34.98L47.62,30.22Q46.4,29.1 47.62,27.98ZM43.78,31.52Q45,30.4 46.22,31.52L51.38,36.28Q52.6,37.4 51.38,38.52L46.22,43.28Q45,44.4 43.78,43.28L38.62,38.52Q37.4,37.4 38.62,36.28ZM61.78,31.52Q63,30.4 64.22,31.52L69.38,36.28Q70.6,37.4 69.38,38.52L64.22,43.28Q63,44.4 61.78,43.28L56.62,38.52Q55.4,37.4 56.62,36.28ZM52.78,39.82Q54,38.7 55.22,39.82L60.38,44.58Q61.6,45.7 60.38,46.82L55.22,51.58Q54,52.7 52.78,51.58L47.62,46.82Q46.4,45.7 47.62,44.58ZM43.78,48.12Q45,47 46.22,48.12L51.38,52.88Q52.6,54 51.38,55.12L46.22,59.88Q45,61 43.78,59.88L38.62,55.12Q37.4,54 38.62,52.88ZM61.78,48.12Q63,47 64.22,48.12L69.38,52.88Q70.6,54 69.38,55.12L64.22,59.88Q63,61 61.78,59.88L56.62,55.12Q55.4,54 56.62,52.88ZM52.78,56.42Q54,55.3 55.22,56.42L60.38,61.18Q61.6,62.3 60.38,63.42L55.22,68.18Q54,69.3 52.78,68.18L47.62,63.42Q46.4,62.3 47.62,61.18ZM43.78,64.72Q45,63.6 46.22,64.72L51.38,69.48Q52.6,70.6 51.38,71.72L46.22,76.48Q45,77.6 43.78,76.48L38.62,71.72Q37.4,70.6 38.62,69.48ZM61.78,64.72Q63,63.6 64.22,64.72L69.38,69.48Q70.6,70.6 69.38,71.72L64.22,76.48Q63,77.6 61.78,76.48L56.62,71.72Q55.4,70.6 56.62,69.48ZM52.78,73.02Q54,71.9 55.22,73.02L60.38,77.78Q61.6,78.9 60.38,80.02L55.22,84.78Q54,85.9 52.78,84.78L47.62,80.02Q46.4,78.9 47.62,77.78Z\"/></svg>",
);

macro_rules! line_icon {
    ($name:ident, $d:literal) => {
        pub const $name: &Icon = &Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" d=""#,
                $d,
                r#""/>"#
            ),
        };
    };
}
line_icon!(LOCK, "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3");
line_icon!(MINIMIZE, "M6 15h12");
line_icon!(MAXIMIZE, "M6 6h12v12H6z");
line_icon!(CLOSE, "M6 6l12 12M18 6 6 18");
line_icon!(SEARCH, "M17 10A7 7 0 1 1 3 10a7 7 0 0 1 14 0M15 15l6 6");
line_icon!(ARROW, "M4 12h16m-7-7 7 7-7 7");
line_icon!(BACK, "M20 12H4m7-7-7 7 7 7");
line_icon!(
    MIC,
    "M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 10v2a7 7 0 0 0 14 0v-2 M12 19v3M9 22h6"
);
line_icon!(COMPUTER, "M2 4h20v13H2z M12 17v4M8 21h8");
line_icon!(DOWN, "M6 9l6 6 6-6");
line_icon!(CHECK, "M4 12l6 6L20 6");
line_icon!(EXPORT, "M12 2v13m-5-5 5 5 5-5M3 15v6h18v-6");
line_icon!(PENCIL, "M4 16L17 3l4 4L8 20l-5 1zM14 6l4 4");
line_icon!(TRASH, "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5");
line_icon!(PAUSE, "M8 5v14M16 5v14");
line_icon!(PLAY, "M7 4l13 8-13 8z");
line_icon!(SOUND, "M2 9h4l5-4v14l-5-4H2zM15 9q3 3 0 6M18 5q7 7 0 14");
line_icon!(MUTED, "M2 9h4l5-4v14l-5-4H2zM16 9l6 6M22 9l-6 6");

pub fn rgb(hex: u32) -> Color {
    Color::srgb(hex)
}
pub fn ink() -> Color {
    rgb(0x171419)
}
pub fn muted() -> Color {
    rgb(0x565359)
}
pub fn line() -> Color {
    rgb(0xcbc9cd)
}
/// Text and icons in orange over white: dark enough to read.
pub fn accent() -> Color {
    rgb(0xbb2510)
}
/// Large areas and the voice of "Eu".
pub fn fire() -> Color {
    rgb(0xff502c)
}
pub fn white() -> Color {
    rgb(0xffffff)
}

pub const fn body(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}
/// Digits that keep their width, for times.
pub const fn digits(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).features("'tnum' 1")
}
pub const fn heading(size: f32) -> TextStyle {
    TextStyle::new(size, 800.0).tracking(size * -0.035)
}
pub const fn mono(size: f32) -> TextStyle {
    TextStyle::new(size, 500.0).mono()
}

pub fn spacer() -> El {
    el().grow(1.0)
}

/// Something that can be pressed, reachable by keyboard.
pub fn pressable(e: El, key: &str, label: &str) -> El {
    e.key(key.to_owned())
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, 2.0, fire())
}

pub fn icon_button(key: &str, label: &str, glyph: &'static Icon, size: f32, color: Color) -> El {
    pressable(
        row()
            .size(36.0, 36.0)
            .center()
            .child(icon(glyph, size).color(color)),
        key,
        label,
    )
    .help(label)
    .hover(color.alpha(0.08))
}

pub fn button(key: &str, label: &str, fill: Color, ink: Color) -> El {
    pressable(
        row().h(40.0).px(18.0).gap(10.0).items_center().fill(fill),
        key,
        label,
    )
    .hover(ink.alpha(0.12))
    .child(text(label).font(body(14.0, 700.0)).color(ink))
}

pub fn outlined(key: &str, label: &str) -> El {
    button(key, label, white(), ink()).border(1.0, line())
}

pub fn rule(color: Color) -> El {
    el().w_full().h(1.0).fill(color)
}

pub fn progress(percent: u32, width: f32) -> El {
    let part = width * percent.min(100) as f32 / 100.0;
    el().size(width, 5.0)
        .radius(3.0)
        .fill(line())
        .child(el().size(part, 5.0).radius(3.0).fill(accent()))
}

/// The tipiti: the woven press the app is named after, drawn as threads.
pub fn weave() -> El {
    let mut shape = Shape::new();
    for i in 0..45 {
        let (edge, middle) = (12 + i * 7, 350 - i * 6);
        let thread = format!("M{edge} 0 C{middle} 98 {middle} 184 {edge} 282");
        shape = shape.stroke_svg(&thread, 2.0, LineCap::Butt, ink());
    }
    canvas(shape.view_box(332.0, 282.0))
        .key("weave")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .max_h(282.0)
}

pub fn brand(color: Color, word: Color) -> El {
    row()
        .gap(10.0)
        .items_center()
        .child(icon(LOGO, 32.0).color(color))
        .child(text("Tipiti").font(heading(28.0)).color(word))
}

/// "Tudo neste computador", the promise repeated on every screen.
pub fn local_only(color: Color) -> El {
    row()
        .gap(10.0)
        .items_center()
        .child(icon(LOCK, 16.0).color(color))
        .child(
            text("Tudo neste computador")
                .font(body(14.0, 400.0))
                .color(color),
        )
}
