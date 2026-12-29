//! Plays both tracks of a recording together.
use crate::store::{SAMPLE_RATE, SEGMENT_SAMPLES, Track, samples, segments};
use anyhow::Result;
use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

#[cfg_attr(target_os = "linux", path = "player/linux.rs")]
#[cfg_attr(target_os = "macos", path = "player/macos.rs")]
mod backend;

/// Both tracks added up, read from anywhere.
struct Mixer {
    tracks: Vec<Vec<File>>,
    total: u64,
}

impl Mixer {
    fn open(dir: &Path) -> Result<Self> {
        let mut tracks = Vec::new();
        for track in Track::ALL {
            tracks.push(
                segments(dir, track)
                    .into_iter()
                    .map(File::open)
                    .collect::<Result<_, _>>()?,
            );
        }
        let total = Track::ALL
            .iter()
            .map(|t| samples(dir, *t))
            .max()
            .unwrap_or(0);
        Ok(Self { tracks, total })
    }

    /// Samples from `start`, silence outside the recording.
    fn read(&self, start: i64, out: &mut [f32]) {
        out.fill(0.0);
        let skip = (-start).clamp(0, out.len() as i64) as usize;
        let out = &mut out[skip..];
        let mut bytes = vec![0; out.len() * 2];
        for files in &self.tracks {
            let mut at = start.max(0) as u64;
            let mut done = 0;
            while done < out.len() {
                let Some(file) = files.get((at / SEGMENT_SAMPLES) as usize) else {
                    break;
                };
                let inside = at % SEGMENT_SAMPLES;
                let want = ((SEGMENT_SAMPLES - inside) as usize).min(out.len() - done);
                let n = file
                    .read_at(&mut bytes[..want * 2], inside * 2)
                    .unwrap_or(0)
                    / 2;
                if n == 0 {
                    break;
                }
                for (o, s) in out[done..]
                    .iter_mut()
                    .zip(bytes[..n * 2].as_chunks::<2>().0)
                {
                    *o += f32::from(i16::from_le_bytes(*s));
                }
                done += n;
                at += n as u64;
            }
        }
    }
}

const HOP: usize = 320; // 20 ms
const SEARCH: usize = 160;

/// Changes speed without changing the voice's pitch (WSOLA): pieces of 40 ms
/// are overlapped where they match best. At 1x the best match is the sound
/// that follows, so the audio comes out untouched.
struct Stretch {
    position: f64,
    tail: Option<Vec<f32>>,
    ready: VecDeque<i16>,
}

impl Stretch {
    fn at(position: u64) -> Self {
        Self {
            position: position as f64,
            tail: None,
            ready: VecDeque::new(),
        }
    }

    fn step(&mut self, speed: f64, read: &impl Fn(i64, &mut [f32])) {
        let start = self.position as i64;
        let mut region = [0.0; SEARCH * 2 + HOP * 2];
        read(start - SEARCH as i64, &mut region);
        let offset = match &self.tail {
            Some(tail) => best_match(&region, tail),
            None => SEARCH,
        };
        let piece = &region[offset..offset + HOP * 2];
        for i in 0..HOP {
            let mix = match &self.tail {
                Some(tail) => {
                    let w = i as f32 / HOP as f32;
                    tail[i] * (1.0 - w) + piece[i] * w
                }
                None => piece[i],
            };
            self.ready.push_back(mix.clamp(-32768.0, 32767.0) as i16);
        }
        self.tail = Some(piece[HOP..].to_vec());
        self.position += HOP as f64 * speed;
    }
}

fn best_match(region: &[f32], tail: &[f32]) -> usize {
    let score = |offset: usize| {
        let piece = &region[offset..offset + HOP];
        let (mut dot, mut energy) = (0.0, 1.0);
        for (a, b) in piece.iter().zip(tail) {
            dot += a * b;
            energy += a * a;
        }
        dot / f32::sqrt(energy)
    };
    // The middle first: silence matches everywhere and must not drift.
    let mut best = (SEARCH, score(SEARCH));
    for offset in 0..=SEARCH * 2 {
        let s = score(offset);
        if s > best.1 * 1.0001 {
            best = (offset, s);
        }
    }
    best.0
}

const NO_SEEK: u64 = u64::MAX;

struct Shared {
    position: AtomicU64,
    seek: AtomicU64,
    playing: AtomicBool,
    muted: AtomicBool,
    speed: AtomicU32,
    failed: AtomicBool,
}

pub struct Player {
    shared: Arc<Shared>,
    output: backend::Output,
    total: u64,
}

fn to_ms(samples: u64) -> i64 {
    (samples * 1000 / SAMPLE_RATE) as i64
}

impl Player {
    pub fn open(dir: &Path) -> Result<Self> {
        let mixer = Mixer::open(dir)?;
        let total = mixer.total;
        let shared = Arc::new(Shared {
            position: AtomicU64::new(0),
            seek: AtomicU64::new(NO_SEEK),
            playing: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            speed: AtomicU32::new(100),
            failed: AtomicBool::new(false),
        });
        let output = backend::Output::open(mixer, shared.clone())?;
        Ok(Self {
            shared,
            output,
            total,
        })
    }

    pub fn play(&self, on: bool) {
        if on && self.shared.position.load(Ordering::Relaxed) >= self.total {
            self.seek(0);
        }
        self.shared.playing.store(on, Ordering::Relaxed);
        self.output.active(on);
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    /// The sound system went away while playing.
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }

    pub fn seek(&self, ms: i64) {
        let at = (ms.max(0) as u64 * SAMPLE_RATE / 1000).min(self.total);
        self.shared.seek.store(at, Ordering::Relaxed);
        self.shared.position.store(at, Ordering::Relaxed);
    }

    pub fn position_ms(&self) -> i64 {
        let seek = self.shared.seek.load(Ordering::Relaxed);
        to_ms(if seek == NO_SEEK {
            self.shared.position.load(Ordering::Relaxed).min(self.total)
        } else {
            seek
        })
    }

    pub fn total_ms(&self) -> i64 {
        to_ms(self.total)
    }

    /// In hundredths: 100 is the normal speed.
    pub fn set_speed(&self, percent: u32) {
        self.shared
            .speed
            .store(percent.clamp(50, 300), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }
}

/// Writes the next samples as s16le.
fn fill(mixer: &Mixer, shared: &Shared, stretch: &mut Stretch, out: &mut [u8]) {
    let seek = shared.seek.swap(NO_SEEK, Ordering::Relaxed);
    if seek != NO_SEEK {
        *stretch = Stretch::at(seek);
    }
    let playing = shared.playing.load(Ordering::Relaxed);
    let muted = shared.muted.load(Ordering::Relaxed);
    let speed = f64::from(shared.speed.load(Ordering::Relaxed)) / 100.0;
    for sample in out.as_chunks_mut::<2>().0 {
        if playing && stretch.ready.is_empty() && stretch.position < mixer.total as f64 {
            stretch.step(speed, &|start, region| mixer.read(start, region));
        }
        let value = if playing {
            stretch.ready.pop_front().unwrap_or(0)
        } else {
            0
        };
        *sample = if muted { 0 } else { value }.to_le_bytes();
    }
    let heard = (stretch.position - stretch.ready.len() as f64 * speed).max(0.0) as u64;
    // A seek that arrived meanwhile wins: position_ms reads it first.
    shared
        .position
        .store(heard.min(mixer.total), Ordering::Relaxed);
    if playing && heard >= mixer.total {
        shared.playing.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::segment_name;

    fn tone(i: i64) -> f32 {
        (i as f32 * 0.08).sin() * 9000.0 + (i as f32 * 0.013).sin() * 4000.0
    }

    fn play(speed: f64, seconds: usize) -> Vec<i16> {
        let mut s = Stretch::at(0);
        while s.position < (seconds as u64 * SAMPLE_RATE) as f64 {
            s.step(speed, &|start, out| {
                out.iter_mut()
                    .enumerate()
                    .for_each(|(i, o)| *o = tone(start + i as i64))
            });
        }
        s.ready.into()
    }

    fn crossings(pcm: &[i16]) -> usize {
        pcm.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count()
    }

    #[test]
    fn normal_speed_does_not_touch_the_sound() {
        for (i, got) in play(1.0, 2).into_iter().enumerate() {
            assert!((f32::from(got) - tone(i as i64)).abs() <= 1.5, "sample {i}");
        }
    }

    #[test]
    fn double_speed_halves_the_time_and_keeps_the_pitch() {
        let (normal, fast) = (play(1.0, 10), play(2.0, 10));
        assert!(fast.len().abs_diff(normal.len() / 2) <= HOP);
        let pitch = |pcm: &[i16]| crossings(pcm) as f64 / pcm.len() as f64;
        assert!((pitch(&fast) / pitch(&normal) - 1.0).abs() < 0.03);
    }

    #[test]
    fn mixes_tracks_across_files_and_past_the_end() {
        let tmp = tempfile::tempdir().unwrap();
        let pcm = |v: i16, n: usize| v.to_le_bytes().repeat(n);
        std::fs::write(
            tmp.path().join(segment_name(Track::Mic, 0)),
            pcm(100, SEGMENT_SAMPLES as usize),
        )
        .unwrap();
        std::fs::write(tmp.path().join(segment_name(Track::Mic, 1)), pcm(200, 2)).unwrap();
        std::fs::write(
            tmp.path().join(segment_name(Track::Sys, 0)),
            pcm(5, SEGMENT_SAMPLES as usize),
        )
        .unwrap();
        let mixer = Mixer::open(tmp.path()).unwrap();
        assert_eq!(mixer.total, SEGMENT_SAMPLES + 2);
        let mut out = [0.0; 5];
        mixer.read(SEGMENT_SAMPLES as i64 - 1, &mut out);
        assert_eq!(out, [105.0, 200.0, 200.0, 0.0, 0.0]);
        mixer.read(-2, &mut out);
        assert_eq!(out, [0.0, 0.0, 105.0, 105.0, 105.0]);
    }
}
