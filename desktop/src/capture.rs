//! Captures the microphone and the computer's sound through PipeWire.
//!
//! One thread runs the PipeWire loop and only copies audio out; another writes
//! to disk, so a slow disk never makes PipeWire drop sound.
use crate::store::{SAMPLE_RATE, Track, free_bytes};
use crate::writer::TrackWriter;
use anyhow::{Context, Result, anyhow, bail};
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::Pod;
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MIN_FREE_BYTES: u64 = 64 << 20;
const TICK: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct Options {
    /// PipeWire node name; `None` follows the system's default microphone.
    pub mic: Option<String>,
    pub system: bool,
    /// Output to listen to; `None` follows the system's default output.
    pub output: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Device {
    /// PipeWire node name.
    pub name: String,
    pub description: String,
    pub default: bool,
}

enum Message {
    Audio(Track, Vec<u8>, Duration),
    Problem(Option<Track>, String),
}

struct Quit;

/// Recording time: the wall clock without the pauses.
struct Clock {
    started: Instant,
    pauses: Mutex<(Duration, Option<Instant>)>,
}

impl Clock {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            pauses: Mutex::default(),
        }
    }

    /// The time so far, and whether it is stopped.
    fn read(&self) -> (Duration, bool) {
        let pauses = self.pauses.lock().unwrap_or_else(|e| e.into_inner());
        let until = pauses.1.unwrap_or_else(Instant::now);
        (
            until.duration_since(self.started).saturating_sub(pauses.0),
            pauses.1.is_some(),
        )
    }

    fn pause(&self, on: bool) {
        let mut pauses = self.pauses.lock().unwrap_or_else(|e| e.into_inner());
        match (on, pauses.1) {
            (true, None) => pauses.1 = Some(Instant::now()),
            (false, Some(since)) => *pauses = (pauses.0 + since.elapsed(), None),
            _ => {}
        }
    }
}

/// Peak level of each track, 0 to 1, for the meters.
#[derive(Default)]
struct Levels([AtomicU32; 2]);

#[derive(Debug)]
pub struct Summary {
    pub duration: Duration,
    /// Per track, how much was filled with silence because nothing arrived.
    pub filled: Vec<(Track, Duration)>,
    pub problems: Vec<String>,
}

pub struct Recorder {
    quit: pw::channel::Sender<Quit>,
    capture: JoinHandle<()>,
    writer: JoinHandle<Result<Summary>>,
    levels: Arc<Levels>,
    alive: Arc<AtomicBool>,
    clock: Arc<Clock>,
}

impl Recorder {
    pub fn start(dir: &Path, options: Options) -> Result<Self> {
        let lock = File::create(dir.join("recording.lock"))?;
        lock.lock()?;

        let (messages, inbox) = mpsc::channel();
        let (ready, is_ready) = mpsc::channel();
        let (quit, quit_requests) = pw::channel::channel();
        let levels = Arc::new(Levels::default());
        let alive = Arc::new(AtomicBool::new(true));
        let clock = Arc::new(Clock::new());

        let capture = {
            let (levels, tracks, clock) = (levels.clone(), options.clone(), clock.clone());
            std::thread::Builder::new()
                .name("tipiti-capture".into())
                .spawn(move || {
                    if let Err(error) =
                        run_loop(tracks, messages, levels, quit_requests, clock, &ready)
                    {
                        // Nobody listens once the loop has started; run_loop reports through `messages` then.
                        let _ = ready.send(Err(error));
                    }
                })?
        };
        let opened = is_ready
            .recv()
            .unwrap_or_else(|_| Err(anyhow!("a captura terminou antes de começar")));
        if let Err(error) = opened {
            drop(lock);
            let _ = std::fs::remove_file(dir.join("recording.lock"));
            return Err(error);
        }

        let tracks: Vec<Track> = Track::ALL
            .into_iter()
            .filter(|t| *t == Track::Mic || options.system)
            .collect();
        let (dir, quitter, alive_flag) = (dir.to_owned(), quit.clone(), alive.clone());
        let writer_clock = clock.clone();
        let writer = std::thread::Builder::new()
            .name("tipiti-writer".into())
            .spawn(move || {
                let result = write_loop(&dir, &tracks, &inbox, &writer_clock);
                alive_flag.store(false, Ordering::Release);
                let _ = quitter.send(Quit);
                // Keep the file when writing failed: the list shows it as interrupted.
                if result.is_ok() {
                    std::fs::remove_file(dir.join("recording.lock"))?;
                }
                drop(lock);
                result
            })?;
        Ok(Self {
            quit,
            capture,
            writer,
            levels,
            alive,
            clock,
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.clock.read().0
    }

    /// Sound during a pause is thrown away and takes no time in the recording.
    pub fn pause(&self, on: bool) {
        self.clock.pause(on);
    }

    pub fn is_paused(&self) -> bool {
        self.clock.read().1
    }

    /// False once recording ended by itself (disk full, PipeWire gone).
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    /// Highest peak since the last call.
    pub fn take_level(&self, track: Track) -> f32 {
        f32::from_bits(self.levels.0[track as usize].swap(0, Ordering::Relaxed))
    }

    pub fn stop(self) -> Result<Summary> {
        let _ = self.quit.send(Quit);
        self.capture
            .join()
            .map_err(|_| anyhow!("a captura falhou"))?;
        self.writer
            .join()
            .map_err(|_| anyhow!("a escrita em disco falhou"))?
    }
}

fn write_loop(
    dir: &Path,
    tracks: &[Track],
    inbox: &mpsc::Receiver<Message>,
    clock: &Clock,
) -> Result<Summary> {
    let mut writers: Vec<(Track, TrackWriter)> = tracks
        .iter()
        .map(|t| (*t, TrackWriter::new(dir.to_owned(), *t)))
        .collect();
    let mut problems = Vec::new();
    let mut last_tick = Instant::now();
    let mut last_space = Instant::now();
    loop {
        match inbox.recv_timeout(TICK) {
            Ok(Message::Audio(track, pcm, elapsed)) => {
                if let Some((_, writer)) = writers.iter_mut().find(|(t, _)| *t == track) {
                    writer.push(&pcm, elapsed)?;
                }
            }
            Ok(Message::Problem(track, text)) => {
                problems.push(match track {
                    Some(track) => format!("{}: {text}", track.label()),
                    None => text,
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if last_tick.elapsed() >= TICK {
            last_tick = Instant::now();
            for (_, writer) in &mut writers {
                writer.tick(clock.read().0)?;
            }
        }
        if last_space.elapsed() >= Duration::from_secs(10) {
            last_space = Instant::now();
            if free_bytes(dir)? < MIN_FREE_BYTES {
                problems.push(
                    "Pouco espaço livre: a gravação parou e o áudio até aqui foi salvo.".into(),
                );
                break;
            }
        }
    }
    let end = writers.iter().map(|(_, w)| w.written()).max().unwrap_or(0);
    for (_, writer) in &mut writers {
        writer.finish(end)?;
    }
    let time = |samples: u64| Duration::from_millis(samples * 1000 / SAMPLE_RATE);
    Ok(Summary {
        duration: time(end),
        filled: writers
            .iter()
            .map(|(t, w)| (*t, time(w.filled())))
            .collect(),
        problems,
    })
}

pub(crate) fn connect() -> Result<(pw::main_loop::MainLoopRc, pw::core::CoreRc)> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context
        .connect_rc(None)
        .context("não foi possível falar com o PipeWire")?;
    Ok((mainloop, core))
}

fn run_loop(
    options: Options,
    messages: mpsc::Sender<Message>,
    levels: Arc<Levels>,
    quit: pw::channel::Receiver<Quit>,
    clock: Arc<Clock>,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    let (mainloop, core) = connect()?;
    let _quit = quit.attach(mainloop.loop_(), {
        let mainloop = mainloop.clone();
        move |_| mainloop.quit()
    });
    let _core = core
        .add_listener_local()
        .error({
            let (mainloop, messages) = (mainloop.clone(), messages.clone());
            move |id, _, _, text| {
                if id == pw::core::PW_ID_CORE {
                    let _ = messages.send(Message::Problem(
                        None,
                        format!("O PipeWire parou: {text}. O áudio até aqui foi salvo."),
                    ));
                    mainloop.quit();
                }
            }
        })
        .register();

    let mut streams = Vec::new();
    for track in Track::ALL {
        if track == Track::Sys && !options.system {
            continue;
        }
        let mut props = properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Communication",
            *pw::keys::APP_NAME => "Tipiti",
            *pw::keys::NODE_NAME => format!("tipiti-{}", track.prefix()),
        };
        match track {
            Track::Sys => {
                props.insert(*pw::keys::STREAM_CAPTURE_SINK, "true");
                target(&mut props, options.output.as_deref());
            }
            Track::Mic => target(&mut props, options.mic.as_deref()),
        }
        let stream = pw::stream::StreamRc::new(core.clone(), "Tipiti", props)?;
        let listener = stream
            .add_local_listener::<()>()
            .state_changed({
                let messages = messages.clone();
                move |_, _, _, new| {
                    if let pw::stream::StreamState::Error(text) = new {
                        let _ = messages.send(Message::Problem(Some(track), text));
                    }
                }
            })
            .process({
                let (messages, levels, clock) = (messages.clone(), levels.clone(), clock.clone());
                move |stream, _| {
                    while let Some(mut buffer) = stream.dequeue_buffer() {
                        let Some(data) = buffer.datas_mut().first_mut() else {
                            continue;
                        };
                        let (offset, size) =
                            (data.chunk().offset() as usize, data.chunk().size() as usize);
                        let Some(pcm) = data.data().and_then(|d| d.get(offset..offset + size))
                        else {
                            continue;
                        };
                        let (elapsed, paused) = clock.read();
                        if pcm.is_empty() || paused {
                            continue;
                        }
                        let peak = pcm
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|s| i16::from_le_bytes(*s).unsigned_abs())
                            .max();
                        let peak = f32::from(peak.unwrap_or(0)) / 32768.0;
                        let level = &levels.0[track as usize];
                        // Only this thread raises it; a reader resetting in between is harmless.
                        if peak > f32::from_bits(level.load(Ordering::Relaxed)) {
                            level.store(peak.to_bits(), Ordering::Relaxed);
                        }
                        let _ = messages.send(Message::Audio(track, pcm.to_vec(), elapsed));
                    }
                }
            })
            .register()?;

        let format = format_pod()?;
        let mut params = [Pod::from_bytes(&format).context("formato de áudio inválido")?];
        stream.connect(
            spa::utils::Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )?;
        streams.push((stream, listener));
    }
    drop(messages);
    let _ = ready.send(Ok(()));
    mainloop.run();
    Ok(())
}

fn target(props: &mut pw::properties::PropertiesBox, name: Option<&str>) {
    if let Some(name) = name {
        props.insert("target.object", name);
    }
}

/// 16 kHz mono s16le, what the engine reads. PipeWire resamples and mixes down.
pub(crate) fn format_pod() -> Result<Vec<u8>> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::S16LE);
    info.set_rate(SAMPLE_RATE as u32);
    info.set_channels(1);
    let mut position = info.position();
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let cursor = std::io::Cursor::new(Vec::new());
    let (cursor, _) =
        spa::pod::serialize::PodSerializer::serialize(cursor, &spa::pod::Value::Object(object))
            .map_err(|e| anyhow!("formato de áudio inválido: {e:?}"))?;
    Ok(cursor.into_inner())
}

#[derive(Clone, Debug, Default)]
pub struct Devices {
    pub microphones: Vec<Device>,
    pub outputs: Vec<Device>,
}

/// Microphones and sound outputs PipeWire knows about, the default ones marked.
pub fn devices() -> Result<Devices> {
    let (mainloop, core) = connect()?;
    let registry = core.get_registry_rc()?;
    let found: Rc<RefCell<Devices>> = Rc::default();
    // Microphone, output.
    let defaults: Rc<RefCell<[Option<String>; 2]>> = Rc::default();
    let metadata = Rc::new(RefCell::new(Vec::new()));
    let pending = Rc::new(Cell::new(None));
    let failed: Rc<RefCell<Option<String>>> = Rc::default();

    let _registry = registry
        .add_listener_local()
        .global({
            let (registry, found, defaults) = (registry.clone(), found.clone(), defaults.clone());
            move |global| {
                let Some(props) = global.props else { return };
                if global.type_ == ObjectType::Node {
                    let mut found = found.borrow_mut();
                    let list = match props.get("media.class") {
                        Some("Audio/Source" | "Audio/Source/Virtual") => &mut found.microphones,
                        Some("Audio/Sink") => &mut found.outputs,
                        _ => return,
                    };
                    let name = props.get("node.name").unwrap_or_default().to_owned();
                    let description = props.get("node.description").unwrap_or(&name).to_owned();
                    list.push(Device {
                        name,
                        description,
                        default: false,
                    });
                }
                if global.type_ == ObjectType::Metadata
                    && props.get("metadata.name") == Some("default")
                {
                    let Ok(object) = registry.bind::<pw::metadata::Metadata, _>(global) else {
                        return;
                    };
                    let defaults = defaults.clone();
                    let listener = object
                        .add_listener_local()
                        .property(move |_, key, _, value| {
                            let kind = match key {
                                Some("default.audio.source") => 0,
                                Some("default.audio.sink") => 1,
                                _ => return 0,
                            };
                            defaults.borrow_mut()[kind] = value
                                .and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
                                .and_then(|v| Some(v.get("name")?.as_str()?.to_owned()));
                            0
                        })
                        .register();
                    metadata.borrow_mut().push((object, listener));
                }
            }
        })
        .register();
    let _core = core
        .add_listener_local()
        .done({
            let (mainloop, pending) = (mainloop.clone(), pending.clone());
            move |_, seq| {
                if pending.get() == Some(seq) {
                    mainloop.quit();
                }
            }
        })
        .error({
            let (mainloop, failed) = (mainloop.clone(), failed.clone());
            move |_, _, _, text| {
                *failed.borrow_mut() = Some(text.to_owned());
                mainloop.quit();
            }
        })
        .register();
    // Twice: the first round lists the objects, the second brings the default's value.
    for _ in 0..2 {
        pending.set(Some(core.sync(0)?));
        mainloop.run();
        if let Some(text) = failed.borrow_mut().take() {
            bail!("o PipeWire respondeu com erro: {text}");
        }
    }
    let [microphone, output] = defaults.take();
    let mut found = found.take();
    for (list, default) in [
        (&mut found.microphones, microphone),
        (&mut found.outputs, output),
    ] {
        for device in list {
            device.default = Some(&device.name) == default.as_ref();
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_leaves_pauses_out() {
        let clock = Clock::new();
        clock.pause(true);
        clock.pause(true);
        let (at, paused) = clock.read();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(clock.read(), (at, true));
        assert!(paused);
        clock.pause(false);
        let (after, paused) = clock.read();
        assert!(
            !paused && after - at < Duration::from_millis(20),
            "{after:?} {at:?}"
        );
    }
}
