//! Captures the microphone and the computer's sound.
//!
//! One thread talks to the sound system (PipeWire or Core Audio) and only
//! copies audio out; another writes to disk, so a slow disk never drops sound.
use crate::store::{SAMPLE_RATE, Track, free_bytes};
use crate::writer::TrackWriter;
use anyhow::{Result, anyhow};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg_attr(target_os = "linux", path = "capture/linux.rs")]
#[cfg_attr(target_os = "macos", path = "capture/macos.rs")]
mod backend;

pub use backend::{access, ask_access, devices};
#[cfg(target_os = "macos")]
pub(crate) use backend::{check, pcm_format};
#[cfg(target_os = "linux")]
pub(crate) use backend::{connect, format_pod};

const MIN_FREE_BYTES: u64 = 64 << 20;
const TICK: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct Options {
    /// `Device::name`; `None` follows the system's default microphone.
    pub mic: Option<String>,
    pub system: bool,
    /// Output to listen to; `None` follows the system's default output.
    pub output: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Device {
    /// What the system knows it by: PipeWire node name, or Core Audio UID.
    pub name: String,
    pub description: String,
    pub default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Devices {
    pub microphones: Vec<Device>,
    pub outputs: Vec<Device>,
}

/// Whether the system lets this app listen to what `Options` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    /// The system has to ask the person first (`ask_access`).
    Undecided,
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

/// Where the captured sound goes.
#[derive(Clone)]
struct Intake {
    messages: mpsc::Sender<Message>,
    levels: Arc<Levels>,
    clock: Arc<Clock>,
}

impl Intake {
    /// 16 kHz mono s16le whose last sample was captured `waited` ago.
    fn sound(&self, track: Track, pcm: Vec<u8>, waited: Duration) {
        let (elapsed, paused) = self.clock.read();
        if pcm.is_empty() || paused {
            return;
        }
        let peak = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes(*s).unsigned_abs())
            .max();
        let peak = f32::from(peak.unwrap_or(0)) / 32768.0;
        let level = &self.levels.0[track as usize];
        // Only the capture thread raises it; a reader resetting in between is harmless.
        if peak > f32::from_bits(level.load(Ordering::Relaxed)) {
            level.store(peak.to_bits(), Ordering::Relaxed);
        }
        let captured = elapsed.saturating_sub(waited);
        let _ = self.messages.send(Message::Audio(track, pcm, captured));
    }

    fn problem(&self, track: Option<Track>, text: String) {
        let _ = self.messages.send(Message::Problem(track, text));
    }
}

#[derive(Debug)]
pub struct Summary {
    pub duration: Duration,
    /// Per track, how much was filled with silence because nothing arrived.
    pub filled: Vec<(Track, Duration)>,
    pub problems: Vec<String>,
}

pub struct Recorder {
    quit: backend::Quitter,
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
        let (quit, quit_requests) = backend::channel();
        let levels = Arc::new(Levels::default());
        let alive = Arc::new(AtomicBool::new(true));
        let clock = Arc::new(Clock::new());

        let capture = {
            let wanted = options.clone();
            let intake = Intake {
                messages,
                levels: levels.clone(),
                clock: clock.clone(),
            };
            std::thread::Builder::new()
                .name("tipiti-capture".into())
                .spawn(move || {
                    if let Err(error) = backend::run_loop(wanted, intake, quit_requests, &ready) {
                        // Nobody listens once the loop has started; run_loop reports through `intake` then.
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

    /// False once recording ended by itself (disk full, sound system gone).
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
    let mut last_tick = None;
    let mut last_space = Instant::now();
    loop {
        // Everything captured until this moment has been written. When the disk
        // is slow it falls behind the clock, and what is missing is still in the
        // queue: filling up to the clock would add that time twice.
        let mut reached = None;
        match inbox.recv_timeout(TICK) {
            Ok(Message::Audio(track, pcm, elapsed)) => {
                if let Some((_, writer)) = writers.iter_mut().find(|(t, _)| *t == track) {
                    writer.push(&pcm, elapsed)?;
                }
                reached = Some(elapsed);
            }
            Ok(Message::Problem(track, text)) => {
                problems.push(match track {
                    Some(track) => format!("{}: {text}", track.label()),
                    None => text,
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => reached = Some(clock.read().0),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(reached) = reached
            && last_tick.is_none_or(|t: Instant| t.elapsed() >= TICK)
        {
            last_tick = Some(Instant::now());
            for (_, writer) in &mut writers {
                writer.tick(reached)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_disk_does_not_add_time() {
        let tmp = tempfile::tempdir().unwrap();
        let clock = Clock {
            started: Instant::now() - Duration::from_secs(10),
            pauses: Mutex::default(),
        };
        let (messages, inbox) = mpsc::channel();
        // Ten seconds of both tracks waiting to be written.
        for i in 1..=100 {
            for track in Track::ALL {
                let at = Duration::from_millis(i * 100);
                messages
                    .send(Message::Audio(track, vec![1; 3200], at))
                    .unwrap();
            }
        }
        drop(messages);
        let summary = write_loop(tmp.path(), &Track::ALL, &inbox, &clock).unwrap();
        assert_eq!(summary.duration, Duration::from_secs(10));
        assert!(summary.filled.iter().all(|(_, d)| d.is_zero()));
    }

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
