//! Recording: both voices moving, the clock, pause and stop.
use super::*;
use crate::capture::{Options, Recorder};
use crate::transcript::{clock, short_clock};
use rune::{LineCap, Shape, canvas, el, text_input};
use std::time::Duration;

/// Each bar of the wave is this much time; 20 s fit on the screen.
pub const BAR: Duration = Duration::from_micros(62_500);
const BARS: usize = 320;

/// Where the time comes from. A still one is used for screenshots and tests.
enum Source {
    Live(Recorder),
    #[cfg_attr(not(any(test, debug_assertions)), allow(dead_code))]
    Still {
        elapsed: Duration,
        paused: bool,
    },
}

pub struct Recording {
    id: String,
    title: TextEdit,
    renaming: bool,
    source: Source,
    microphone: String,
    tracks: Vec<Track>,
    /// Peaks, newest last.
    waves: [VecDeque<f32>; 2],
    bars: u128,
}

impl Recording {
    pub fn start(
        store: &Store,
        mic: Option<String>,
        microphone: String,
        system: bool,
    ) -> Result<Self> {
        let (meta, dir) = store.create(None)?;
        let recorder = match Recorder::start(
            &dir,
            Options {
                mic,
                system,
                output: None,
            },
        ) {
            Ok(recorder) => recorder,
            Err(error) => {
                std::fs::remove_dir_all(&dir)?;
                return Err(error);
            }
        };
        Ok(Self::with(meta, microphone, system, Source::Live(recorder)))
    }

    #[cfg(any(test, debug_assertions))]
    pub fn still(meta: Meta, elapsed: Duration, wave: impl Fn(usize, usize) -> f32) -> Self {
        let mut r = Self::with(
            meta,
            "Microfone USB".into(),
            true,
            Source::Still {
                elapsed,
                paused: false,
            },
        );
        r.waves = [0, 1].map(|track| (0..BARS).map(|i| wave(track, i)).collect());
        r
    }

    fn with(meta: Meta, microphone: String, system: bool, source: Source) -> Self {
        Self {
            id: meta.id,
            title: TextEdit::new(meta.title),
            renaming: false,
            source,
            microphone,
            tracks: Track::ALL
                .into_iter()
                .filter(|t| *t == Track::Mic || system)
                .collect(),
            waves: Default::default(),
            bars: 0,
        }
    }

    fn elapsed(&self) -> Duration {
        match &self.source {
            Source::Live(recorder) => recorder.elapsed(),
            Source::Still { elapsed, .. } => *elapsed,
        }
    }

    fn is_paused(&self) -> bool {
        match &self.source {
            Source::Live(recorder) => recorder.is_paused(),
            Source::Still { paused, .. } => *paused,
        }
    }

    fn toggle_pause(&mut self) {
        let on = !self.is_paused();
        match &mut self.source {
            Source::Live(recorder) => recorder.pause(on),
            Source::Still { paused, .. } => *paused = on,
        }
    }

    /// Adds the bars that are due. False when recording ended by itself.
    pub fn advance(&mut self) -> bool {
        let due = self.elapsed().as_micros() / BAR.as_micros();
        let Source::Live(recorder) = &self.source else {
            return true;
        };
        if due > self.bars {
            for track in &self.tracks {
                let level = recorder.take_level(*track);
                let wave = &mut self.waves[*track as usize];
                // A window that was hidden comes back with many bars due.
                for _ in 0..(due - self.bars).min(BARS as u128) {
                    if wave.len() == BARS {
                        wave.pop_front();
                    }
                    wave.push_back(level);
                }
            }
            self.bars = due;
        }
        recorder.is_alive()
    }

    /// Saves, and says what the user should know about it.
    pub fn finish(self, store: &Store) -> Option<String> {
        let renamed = store.rename(&self.id, &self.title.text);
        let Source::Live(recorder) = self.source else {
            return None;
        };
        let summary = match recorder.stop() {
            Ok(summary) => summary,
            Err(e) => {
                return Some(format!(
                    "A gravação parou com erro, e o áudio até ali foi salvo: {e:#}"
                ));
            }
        };
        let mut said = summary.problems;
        let missing = |(track, filled): &(Track, Duration)| {
            (summary.duration.as_secs() >= 3
                && *filled + Duration::from_secs(1) >= summary.duration)
                .then(|| format!("Nenhum som chegou na faixa \"{}\".", track.label()))
        };
        // The computer sends nothing while it is quiet: only the microphone is worth a warning.
        said.extend(
            summary
                .filled
                .iter()
                .filter(|(t, _)| *t == Track::Mic)
                .filter_map(missing),
        );
        // An empty title keeps the automatic one.
        if let Err(e) = renamed
            && !self.title.text.trim().is_empty()
        {
            said.push(format!("O título não foi salvo: {e:#}"));
        }
        (!said.is_empty()).then(|| said.join(" "))
    }
}

fn paper() -> rune::Color {
    rgb(0xf3f5f6)
}
fn soft() -> rune::Color {
    rgb(0xaeb6bd)
}
fn panel() -> rune::Color {
    rgb(0x221e25)
}
fn border() -> rune::Color {
    rgb(0x3d3740)
}
/// The orange as text over the dark background.
fn glow() -> rune::Color {
    rgb(0xff6a45)
}

pub fn view(r: &Recording, cx: &mut Cx<State>) -> El {
    cx.titlebar_height(62.0);
    let header = row()
        .w_full()
        .h(62.0)
        .px(26.0)
        .gap(24.0)
        .items_center()
        .fill(panel())
        .window_drag()
        .border_sides([0.0, 0.0, 1.0, 0.0], border())
        .child(brand(glow(), glow()))
        .child(text("/  Captura").font(body(14.0, 400.0)).color(soft()))
        .child(spacer())
        .child(local_only(soft()))
        .child(window_controls(paper(), border()));
    let main = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(44.0)
        .child(title(r))
        .child(scale(r))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .max_h(368.0)
                .gap(12.0)
                .children(r.tracks.iter().map(|t| track(r, *t))),
        )
        .child(transport(r));
    let tracks = if r.tracks.len() == 2 {
        "2 faixas separadas"
    } else {
        "1 faixa"
    };
    let state = if r.is_paused() {
        "em pausa"
    } else {
        "salvando no disco"
    };
    let foot = row()
        .w_full()
        .h(74.0)
        .px(44.0)
        .items_center()
        .fill(panel())
        .border_sides([1.0, 0.0, 0.0, 0.0], border())
        .child(
            text(format!("{tracks}  /  {state}"))
                .font(mono(13.0))
                .color(paper()),
        )
        .child(spacer())
        .child(
            text("Pode minimizar: a gravação continua.")
                .font(mono(13.0))
                .color(paper()),
        );
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(main)
        .child(foot)
}

fn title(r: &Recording) -> El {
    let style = heading(25.0);
    let end = |s: &mut State| {
        if let Some(r) = s.recording() {
            r.renaming = false;
        }
    };
    let name = if r.renaming {
        row()
            .gap(12.0)
            .items_center()
            .child(
                text_input(&r.title, style)
                    .key("title")
                    .label("Título da gravação")
                    .color(paper())
                    .caret_color(glow())
                    .w(460.0)
                    .border_sides([0.0, 0.0, 2.0, 0.0], glow())
                    .on_edit_opt(|s: &mut State| s.recording().map(|r| &mut r.title))
                    .on_submit(move |s: &mut State, _: &mut Tx| end(s)),
            )
            .child(icon_button("title-done", "Pronto", CHECK, 18.0, paper()).on_press(end))
    } else {
        row()
            .gap(12.0)
            .min_w(0.0)
            .shrink()
            .items_center()
            .child(
                text(r.title.text.as_str())
                    .font(style)
                    .color(paper())
                    .truncate(),
            )
            .child(
                icon_button("title-edit", "Mudar o título", PENCIL, 18.0, paper()).on_press(
                    |s: &mut State, tx: &mut Tx| {
                        if let Some(r) = s.recording() {
                            r.renaming = true;
                            tx.focus("title", false);
                        }
                    },
                ),
            )
    };
    let paused = r.is_paused();
    let color = if paused { soft() } else { glow() };
    row()
        .w_full()
        .h(96.0)
        .items_center()
        .gap(18.0)
        .child(name)
        .child(spacer())
        .child(el().size(12.0, 12.0).radius(6.0).fill(color))
        .child(
            text(if paused { "EM PAUSA" } else { "GRAVANDO" })
                .font(body(14.0, 700.0).tracking(2.0))
                .color(color),
        )
}

const PANEL_WIDTH: f32 = 254.0;

/// The times along the wave, the newest at the right edge.
fn scale(r: &Recording) -> El {
    let now = r.elapsed().as_millis() as i64;
    let label = |back: i64| {
        let at = now - back;
        text(if at < 0 {
            String::new()
        } else {
            short_clock(at)
        })
        .font(mono(13.0))
        .color(soft())
    };
    row()
        .w_full()
        .h(26.0)
        .pl(PANEL_WIDTH)
        .justify_between()
        .children([20_000, 15_000, 10_000, 5_000, 0].map(label))
}

fn track(r: &Recording, track: Track) -> El {
    let (color, glyph, number, source) = match track {
        Track::Mic => (glow(), MIC, "01", r.microphone.as_str()),
        Track::Sys => (rgb(0xf1eff2), COMPUTER, "02", "Som do computador"),
    };
    let wave = &r.waves[track as usize];
    let level = wave.iter().rev().take(4).copied().fold(0.0, f32::max);
    let decibels = 20.0 * level.max(1e-6).log10();
    let shown = if decibels <= -60.0 {
        "  – dB".to_owned()
    } else {
        format!("{:>3.0} dB", decibels).replace('-', "−")
    };
    let name = row()
        .gap(12.0)
        .items_center()
        .child(icon(glyph, 20.0).color(color))
        .child(text(number).font(body(18.0, 700.0)).color(color))
        .child(text(track.label()).font(body(18.0, 700.0)).color(color));
    let meter = row()
        .gap(12.0)
        .items_center()
        .child(meter(&format!("meter-{number}"), decibels, color))
        .child(text(shown).font(mono(13.0)).color(color));
    let about = col()
        .w(PANEL_WIDTH)
        .h_full()
        .px(22.0)
        .justify_center()
        .gap(10.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], border())
        .child(name)
        .child(
            text(source)
                .font(body(14.0, 400.0))
                .color(soft())
                .truncate()
                .w_full(),
        )
        .child(el().h(4.0))
        .child(meter);
    row()
        .key(number)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .max_h(178.0)
        .border(1.0, border())
        .fill(panel())
        .child(about)
        .child(
            scope(&format!("scope-{number}"), wave, color)
                .grow(1.0)
                .h_full(),
        )
}

fn meter(key: &str, decibels: f32, color: rune::Color) -> El {
    const STEPS: usize = 16;
    let lit = ((decibels + 60.0) / 60.0 * STEPS as f32).round() as usize;
    let mut shape = Shape::new();
    for i in 0..STEPS {
        shape = shape.rect(
            [i as f32 * 8.0, 0.0, 5.0, 16.0],
            if i < lit { color } else { rgb(0x4a434e) },
        );
    }
    canvas(shape).key(key.to_owned()).size(128.0, 16.0)
}

fn scope(key: &str, wave: &VecDeque<f32>, color: rune::Color) -> El {
    const HEIGHT: f32 = 176.0;
    let width = BARS as f32 * 3.0;
    let mut shape = Shape::new();
    for i in 1..8 {
        let x = width / 8.0 * i as f32;
        shape = shape.line([x, 0.0], [x, HEIGHT], 1.0, LineCap::Butt, rgb(0x2c2730));
    }
    for i in 1..4 {
        let y = HEIGHT / 4.0 * i as f32;
        shape = shape.line([0.0, y], [width, y], 1.0, LineCap::Butt, rgb(0x262129));
    }
    let empty = BARS - wave.len();
    for (i, level) in wave.iter().enumerate() {
        // Quiet speech peaks near 0.05: the root makes it visible without flattening the loud.
        let half = 1.0 + level.sqrt() * (HEIGHT / 2.0 - 8.0);
        let x = (empty + i) as f32 * 3.0 + 1.5;
        shape = shape.line(
            [x, HEIGHT / 2.0 - half],
            [x, HEIGHT / 2.0 + half],
            2.0,
            LineCap::Butt,
            color,
        );
    }
    canvas(shape.view_box(width, HEIGHT))
        .key(key.to_owned())
        .fill(rgb(0x100e12))
}

fn transport(r: &Recording) -> El {
    let big = |e: El| e.h(50.0).radius(4.0).px(22.0);
    let time = clock(r.elapsed().as_millis() as i64);
    let time = if time.len() < 8 {
        format!("0{time}")
    } else {
        time
    };
    let paused = r.is_paused();
    let (label, glyph) = if paused {
        ("Continuar", PLAY)
    } else {
        ("Pausar", PAUSE)
    };
    let pause = pressable(
        big(row())
            .gap(12.0)
            .items_center()
            .fill(rgb(0x2b262e))
            .border(1.0, border()),
        "pause",
        label,
    )
    .hover(white().alpha(0.08))
    .child(icon(glyph, 18.0).color(paper()))
    .child(text(label).font(body(16.0, 700.0)).color(paper()))
    .on_press(|s: &mut State| {
        if let Some(r) = s.recording() {
            r.toggle_pause();
        }
    });
    let stop = pressable(
        big(row()).gap(12.0).items_center().fill(fire()),
        "stop",
        "Parar e salvar",
    )
    .hover(white().alpha(0.16))
    .focus_ring(2.0, 2.0, white())
    .child(el().size(12.0, 12.0).fill(ink()))
    .child(text("Parar e salvar").font(body(16.0, 700.0)).color(ink()))
    .on_press(State::stop_recording);
    row()
        .w_full()
        .h(136.0)
        .gap(26.0)
        .items_center()
        .child(text(time).font(mono(66.0).tracking(-3.0)).color(white()))
        .child(spacer())
        .child(pause)
        .child(stop)
}
