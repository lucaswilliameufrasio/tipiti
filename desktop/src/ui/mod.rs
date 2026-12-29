//! The window: state, what the buttons do, and the frame around the screens.
#[cfg(any(test, debug_assertions))]
mod demo;
mod home;
mod reader;
mod record;
#[cfg(test)]
mod tests;
mod theme;

use crate::capture::{self, Access, Device, Devices, Options};
use crate::engine::{Engine, Outcome};
use crate::export::{self, Format};
use crate::flac;
use crate::job::{Control, Job, Wake};
use crate::model::{self, Installed};
use crate::store::{self, Lock, Meta, Store, Track};
use anyhow::{Result, anyhow};
use reader::Reader;
use record::Recording;
use rune::{
    AppSpec, Cx, El, FileDialogOptions, Key, KeyEvent, Label, TextEdit, Titlebar, Tx, col, icon,
    row, text,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use theme::*;

pub struct Item {
    pub meta: Meta,
    pub dir: PathBuf,
    pub duration_ms: i64,
    pub done: usize,
    pub planned: usize,
    pub lock: Lock,
    /// Bytes of audio already transcribed and not packed yet.
    pub unpacked: u64,
}

impl Item {
    pub fn is_transcribed(&self) -> bool {
        self.planned > 0 && self.done >= self.planned
    }
}

pub enum Screen {
    Home,
    Recording(Box<Recording>),
    Reader(Box<Reader>),
}

/// The one menu that can be open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Microphone,
    Output,
    Export,
}

pub struct State {
    store: Store,
    wake: Wake,
    screen: Screen,
    menu: Option<Menu>,
    items: Vec<Item>,
    /// Filter by title, open when set.
    filter: Option<TextEdit>,
    devices: Devices,
    finding: Option<Job<Devices>>,
    /// Node name; `None` follows the system's default.
    microphone: Option<String>,
    /// The output recorded as the computer's sound, the same way.
    output: Option<String>,
    computer: bool,
    /// The system is asking whether we may listen; recording starts on a "yes".
    asking: Option<Job<()>>,
    transcribing: Option<(String, Job<Outcome>)>,
    queue: VecDeque<String>,
    /// Packing older recordings; new ones are packed after transcribing.
    packing: Option<Job<u64>>,
    has_model: bool,
    /// Someone asked to transcribe without the model installed.
    needs_model: bool,
    installing: Option<Job<Installed>>,
    /// The recording waiting for a "yes" before going to the trash.
    trashing: Option<String>,
    notice: Option<String>,
}

impl State {
    pub fn new(store: Store) -> Self {
        let mut state = Self {
            has_model: store.default_model().exists(),
            store,
            wake: std::sync::Arc::new(|| {}),
            screen: Screen::Home,
            menu: None,
            items: Vec::new(),
            filter: None,
            devices: Devices::default(),
            finding: None,
            microphone: None,
            output: None,
            computer: true,
            asking: None,
            transcribing: None,
            queue: VecDeque::new(),
            packing: None,
            needs_model: false,
            installing: None,
            trashing: None,
            notice: None,
        };
        state.refresh();
        state
    }

    fn refresh(&mut self) {
        let listed = self.store.list().unwrap_or_else(|e| {
            self.notice = Some(format!("Não deu para ler as gravações: {e:#}"));
            Vec::new()
        });
        let item = |(meta, dir): (Meta, PathBuf)| {
            let (done, planned) = store::blocks(&dir);
            Item {
                duration_ms: store::duration_ms(&dir) as i64,
                lock: store::lock_state(&dir),
                unpacked: flac::unpacked(&dir),
                meta,
                dir,
                done,
                planned,
            }
        };
        self.items = listed.into_iter().map(item).collect();
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.meta.id == id)
    }

    /// Shows the error, when there is one.
    fn check<T>(&mut self, result: Result<T>) -> Option<T> {
        result
            .map_err(|e| self.notice = Some(format!("{e:#}")))
            .ok()
    }

    fn find_devices(&mut self) {
        let job = Job::start(self.wake.clone(), |_| capture::devices());
        self.finding = self.check(job);
    }

    fn start_recording(&mut self, tx: &mut Tx) {
        self.menu = None;
        if self.asking.is_some() {
            return;
        }
        let options = Options {
            mic: self.microphone.clone(),
            system: self.computer,
            output: self.output.clone(),
        };
        let access = capture::access(&options);
        match self.check(access) {
            Some(Access::Granted) => {}
            Some(Access::Undecided) => {
                self.notice = Some("Responda à pergunta do sistema para começar a gravar.".into());
                let job = Job::start(self.wake.clone(), move |_| capture::ask_access(&options));
                self.asking = self.check(job);
                return;
            }
            None => return,
        }
        let started = Recording::start(
            &self.store,
            options,
            [self.microphone_name(), self.output_name()],
        );
        if let Some(recording) = self.check(started) {
            self.notice = None;
            self.screen = Screen::Recording(Box::new(recording));
            tx.wake_after(record::BAR);
        }
    }

    fn stop_recording(&mut self) {
        if let Screen::Recording(recording) = std::mem::replace(&mut self.screen, Screen::Home) {
            self.notice = recording.finish(&self.store);
            self.refresh();
        }
    }

    fn microphone_name(&self) -> String {
        in_use(&self.devices.microphones, self.microphone.as_deref())
            .map_or("Microfone padrão".into(), |d| d.description.clone())
    }

    fn output_name(&self) -> String {
        in_use(&self.devices.outputs, self.output.as_deref())
            .map_or("Saída padrão".into(), |d| d.description.clone())
    }

    /// Now, after the ones already asked for, or once the model is here.
    fn transcribe(&mut self, id: &str) {
        if !self.queue.iter().any(|q| q == id) {
            self.queue.push_back(id.to_owned());
        }
        self.needs_model = !self.has_model;
        self.next_transcription();
    }

    fn next_transcription(&mut self) {
        if self.transcribing.is_some() || !self.has_model {
            return;
        }
        let Some(id) = self.queue.pop_front() else {
            return;
        };
        let Some(dir) = self.item(&id).map(|i| i.dir.clone()) else {
            return;
        };
        let model = self.store.default_model();
        let job = Job::start(self.wake.clone(), move |control| {
            transcribe(&model, &dir, control)
        });
        self.transcribing = self.check(job).map(|job| (id, job));
    }

    fn cancel_transcription(&mut self, id: &str) {
        self.queue.retain(|q| q != id);
        if self.queue.is_empty() && self.installing.is_none() {
            self.needs_model = false;
        }
        if let Some((running, job)) = &self.transcribing
            && running == id
        {
            job.cancel();
        }
    }

    /// Recordings that can be packed, and the bytes of their audio.
    fn unpacked(&self) -> (usize, u64) {
        let sizes = self.items.iter().map(|i| i.unpacked).filter(|b| *b > 0);
        sizes.fold((0, 0), |(n, sum), bytes| (n + 1, sum + bytes))
    }

    fn pack(&mut self) {
        if self.packing.is_some() {
            return;
        }
        let total = self.unpacked().1;
        let dirs: Vec<PathBuf> = self
            .items
            .iter()
            .filter(|i| i.unpacked > 0)
            .map(|i| i.dir.clone())
            .collect();
        let job = Job::start(self.wake.clone(), move |control| {
            let (mut done, mut freed) = (0, 0);
            let mut failed = None;
            for dir in dirs.iter().filter(|d| d.exists()) {
                let packed = flac::pack(dir, &mut |bytes| {
                    done += bytes;
                    control.progress(done as f64 / total.max(1) as f64);
                });
                // One that fails does not hold the others back.
                match packed {
                    Ok(bytes) => freed += bytes,
                    Err(e) => failed = Some(e),
                }
            }
            failed.map_or(Ok(freed), Err)
        });
        self.packing = self.check(job);
    }

    fn trash(&mut self, id: &str) {
        self.trashing = None;
        let trashed = self.store.trash(id);
        if self.check(trashed).is_some() {
            self.notice = Some("A gravação está na lixeira do computador.".into());
        }
        self.refresh();
    }

    fn install_model(&mut self, from: Option<PathBuf>) {
        let to = self.store.default_model();
        let job = Job::start(self.wake.clone(), move |control| match from {
            Some(from) => model::import(&model::NANO, &from, &to, control),
            None => model::download(&model::NANO, &to, control),
        });
        self.installing = self.check(job);
    }

    fn open(&mut self, id: &str) {
        let Some(item) = self.item(id) else { return };
        let reader = Reader::open(item);
        if let Some((reader, problem)) = self.check(reader) {
            self.notice = problem;
            self.menu = None;
            self.screen = Screen::Reader(Box::new(reader));
        }
    }

    fn go_home(&mut self) {
        self.menu = None;
        self.screen = Screen::Home;
        self.refresh();
    }

    fn reader(&mut self) -> Option<&mut Reader> {
        match &mut self.screen {
            Screen::Reader(reader) => Some(reader),
            _ => None,
        }
    }

    fn recording(&mut self) -> Option<&mut Recording> {
        match &mut self.screen {
            Screen::Recording(recording) => Some(recording),
            _ => None,
        }
    }

    fn export(&mut self, format: Format, tx: &mut Tx) {
        self.menu = None;
        let Some(reader) = self.reader() else { return };
        let content = export::export(
            format,
            &reader.title,
            &reader.transcript.passages,
            &reader.summary(),
        );
        let mut options = FileDialogOptions::new().filter(format.label(), &[format.extension()]);
        options.title = format!("Exportar como {}", format.label());
        options.file_name = Some(export::file_name(&reader.title, format));
        tx.save_file(options, move |s: &mut State, answer, _| match answer {
            Ok(Some(path)) => {
                let saved = crate::transcript::write_whole(&path, content.as_bytes());
                if s.check(saved).is_some() {
                    s.notice = Some(format!("Exportado para {}", path.display()));
                }
            }
            Ok(None) => {}
            Err(e) => s.notice = Some(format!("Não deu para escolher onde salvar: {e}")),
        });
    }

    /// Whatever finished or moved since the last look. True when it shows.
    fn poll(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(found) = self.finding.as_ref().and_then(Job::poll) {
            self.finding = None;
            self.devices = self.check(found).unwrap_or_default();
            // One that was unplugged gives its place back to the default.
            for (chosen, list) in [
                (&mut self.microphone, &self.devices.microphones),
                (&mut self.output, &self.devices.outputs),
            ] {
                chosen.take_if(|name| !list.iter().any(|d| d.name == *name));
            }
            changed = true;
        }
        if let Some(answer) = self.asking.as_ref().and_then(Job::poll) {
            self.asking = None;
            self.notice = None;
            if self.check(answer).is_some() && matches!(self.screen, Screen::Home) {
                self.start_recording(tx);
            }
            changed = true;
        }
        if let Some((_, job)) = &self.transcribing {
            changed = true; // its percentage woke us
            if let Some(result) = job.poll() {
                self.transcribing = None;
                self.check(result);
                self.refresh();
                self.next_transcription();
            }
        }
        if let Some(job) = &self.packing {
            changed = true;
            if let Some(result) = job.poll() {
                self.packing = None;
                if let Some(freed) = self.check(result) {
                    self.notice = Some(format!(
                        "Áudio compactado: {} liberados. O som continua o mesmo.",
                        size(freed)
                    ));
                }
                self.refresh();
            }
        }
        if let Some(job) = &self.installing {
            changed = true;
            if let Some(result) = job.poll() {
                self.installing = None;
                self.check(result);
                self.has_model = self.store.default_model().exists();
                self.needs_model &= !self.has_model;
                self.next_transcription();
            }
        }
        match &mut self.screen {
            Screen::Home => {}
            Screen::Recording(recording) => {
                changed = true;
                if recording.advance() {
                    tx.instant();
                    tx.wake_after(record::BAR);
                } else {
                    self.stop_recording();
                }
            }
            Screen::Reader(reader) => {
                if reader.advance(tx) {
                    changed = true;
                    tx.wake_after(reader::TICK);
                }
            }
        }
        changed
    }

    /// Stops what must not be cut in the middle.
    fn close(&mut self) {
        self.stop_recording();
        if let Some((_, job)) = &self.transcribing {
            job.cancel();
        }
    }
}

/// "230 MB".
fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => "menos de 1 MB".into(),
        1_000_000..1_000_000_000 => format!("{} MB", bytes / 1_000_000),
        _ => format!("{:.1} GB", bytes as f64 / 1e9).replace('.', ","),
    }
}

fn transcribe(model: &Path, dir: &Path, control: &Control) -> Result<Outcome> {
    let tracks: Vec<Track> = Track::ALL
        .into_iter()
        .filter(|t| store::samples(dir, *t) > 0)
        .collect();
    if tracks.is_empty() {
        return Err(anyhow!("Essa gravação não tem áudio."));
    }
    flac::unpack(dir)?;
    let mut engine = Engine::open(model, 0)?;
    for (i, track) in tracks.iter().enumerate() {
        let mut progress = |p: crate::engine::Progress| {
            let part = p.done_ms as f64 / p.total_ms.max(1) as f64;
            control.progress((i as f64 + part) / tracks.len() as f64);
        };
        if engine.transcribe(dir, *track, &mut progress, &|| control.cancelled())?
            == Outcome::Cancelled
        {
            return Ok(Outcome::Cancelled);
        }
    }
    // The text is ready either way; what is left unpacked shows on the list.
    if let Err(e) = flac::pack(dir, &mut |_| {}) {
        eprintln!("tipiti: o áudio ficou sem compactar: {e:#}");
    }
    Ok(Outcome::Done)
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    let find = key.is_command('f');
    match &mut s.screen {
        Screen::Reader(reader) => match &key.key {
            _ if find => tx.focus("query", false),
            Key::Text(t) if t == " " => reader.toggle(tx),
            Key::Left => reader.skip(-10_000),
            Key::Right => reader.skip(10_000),
            Key::Escape => s.go_home(),
            _ => return false,
        },
        Screen::Home if find => home::open_filter(s, tx),
        _ => return false,
    }
    true
}

/// macOS keeps its own window buttons, on the left where people look for them.
const SYSTEM_CONTROLS: bool = cfg!(target_os = "macos");

/// Window buttons, drawn by us because the title bar is part of the design.
fn window_controls(color: rune::Color, divider: rune::Color) -> Option<El> {
    if SYSTEM_CONTROLS {
        return None;
    }
    let controls = row()
        .gap(6.0)
        .pl(18.0)
        .items_center()
        .border_sides([0.0, 0.0, 0.0, 1.0], divider)
        .child(
            icon_button("minimize", "Minimizar", MINIMIZE, 18.0, color)
                .on_press(|_: &mut State, tx: &mut Tx| tx.minimize()),
        )
        .child(
            icon_button("maximize", "Maximizar", MAXIMIZE, 18.0, color)
                .on_press(|_: &mut State, tx: &mut Tx| tx.toggle_maximized()),
        )
        .child(
            icon_button("close", "Fechar", CLOSE, 18.0, color)
                .on_press(|_: &mut State, tx: &mut Tx| tx.close_window()),
        );
    Some(controls)
}

/// Left margin of the title bar, clear of the system's window buttons.
fn bar_margin(cx: &Cx<State>, margin: f32) -> f32 {
    match cx.titlebar_inset() {
        0.0 => margin,
        inset => margin.max(inset + 24.0),
    }
}

/// Rune's own words, in the menu bar and in the menu of a text field.
fn label(label: Label<'_>) -> Option<String> {
    let words = match label {
        Label::Cut => "Recortar",
        Label::Copy => "Copiar",
        Label::Paste => "Colar",
        Label::SelectAll => "Selecionar Tudo",
        Label::Undo => "Desfazer",
        Label::Redo => "Refazer",
        Label::Menu("Edit") => "Editar",
        Label::Menu("Window") => "Janela",
        Label::Minimize => "Minimizar",
        Label::Zoom => "Zoom",
        Label::Close => "Fechar",
        Label::BringAllToFront => "Trazer Todas para a Frente",
        Label::StartDictation => "Iniciar Ditado…",
        Label::EmojiAndSymbols => "Emoji e Símbolos",
        Label::SpellingAndGrammar => "Ortografia e Gramática",
        Label::CheckSpellingWhileTyping => "Verificar Ortografia ao Digitar",
        Label::Substitutions => "Substituições",
        Label::SmartQuotes => "Aspas Inteligentes",
        Label::SmartDashes => "Travessões Inteligentes",
        Label::TextReplacement => "Substituição de Texto",
        Label::About(app) => return Some(format!("Sobre o {app}")),
        Label::Services => "Serviços",
        Label::Hide(app) => return Some(format!("Ocultar {app}")),
        Label::HideOthers => "Ocultar Outros",
        Label::ShowAll => "Mostrar Tudo",
        Label::Quit(app) => return Some(format!("Encerrar {app}")),
        _ => return None,
    };
    Some(words.into())
}

fn notice(message: &str) -> El {
    row()
        .key("notice")
        .role("status")
        .w_full()
        .px(48.0)
        .py(8.0)
        .gap(16.0)
        .items_center()
        .fill(ink())
        .child(
            text(message)
                .font(body(14.0, 500.0).lh(20.0))
                .color(white())
                .wrap()
                .grow(1.0),
        )
        .child(
            icon_button("notice-close", "Fechar aviso", CLOSE, 16.0, white())
                .on_press(|s: &mut State| s.notice = None),
        )
}

/// A list under the element keyed `anchor`; a click outside or Esc closes it.
/// The chosen device, or the system's default.
fn in_use<'a>(devices: &'a [Device], chosen: Option<&str>) -> Option<&'a Device> {
    devices.iter().find(|d| match chosen {
        Some(name) => d.name == name,
        None => d.default,
    })
}

fn menu(anchor: &str, width: f32, items: impl IntoIterator<Item = El>) -> El {
    col()
        .key("menu")
        .role("menu")
        .w(width)
        .py(6.0)
        .fill(white())
        .border(1.0, ink())
        .anchored(anchor, rune::Side::Bottom, rune::Align::End, 6.0)
        .modal(true, |s: &mut State| s.menu = None)
        .children(items)
}

fn menu_item(key: &str, label: &str, chosen: bool) -> El {
    pressable(
        row().w_full().h(40.0).px(14.0).gap(10.0).items_center(),
        key,
        label,
    )
    .role("menuitem")
    .hover(ink().alpha(0.08))
    .child(
        text(label)
            .font(body(14.0, if chosen { 700.0 } else { 500.0 }))
            .color(ink())
            .truncate()
            .grow(1.0),
    )
    .child(if chosen {
        icon(CHECK, 16.0).color(accent())
    } else {
        rune::el()
    })
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let screen = match &s.screen {
        Screen::Home => home::view(s, cx),
        Screen::Recording(recording) => record::view(recording, cx),
        Screen::Reader(reader) => reader::view(s, reader, cx),
    };
    let dark = matches!(s.screen, Screen::Recording(_));
    let root = col()
        .w_full()
        .h_full()
        .pt(cx.full_screen_top_inset())
        .fill(if dark { ink() } else { white() });
    // At the top it would sit under the system's window buttons.
    let notice = s.notice.as_deref().map(notice);
    if SYSTEM_CONTROLS {
        root.child(screen).children(notice)
    } else {
        root.children(notice).child(screen)
    }
}

const FONTS: &[&[u8]] = &[
    include_bytes!("../../assets/AdwaitaSans-Regular.ttf"),
    include_bytes!("../../../src/assets/fonts/JetBrainsMono-Medium.ttf"),
];

#[cfg(any(test, debug_assertions))]
use demo::SCENES;
#[cfg(not(any(test, debug_assertions)))]
const SCENES: &[(&str, fn(&mut State))] = &[];

/// Runs until the window closes.
pub fn run(store: Store) -> Result<()> {
    rune::set_labels(label);
    let spec = AppSpec::<State> {
        min_size: Some((960.0, 640.0)),
        scenes: SCENES,
        fonts: FONTS,
        families: ("Adwaita Sans", "JetBrains Mono"),
        setup: Some(|s, wake| {
            s.wake = wake;
            if s.devices.microphones.is_empty() {
                s.find_devices();
            }
        }),
        poll: Some(|s, _, tx| s.poll(tx)),
        on_key: Some(on_key),
        ..AppSpec::without_init("Tipiti", (1280.0, 800.0), view)
    };
    spec.with_state(State::new(store))
        .app_id("app.tipiti")
        .titlebar(
            Titlebar::new(74.0)
                .own_frame(true)
                .controls(SYSTEM_CONTROLS),
        )
        .tab_visits_controls(true)
        .on_close(|s: &mut State, _| s.close())
        .try_run()
        .map_err(|e| anyhow!(e))
}
