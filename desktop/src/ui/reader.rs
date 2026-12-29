//! Reading: the text, the sound, search, corrections and export.
use super::*;
use crate::player::Player;
use crate::search::{self, Match};
use crate::transcript::{self, Transcript, passage_at, short_clock};
use rune::{Cursor, Drag, Phase, ScrollSpec, Span, el, text_input};
use std::time::Duration;

pub const TICK: Duration = Duration::from_millis(100);
const SPEEDS: [u32; 4] = [100, 125, 150, 200];

pub struct Reader {
    dir: PathBuf,
    pub title: String,
    created_at: i64,
    duration_ms: i64,
    pub transcript: Transcript,
    /// `None` when there is no sound output; the text still works.
    player: Option<Player>,
    position_ms: i64,
    playing: bool,
    speed: usize,
    muted: bool,
    current: Option<usize>,
    query: TextEdit,
    matches: Vec<Match>,
    hit: usize,
    correcting: Option<(usize, TextEdit)>,
}

impl Reader {
    pub fn open(item: &Item) -> Result<(Self, Option<String>)> {
        let transcript = transcript::read(&item.dir)?;
        let (player, problem) = match Player::open(&item.dir) {
            Ok(player) => (Some(player), None),
            Err(e) => (None, Some(format!("Sem som para ouvir a gravação: {e:#}"))),
        };
        Ok((Self::with(item, transcript, player), problem))
    }

    pub fn with(item: &Item, transcript: Transcript, player: Option<Player>) -> Self {
        Self {
            dir: item.dir.clone(),
            title: item.meta.title.clone(),
            created_at: item.meta.created_at,
            duration_ms: item.duration_ms,
            transcript,
            player,
            position_ms: 0,
            playing: false,
            speed: 0,
            muted: false,
            current: None,
            query: TextEdit::new(""),
            matches: Vec::new(),
            hit: 0,
            correcting: None,
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn at(&mut self, ms: i64, playing: bool) {
        self.position_ms = ms;
        self.playing = playing;
        self.current = passage_at(&self.transcript.passages, ms);
    }

    #[cfg(any(test, debug_assertions))]
    pub fn look_for(&mut self, query: &str, hit: usize) {
        self.query = TextEdit::new(query);
        self.matches = search::search(&self.transcript.passages, query);
        self.hit = hit;
    }

    pub fn correct(&mut self, passage: usize) {
        let edit = TextEdit::new(self.transcript.passages[passage].text.clone());
        self.correcting = Some((passage, edit));
    }

    pub fn correcting_mut(&mut self) -> Option<&mut (usize, TextEdit)> {
        self.correcting.as_mut()
    }

    /// For the header of an exported Markdown.
    pub fn summary(&self) -> String {
        format!(
            "Gravada em {}, {}",
            home::long_date(self.created_at),
            short_clock(self.duration_ms)
        )
    }

    /// Follows the player. True while it plays.
    pub fn advance(&mut self, tx: &mut Tx) -> bool {
        let Some(player) = &self.player else {
            return false;
        };
        let was = self.playing;
        self.playing = player.is_playing();
        self.position_ms = player.position_ms();
        let current = passage_at(&self.transcript.passages, self.position_ms)
            .filter(|_| self.playing || self.current.is_some());
        if current != self.current {
            self.current = current;
            if self.playing
                && let Some(i) = current
            {
                self.show(i, tx);
            }
        }
        self.playing || was
    }

    fn show(&self, passage: usize, tx: &mut Tx) {
        tx.scroll_center_unless_visible_in("passages", self.transcript.passages[passage].id());
    }

    pub fn toggle(&mut self, tx: &mut Tx) {
        if let Some(player) = &self.player {
            player.play(!self.playing);
            self.playing = !self.playing;
            tx.wake_after(TICK);
        }
    }

    fn seek(&mut self, ms: i64) {
        self.position_ms = ms.clamp(0, self.duration_ms);
        self.current = passage_at(&self.transcript.passages, self.position_ms);
        if let Some(player) = &self.player {
            player.seek(self.position_ms);
        }
    }

    pub fn skip(&mut self, by_ms: i64) {
        self.seek(self.position_ms + by_ms);
    }

    fn hear(&mut self, passage: usize, tx: &mut Tx) {
        self.seek(self.transcript.passages[passage].t0);
        if !self.playing {
            self.toggle(tx);
        }
    }

    fn search(&mut self, tx: &mut Tx) {
        self.matches = search::search(&self.transcript.passages, &self.query.text);
        self.go_to(0, tx);
    }

    fn go_to(&mut self, hit: usize, tx: &mut Tx) {
        self.hit = hit;
        if let Some(m) = self.matches.get(hit) {
            self.show(m.passage, tx);
            tx.scroll_into_view_in("hits", format!("hit-{hit}"));
        }
    }

    /// Enter goes on to the next one, and round to the first.
    fn next_hit(&mut self, tx: &mut Tx) {
        if !self.matches.is_empty() {
            self.go_to((self.hit + 1) % self.matches.len(), tx);
        }
    }

    fn save_correction(&mut self) -> Result<()> {
        let Some((i, edit)) = &self.correcting else {
            return Ok(());
        };
        let mut edits = self.transcript.edits.clone();
        let mut passage = self.transcript.passages[*i].clone();
        passage.correct(&mut edits, &edit.text);
        transcript::write_edits(&self.dir, &edits)?;
        self.transcript.passages[*i] = passage;
        self.transcript.edits = edits;
        self.correcting = None;
        self.matches = search::search(&self.transcript.passages, &self.query.text);
        self.hit = self.hit.min(self.matches.len().saturating_sub(1));
        Ok(())
    }
}

/// Runs on the open reader; handlers only know the whole state.
fn on(s: &mut State, f: impl FnOnce(&mut Reader)) {
    if let Some(reader) = s.reader() {
        f(reader);
    }
}

fn save(s: &mut State) {
    let saved = s.reader().map_or(Ok(()), Reader::save_correction);
    s.check(saved);
}

pub fn view(s: &State, r: &Reader, cx: &mut Cx<State>) -> El {
    cx.titlebar_height(74.0);
    let mut header = row()
        .w_full()
        .h(74.0)
        .pl(bar_margin(cx, 48.0))
        .pr(24.0)
        .gap(26.0)
        .items_center()
        .window_drag()
        .border_sides([0.0, 0.0, 2.0, 0.0], ink())
        .child(brand(accent(), ink()))
        .child(spacer())
        .child(
            pressable(
                row().h(40.0).px(10.0).gap(10.0).items_center(),
                "back",
                "Voltar para as gravações",
            )
            .hover(ink().alpha(0.08))
            .child(icon(BACK, 18.0).color(ink()))
            .child(text("Gravações").font(body(16.0, 400.0)).color(ink()))
            .on_press(State::go_home),
        )
        .child(
            pressable(
                row()
                    .h(40.0)
                    .px(16.0)
                    .gap(10.0)
                    .items_center()
                    .border(1.0, line()),
                "export",
                "Exportar",
            )
            .hover(ink().alpha(0.08))
            .child(icon(EXPORT, 18.0).color(ink()))
            .child(text("Exportar").font(body(14.0, 700.0)).color(ink()))
            .child(icon(DOWN, 16.0).color(ink()))
            .on_press(|s: &mut State| s.menu = Some(Menu::Export)),
        )
        .children(window_controls(ink(), line()));
    if s.menu == Some(Menu::Export) {
        let item = |f: Format| {
            menu_item(f.extension(), f.label(), false)
                .on_press(move |s: &mut State, tx: &mut Tx| s.export(f, tx))
        };
        header = header.child(menu("export", 180.0, Format::ALL.map(item)));
    }
    let main = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(54.0)
        .pt(36.0)
        .gap(if cx.window_width() < 1160.0 {
            28.0
        } else {
            64.0
        })
        .child(document(r))
        .child(margin(r));
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(main)
        .child(foot(r))
}

fn document(r: &Reader) -> El {
    let mut facts = vec![home::long_date(r.created_at), short_clock(r.duration_ms)];
    if let Some(at) = r.transcript.truncated.first() {
        facts.push(format!("Pode faltar texto perto de {}", short_clock(*at)));
    }
    if !r.transcript.passages.is_empty() {
        facts.push("Clique em um trecho para ouvir.".into());
    }
    let about = text(facts.join("   /   "))
        .font(body(14.0, 400.0))
        .color(muted())
        .truncate();
    let count = r.transcript.passages.len();
    let passages = if count == 0 {
        text("Nenhuma fala foi encontrada nesta gravação.")
            .font(body(18.0, 400.0))
            .color(muted())
            .pt(24.0)
    } else {
        col()
            .key("passages")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(16.0)
            .child(col().w_full().virtual_rows(
                count,
                76.0,
                |s: &State, i| match &s.screen {
                    Screen::Reader(r) => r.transcript.passages[i].id().into(),
                    _ => i.to_string().into(),
                },
                |s: &State, i| match &s.screen {
                    Screen::Reader(r) => passage(r, i),
                    _ => el(),
                },
            ))
    };
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .child(
            text(r.title.as_str())
                .font(heading(40.0))
                .color(ink())
                .truncate(),
        )
        .child(about)
        .child(el().h(8.0))
        .child(passages)
}

fn passage(r: &Reader, i: usize) -> El {
    let p = &r.transcript.passages[i];
    let current = r.current == Some(i);
    let when = col()
        .w(92.0)
        .gap(4.0)
        .child(
            text(short_clock(p.t0))
                .font(digits(16.0, 700.0))
                .color(accent()),
        )
        .child(text(p.track.label()).font(body(14.0, 400.0)).color(muted()));
    let line_of = row().w_full().pl(15.0).py(11.0).gap(6.0).items_center();
    let line_of = if current {
        line_of.border_sides([0.0, 0.0, 0.0, 4.0], accent())
    } else {
        line_of
    };
    if let Some((_, edit)) = r.correcting.as_ref().filter(|(at, _)| *at == i) {
        let cancel = |s: &mut State| on(s, |r| r.correcting = None);
        return line_of.child(when.self_start()).child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .child(
                    text_input(edit, body(18.0, 400.0).lh(27.0))
                        .key("correction")
                        .label("Texto corrigido")
                        .color(ink())
                        .w_full()
                        .px(10.0)
                        .py(10.0)
                        .border(2.0, ink())
                        .on_edit_opt(|s: &mut State| {
                            s.reader()?.correcting_mut().map(|(_, edit)| edit)
                        })
                        .on_submit(|s: &mut State, _: &mut Tx| save(s))
                        .on_input_key(move |s: &mut State, key: &KeyEvent, _: &mut Tx| {
                            let escape = key.key == Key::Escape;
                            if escape {
                                cancel(s);
                            }
                            escape
                        }),
                )
                .child(
                    row()
                        .gap(10.0)
                        .items_center()
                        .child(button("correction-save", "Salvar", ink(), white()).on_press(save))
                        .child(outlined("correction-cancel", "Cancelar").on_press(cancel))
                        .child(
                            text("Deixe vazio para voltar ao texto original.")
                                .font(body(13.0, 400.0))
                                .color(muted())
                                .truncate(),
                        ),
                ),
        );
    }
    let found = r.matches.iter().filter(|m| m.passage == i).map(|m| Span {
        color: Some(accent()),
        underline: Some(accent()),
        weight: Some(600.0),
        ..Span::new(m.range.start, m.range.end)
    });
    let words = text(p.text.as_str())
        .font(body(18.0, if current { 600.0 } else { 400.0 }).lh(27.0))
        .color(ink())
        .spans(found.collect::<Vec<_>>())
        .wrap()
        .grow(1.0)
        .min_w(0.0);
    let label = if p.edited() { "Corrigido" } else { "Corrigir" };
    let fix = pressable(
        row()
            .h(32.0)
            .w(104.0)
            .justify_end()
            .px(8.0)
            .gap(8.0)
            .items_center(),
        "fix",
        "Corrigir este trecho",
    )
    .hover(accent().alpha(0.08))
    .child(icon(PENCIL, 14.0).color(accent()))
    .child(text(label).font(body(13.0, 700.0)).color(accent()))
    .on_press(move |s: &mut State, tx: &mut Tx| {
        on(s, |r| {
            r.correct(i);
            tx.focus("correction", false);
        });
    });
    let fix = if current || p.edited() {
        fix
    } else {
        fix.group_opacity(0.0, 1.0)
    };
    line_of
        .cursor(Cursor::Pointer)
        .hover_group()
        .hover(ink().alpha(0.04))
        .on_press(move |s: &mut State, tx: &mut Tx| on(s, |r| r.hear(i, tx)))
        .label(format!(
            "Ouvir a partir de {}: {}",
            short_clock(p.t0),
            p.text
        ))
        .focusable(true)
        .focus_ring(2.0, -2.0, fire())
        .child(when)
        .child(words)
        .child(fix)
}

fn margin(r: &Reader) -> El {
    let field = text_input(&r.query, body(16.0, 400.0))
        .key("query")
        .label("Buscar no texto")
        .placeholder("Palavra ou frase", muted())
        .color(ink())
        .grow(1.0)
        .on_edit_opt(|s: &mut State| s.reader().map(|r| &mut r.query))
        .on_input_change(|s: &mut State, tx: &mut Tx| on(s, |r| r.search(tx)))
        .on_submit(|s: &mut State, tx: &mut Tx| on(s, |r| r.next_hit(tx)));
    let mut query = row()
        .w_full()
        .h(44.0)
        .gap(10.0)
        .items_center()
        .border_sides([0.0, 0.0, 2.0, 0.0], ink())
        .child(icon(SEARCH, 18.0).color(ink()))
        .child(field);
    if !r.query.text.is_empty() {
        query = query.child(
            icon_button("query-clear", "Limpar busca", CLOSE, 16.0, ink()).on_press(
                |s: &mut State, tx: &mut Tx| {
                    on(s, |r| {
                        r.query = TextEdit::new("");
                        r.search(tx);
                    });
                },
            ),
        );
    }
    let searched = r.query.text.trim().chars().count() >= 2;
    let count = match r.matches.len() {
        _ if !searched => String::new(),
        0 => "Nada encontrado".into(),
        n => format!(
            "{} de {n} {}",
            r.hit + 1,
            if n == 1 {
                "ocorrência"
            } else {
                "ocorrências"
            }
        ),
    };
    let hits = col()
        .key("hits")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(16.0)
        .child(col().w_full().virtual_rows(
            r.matches.len(),
            81.0,
            |_: &State, i| format!("hit-{i}").into(),
            |s: &State, i| match &s.screen {
                Screen::Reader(r) => hit(r, i),
                _ => el(),
            },
        ));
    let formats = Format::ALL.map(|f| {
        outlined(&format!("export-{}", f.extension()), f.label())
            .label(format!("Exportar como {}", f.label()))
            .on_press(move |s: &mut State, tx: &mut Tx| s.export(f, tx))
    });
    col()
        .w(306.0)
        .h_full()
        .pl(32.0)
        .pt(8.0)
        .pb(28.0)
        .gap(10.0)
        .border_sides([0.0, 0.0, 0.0, 1.0], line())
        .child(text("Buscar no texto").font(heading(23.0)).color(ink()))
        .child(query)
        .child(
            text(count)
                .font(body(14.0, 400.0))
                .color(muted())
                .role("status"),
        )
        .child(hits)
        .child(text("Exportar como").font(body(14.0, 400.0)).color(muted()))
        .child(row().gap(10.0).children(formats))
}

fn hit(r: &Reader, i: usize) -> El {
    let m = &r.matches[i];
    let p = &r.transcript.passages[m.passage];
    let active = r.hit == i;
    let (back, time, words) = if active {
        (ink(), white(), white())
    } else {
        (white(), accent(), ink())
    };
    let excerpt = search::excerpt(&p.text, &m.range);
    let hit = pressable(
        col().w_full().h(81.0).justify_center().gap(4.0),
        "go",
        &format!("{}: {excerpt}", short_clock(p.t0)),
    )
    .pl(if active { 14.0 } else { 6.0 })
    .pr(6.0)
    .fill(back)
    .hover(words.alpha(0.08))
    .border_sides([0.0, 0.0, 1.0, 0.0], line())
    .child(
        text(short_clock(p.t0))
            .font(digits(15.0, 700.0))
            .color(time),
    )
    .child(
        text(excerpt)
            .font(body(15.0, 400.0))
            .color(words)
            .truncate(),
    )
    .on_press(move |s: &mut State, tx: &mut Tx| on(s, |r| r.go_to(i, tx)));
    el().w_full().child(hit)
}

fn foot(r: &Reader) -> El {
    let (label, glyph) = if r.playing {
        ("Pausar", PAUSE)
    } else {
        ("Ouvir", PLAY)
    };
    let play = pressable(row().size(50.0, 48.0).center().fill(ink()), "play", label)
        .hover(white().alpha(0.14))
        .child(icon(glyph, 20.0).color(white()))
        .on_press(|s: &mut State, tx: &mut Tx| on(s, |r| r.toggle(tx)));
    let jump = |key: &str, label: &str, sign: &str, by: i64| {
        pressable(row().size(44.0, 40.0).center(), key, label)
            .hover(ink().alpha(0.08))
            .child(text(sign).font(digits(14.0, 600.0)).color(ink()))
            .on_press(move |s: &mut State| on(s, |r| r.skip(by)))
    };
    let share = (r.position_ms as f32 / r.duration_ms.max(1) as f32).clamp(0.0, 1.0);
    let bar = row()
        .key("seek")
        .role("slider")
        .label("Posição na gravação")
        .grow(1.0)
        .min_w(80.0)
        .h(32.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .on_drag(|s: &mut State, drag: &mut Drag, _: &mut Tx| {
            let share = (drag.x / drag.w.max(1.0)).clamp(0.0, 1.0);
            // While dragging only the picture moves; the sound follows on release.
            on(s, |r| match drag.phase {
                Phase::Up => r.seek((f64::from(share) * r.duration_ms as f64) as i64),
                _ => r.position_ms = (f64::from(share) * r.duration_ms as f64) as i64,
            });
        })
        .child(el().h(4.0).grow(share.max(0.0001)).fill(fire()))
        .child(el().h(4.0).grow((1.0 - share).max(0.0001)).fill(line()));
    let speed = SPEEDS[r.speed];
    let speed = if speed == 100 {
        "1×".to_owned()
    } else {
        format!("{}×", speed as f32 / 100.0).replace('.', ",")
    };
    let sound = if r.muted {
        ("Ligar o som", MUTED)
    } else {
        ("Desligar o som", SOUND)
    };
    let time = |ms: i64| text(short_clock(ms)).font(digits(16.0, 400.0)).color(ink());
    row()
        .w_full()
        .h(82.0)
        .px(54.0)
        .gap(18.0)
        .items_center()
        .fill(white())
        .border_sides([2.0, 0.0, 0.0, 0.0], ink())
        .child(play)
        .child(jump("rewind", "Voltar 10 segundos", "−10", -10_000))
        .child(jump("forward", "Avançar 10 segundos", "+10", 10_000))
        .child(time(r.position_ms))
        .child(bar)
        .child(time(r.duration_ms))
        .child(
            pressable(
                row().size(56.0, 40.0).center(),
                "speed",
                &format!("Velocidade: {speed}"),
            )
            .hover(ink().alpha(0.08))
            .child(text(speed).font(digits(16.0, 500.0)).color(ink()))
            .on_press(|s: &mut State| {
                on(s, |r| {
                    r.speed = (r.speed + 1) % SPEEDS.len();
                    if let Some(player) = &r.player {
                        player.set_speed(SPEEDS[r.speed]);
                    }
                });
            }),
        )
        .child(
            icon_button("sound", sound.0, sound.1, 20.0, ink()).on_press(|s: &mut State| {
                on(s, |r| {
                    r.muted = !r.muted;
                    if let Some(player) = &r.player {
                        player.set_muted(r.muted);
                    }
                });
            }),
        )
}
