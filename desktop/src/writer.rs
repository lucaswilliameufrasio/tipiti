//! Writes one track to 5-minute PCM files, kept in step with the clock.
//!
//! Each track comes from its own device. A device can start late, stall or
//! send nothing at all, so missing time is filled with silence: sample N of
//! both tracks is always the same moment of the recording. Audio that comes
//! after its time was filled is left out, for the same reason.
use crate::store::{SAMPLE_RATE, SEGMENT_SAMPLES, Track, segment_name};
use anyhow::Result;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SYNC_EVERY: Duration = Duration::from_secs(5);
/// Delivery jitter below this is normal and left alone.
const TOLERANCE_MS: u64 = 250;
/// A device silent for this long is filled in without waiting for it.
const STALL_MS: u64 = 1500;

pub struct TrackWriter {
    dir: PathBuf,
    track: Track,
    file: Option<File>,
    index: u32,
    in_file: u64,
    written: u64,
    filled: u64,
    last_sync: Instant,
}

fn samples_in(ms: u64) -> u64 {
    ms * SAMPLE_RATE / 1000
}

impl TrackWriter {
    pub fn new(dir: PathBuf, track: Track) -> Self {
        Self {
            dir,
            track,
            file: None,
            index: 0,
            in_file: 0,
            written: 0,
            filled: 0,
            last_sync: Instant::now(),
        }
    }

    /// Audio that ended `elapsed` after the recording started.
    pub fn push(&mut self, pcm: &[u8], elapsed: Duration) -> Result<()> {
        let pcm = &pcm[..pcm.len() & !1];
        let end = samples_in(elapsed.as_millis() as u64);
        let expected = end.saturating_sub(pcm.len() as u64 / 2);
        if expected > self.written + samples_in(TOLERANCE_MS) {
            self.silence(expected - self.written)?;
        }
        let ahead = self.written.saturating_sub(expected);
        if ahead > samples_in(TOLERANCE_MS) {
            return self.write(pcm.get(ahead as usize * 2..).unwrap_or_default());
        }
        self.write(pcm)
    }

    /// Called regularly, so a silent device does not hold the track back.
    pub fn tick(&mut self, elapsed: Duration) -> Result<()> {
        let now = samples_in(elapsed.as_millis() as u64);
        if now > self.written + samples_in(STALL_MS) {
            self.silence(now - samples_in(TOLERANCE_MS) - self.written)?;
        }
        if self.last_sync.elapsed() >= SYNC_EVERY {
            self.sync()?;
        }
        Ok(())
    }

    /// Pads to `samples` so both tracks end together, then closes the file.
    pub fn finish(&mut self, samples: u64) -> Result<()> {
        self.silence(samples.saturating_sub(self.written))?;
        self.sync()?;
        self.file = None;
        Ok(())
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    /// Samples of silence added because the device sent nothing.
    pub fn filled(&self) -> u64 {
        self.filled
    }

    fn silence(&mut self, samples: u64) -> Result<()> {
        const ZEROS: [u8; 8192] = [0; 8192];
        let mut left = samples * 2;
        while left > 0 {
            let n = left.min(ZEROS.len() as u64);
            self.write(&ZEROS[..n as usize])?;
            left -= n;
        }
        self.filled += samples;
        Ok(())
    }

    fn write(&mut self, mut pcm: &[u8]) -> Result<()> {
        while !pcm.is_empty() {
            if self.file.is_none() || self.in_file == SEGMENT_SAMPLES {
                self.sync()?;
                let path = self.dir.join(segment_name(self.track, self.index));
                self.file = Some(File::create_new(path)?);
                self.index += 1;
                self.in_file = 0;
            }
            let room = ((SEGMENT_SAMPLES - self.in_file) * 2) as usize;
            let (now, rest) = pcm.split_at(room.min(pcm.len()));
            if let Some(file) = &mut self.file {
                file.write_all(now)?;
            }
            self.in_file += now.len() as u64 / 2;
            self.written += now.len() as u64 / 2;
            pcm = rest;
        }
        Ok(())
    }

    fn sync(&mut self) -> Result<()> {
        if let Some(file) = &self.file {
            file.sync_data()?;
        }
        self.last_sync = Instant::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{samples, segments};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_late_or_stalled_device_stays_in_step() {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = TrackWriter::new(tmp.path().into(), Track::Sys);
        let chunk = vec![1u8; 3200]; // 100 ms
        w.push(&chunk, ms(1100)).unwrap(); // started 1 s late
        assert_eq!(w.written(), samples_in(1100));
        w.push(&chunk, ms(1300)).unwrap(); // 100 ms of jitter: untouched
        assert_eq!(w.written(), samples_in(1200));
        w.tick(ms(5000)).unwrap(); // stalled
        assert_eq!(w.written(), samples_in(4750));
        w.finish(samples_in(6000)).unwrap();
        assert_eq!(samples(tmp.path(), Track::Sys), samples_in(6000));
        assert_eq!(w.filled(), samples_in(6000 - 200));
    }

    #[test]
    fn audio_that_comes_after_its_time_was_filled_does_not_push_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = TrackWriter::new(tmp.path().into(), Track::Mic);
        w.tick(ms(5250)).unwrap(); // filled up to 5 s
        let second = vec![1u8; 32_000];
        for end in 1..=7 {
            w.push(&second, ms(end * 1000)).unwrap();
        }
        assert_eq!(w.written(), samples_in(7000));
        assert_eq!(w.filled(), samples_in(5000));
    }

    #[test]
    fn splits_every_five_minutes_without_losing_samples() {
        let tmp = tempfile::tempdir().unwrap();
        let mut w = TrackWriter::new(tmp.path().into(), Track::Mic);
        w.finish(SEGMENT_SAMPLES * 2 + 7).unwrap();
        assert_eq!(segments(tmp.path(), Track::Mic).len(), 3);
        assert_eq!(samples(tmp.path(), Track::Mic), SEGMENT_SAMPLES * 2 + 7);
    }

    #[test]
    fn never_overwrites_existing_audio() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("mic-0000.pcm"), b"xx").unwrap();
        assert!(
            TrackWriter::new(tmp.path().into(), Track::Mic)
                .push(&[0; 4], ms(0))
                .is_err()
        );
    }
}
