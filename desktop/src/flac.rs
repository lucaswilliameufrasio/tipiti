//! Audio of transcribed recordings, kept as FLAC: the same samples in about
//! 60% of the space.
//!
//! A `.pcm` file is deleted only after its `.flac` is on disk and was read
//! back equal to it. While both exist the `.pcm` counts, so stopping at any
//! point loses nothing. The engine reads only `.pcm`: `unpack` brings them back.
use crate::store::{self, Lock, SAMPLE_RATE, Track};
use anyhow::{Context, Result, anyhow, bail};
use claxon::frame::FrameReader;
use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr, MetadataBlockData};
use flacenc::error::Verify;
use flacenc::source::MemSource;
use std::fs::{self, File};
use std::io::{Cursor, ErrorKind, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Samples per FLAC frame: about a quarter of a second.
const FRAME: usize = 4096;
/// Frame numbers and sizes are read from here instead of the whole file.
const SEEK_TABLE: u8 = 3;

/// One audio file, read from anywhere.
pub enum Segment {
    Raw(File),
    Flac(Box<Flac>),
}

pub struct Flac {
    file: File,
    total: u64,
    /// First sample and position in the file of each frame.
    frames: Vec<(u64, u64)>,
    end: u64,
    /// The last frame decoded; playback asks for it many times.
    last: Mutex<(usize, Vec<i32>)>,
}

impl Segment {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        Ok(match is_raw(path) {
            true => Self::Raw(file),
            false => Self::Flac(Box::new(
                Flac::open(file).with_context(|| format!("áudio ilegível: {}", path.display()))?,
            )),
        })
    }

    pub fn samples(&self) -> u64 {
        match self {
            Self::Raw(file) => file.metadata().map_or(0, |m| m.len() / 2),
            Self::Flac(flac) => flac.total,
        }
    }

    /// Fills `out` from sample `at`; less than all of it at the end.
    pub fn read(&self, at: u64, out: &mut [i16]) -> Result<usize> {
        match self {
            Self::Raw(file) => {
                let mut bytes = vec![0; out.len() * 2];
                let mut got = 0;
                while got < bytes.len() {
                    match file.read_at(&mut bytes[got..], at * 2 + got as u64)? {
                        0 => break,
                        n => got += n,
                    }
                }
                let samples = bytes[..got].as_chunks::<2>().0;
                for (o, s) in out.iter_mut().zip(samples) {
                    *o = i16::from_le_bytes(*s);
                }
                Ok(samples.len())
            }
            Self::Flac(flac) => flac.read(at, out),
        }
    }
}

impl Flac {
    fn open(file: File) -> Result<Self> {
        let mut head = [0; 4];
        file.read_exact_at(&mut head, 0)?;
        if &head != b"fLaC" {
            bail!("não é um arquivo FLAC");
        }
        let (mut at, mut total, mut frames) = (4, 0, Vec::new());
        loop {
            file.read_exact_at(&mut head, at)?;
            let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
            let mut body = vec![0; size];
            file.read_exact_at(&mut body, at + 4)?;
            at += 4 + size as u64;
            match head[0] & 0x7f {
                0 if size >= 18 => {
                    total = number(&body[10..18]) & 0xf_ffff_ffff;
                }
                SEEK_TABLE => {
                    let points = body.as_chunks::<18>().0.iter();
                    frames = points
                        .map(|p| (number(&p[..8]), number(&p[8..16])))
                        .collect();
                }
                _ => {}
            }
            if head[0] & 0x80 != 0 {
                break;
            }
        }
        frames.iter_mut().for_each(|f| f.1 += at);
        let end = file.metadata()?.len();
        let ordered = frames.is_sorted_by(|a, b| a.0 < b.0 && a.1 < b.1);
        if frames.first() != Some(&(0, at)) || !ordered || frames[frames.len() - 1].1 >= end {
            bail!("falta o índice do áudio");
        }
        Ok(Self {
            file,
            total,
            frames,
            end,
            last: Mutex::new((usize::MAX, Vec::new())),
        })
    }

    fn read(&self, mut at: u64, out: &mut [i16]) -> Result<usize> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let mut done = 0;
        while done < out.len() && at < self.total {
            let index = self.frames.partition_point(|f| f.0 <= at) - 1;
            if last.0 != index {
                let buffer = std::mem::take(&mut last.1);
                last.0 = usize::MAX;
                last.1 = self.decode(index, buffer)?;
                last.0 = index;
            }
            let inside = (at - self.frames[index].0) as usize;
            let left = last.1.get(inside..).unwrap_or_default();
            if left.is_empty() {
                bail!("falta um pedaço do áudio");
            }
            let n = left.len().min(out.len() - done);
            for (o, s) in out[done..].iter_mut().zip(&left[..n]) {
                *o = *s as i16;
            }
            done += n;
            at += n as u64;
        }
        Ok(done)
    }

    fn decode(&self, index: usize, buffer: Vec<i32>) -> Result<Vec<i32>> {
        let start = self.frames[index].1;
        let end = self.frames.get(index + 1).map_or(self.end, |f| f.1);
        let mut bytes = vec![0; (end - start) as usize];
        self.file.read_exact_at(&mut bytes, start)?;
        let block = FrameReader::new(Cursor::new(bytes))
            .read_next_or_eof(buffer)?
            .context("falta um pedaço do áudio")?;
        Ok(block.into_buffer())
    }
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, b| n << 8 | u64::from(*b))
}

fn is_raw(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "pcm")
}

fn encode(samples: &[i32]) -> Result<Vec<u8>> {
    // Its errors borrow or hold types that anyhow does not take.
    let failed = |e: &dyn std::fmt::Debug| anyhow!("não deu para compactar o áudio: {e:?}");
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| failed(&e))?;
    let source = MemSource::from_samples(samples, 1, 16, SAMPLE_RATE as usize);
    let mut stream =
        flacenc::encode_with_fixed_block_size(&config, source, FRAME).map_err(|e| failed(&e))?;
    let (mut table, mut offset) = (Vec::new(), 0u64);
    for i in 0..stream.frame_count() {
        let frame = stream.frame(i).context("bloco de áudio perdido")?;
        table.extend(((i * FRAME) as u64).to_be_bytes());
        table.extend(offset.to_be_bytes());
        table.extend((frame.block_size() as u16).to_be_bytes());
        offset += frame.count_bits() as u64 / 8;
    }
    stream.add_metadata_block(
        MetadataBlockData::new_unknown(SEEK_TABLE, &table).map_err(|e| failed(&e))?,
    );
    // The crate counts the last, shorter frame as the smallest; the format says
    // not to, and other players then misread the frame numbers.
    stream
        .stream_info_mut()
        .set_block_sizes(FRAME, FRAME)
        .map_err(|e| failed(&e))?;
    let mut sink = ByteSink::new();
    stream.write(&mut sink).map_err(|e| failed(&e))?;
    Ok(sink.into_inner())
}

/// Puts `bytes` at `to` whole or not at all, and on the disk.
fn put(to: &Path, bytes: &[u8], check: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let part = to.with_added_extension("part");
    let written = File::create(&part)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .map_err(anyhow::Error::from)
        .and_then(|()| check(&part))
        .and_then(|()| Ok(fs::rename(&part, to)?));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    // The new name must be on the disk before the old file can go.
    File::open(to.parent().context("caminho inválido")?)?.sync_all()?;
    Ok(())
}

fn pack_file(raw: &Path) -> Result<()> {
    let bytes = fs::read(raw)?;
    let samples: Vec<i32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i32::from(i16::from_le_bytes(*s)))
        .collect();
    if samples.is_empty() {
        return Ok(());
    }
    put(&raw.with_extension("flac"), &encode(&samples)?, |part| {
        let flac = Flac::open(File::open(part)?)?;
        let mut back = vec![0; samples.len()];
        let same = flac.total == samples.len() as u64
            && flac.read(0, &mut back)? == samples.len()
            && back.iter().zip(&samples).all(|(a, b)| i32::from(*a) == *b);
        if !same {
            bail!("o áudio compactado saiu diferente; o original continua aqui");
        }
        Ok(())
    })?;
    fs::remove_file(raw)?;
    Ok(())
}

/// One at a time in each recording, also between the window and the terminal.
fn hold(dir: &Path) -> Result<File> {
    let folder = File::open(dir)?;
    folder.lock()?;
    Ok(folder)
}

/// Bytes of audio that could be packed: only what is fully transcribed.
pub fn unpacked(dir: &Path) -> u64 {
    let (done, planned) = store::blocks(dir);
    if planned == 0 || done < planned || store::lock_state(dir) == Lock::Recording {
        return 0;
    }
    raw_files(dir)
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .sum()
}

fn raw_files(dir: &Path) -> Vec<PathBuf> {
    let files = Track::ALL.iter().flat_map(|t| store::segments(dir, *t));
    files.filter(|p| is_raw(p)).collect()
}

/// Packs a transcribed recording. Returns the bytes freed.
pub fn pack(dir: &Path, progress: &mut dyn FnMut(u64)) -> Result<u64> {
    let _held = hold(dir)?;
    if unpacked(dir) == 0 {
        return Ok(0);
    }
    let mut freed = 0;
    for raw in raw_files(dir) {
        let before = fs::metadata(&raw)?.len();
        pack_file(&raw)?;
        let after = fs::metadata(raw.with_extension("flac")).map_or(before, |m| m.len());
        freed += before.saturating_sub(after);
        progress(before);
    }
    Ok(freed)
}

/// Brings back the `.pcm` files, when something is left to transcribe.
pub fn unpack(dir: &Path) -> Result<()> {
    let _held = hold(dir)?;
    let (done, planned) = store::blocks(dir);
    if done >= planned {
        return Ok(());
    }
    for track in Track::ALL {
        for path in store::segments(dir, track).iter().filter(|p| !is_raw(p)) {
            let segment = Segment::open(path)?;
            let mut samples = vec![0; segment.samples() as usize];
            if segment.read(0, &mut samples)? != samples.len() {
                bail!("falta um pedaço do áudio em {}", path.display());
            }
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            put(&path.with_extension("pcm"), &bytes, |_| Ok(()))?;
        }
    }
    Ok(())
}

/// The audio files of a track. Packing may swap one between listing and opening.
pub fn open_track(dir: &Path, track: Track) -> Result<Vec<Segment>> {
    let open = || -> Result<Vec<Segment>> {
        let paths = store::segments(dir, track);
        paths.iter().map(|p| Segment::open(p)).collect()
    };
    open().or_else(|e| match e.downcast_ref::<std::io::Error>() {
        Some(io) if io.kind() == ErrorKind::NotFound => open(),
        _ => Err(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::segment_name;

    /// Something like a voice: tones, noise and silence, with the extremes.
    fn sound(n: usize) -> Vec<u8> {
        let mut noise = 1u32;
        let sample = |i: usize| {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let value = match (i / 5000) % 3 {
                0 => (i as f32 * 0.05).sin() * 9000.0 + (noise >> 22) as f32,
                1 => 0.0,
                _ => (noise >> 16) as f32 - 32768.0,
            };
            (value as i16).to_le_bytes()
        };
        (0..n).flat_map(sample).collect()
    }

    /// A folder whose transcription is finished.
    fn recording(files: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for (name, bytes) in files {
            fs::write(tmp.path().join(name), bytes).unwrap();
        }
        for track in Track::ALL {
            let out = tmp.path().join(track.transcript_dir());
            fs::create_dir(&out).unwrap();
            fs::write(out.join("plan.txt"), "tipiti-plan 1\nsamples 1\n0 1\n").unwrap();
            fs::write(out.join("block-0000.json"), "").unwrap();
        }
        tmp
    }

    #[test]
    fn packs_and_brings_back_the_same_bytes() {
        for n in [1, 31, 33, 4095, 4096, 4097, 4096 * 3 + 5, 100_000] {
            let audio = sound(n);
            let tmp = recording(&[("mic-0000.pcm", audio.clone())]);
            let dir = tmp.path();
            pack(dir, &mut |_| {}).unwrap();
            assert!(!dir.join("mic-0000.pcm").exists(), "{n}");
            assert_eq!(store::samples(dir, Track::Mic), n as u64);
            assert_eq!(unpacked(dir), 0);

            fs::remove_file(dir.join("transcript/block-0000.json")).unwrap();
            unpack(dir).unwrap();
            assert_eq!(fs::read(dir.join("mic-0000.pcm")).unwrap(), audio, "{n}");
        }
    }

    #[test]
    fn reads_from_anywhere() {
        let audio = sound(20_000);
        let tmp = recording(&[("mic-0000.pcm", audio.clone())]);
        let raw = Segment::open(&tmp.path().join("mic-0000.pcm")).unwrap();
        pack(tmp.path(), &mut |_| {}).unwrap();
        let flac = Segment::open(&tmp.path().join("mic-0000.flac")).unwrap();
        for at in [0, 4000, 4095, 4096, 12_345, 3, 19_990, 20_000, 30_000] {
            let (mut a, mut b) = ([7; 960], [7; 960]);
            let got = (
                raw.read(at, &mut a).unwrap(),
                flac.read(at, &mut b).unwrap(),
            );
            assert_eq!(got.0, got.1, "{at}");
            assert_eq!(a, b, "{at}");
        }
    }

    #[test]
    fn leaves_what_is_not_transcribed_alone() {
        let tmp = recording(&[("mic-0000.pcm", sound(500)), ("sys-0000.pcm", sound(500))]);
        fs::remove_file(tmp.path().join("transcript-sys/block-0000.json")).unwrap();
        assert_eq!(pack(tmp.path(), &mut |_| {}).unwrap(), 0);
        assert!(tmp.path().join("mic-0000.pcm").exists());
    }

    #[test]
    fn stopping_halfway_loses_nothing() {
        let audio = sound(9000);
        let name = |i| segment_name(Track::Mic, i);
        let tmp = recording(&[(&name(0), audio.clone()), (&name(1), audio.clone())]);
        let dir = tmp.path();
        // Died while writing the first one, and before deleting the second.
        fs::write(dir.join("mic-0000.flac.part"), b"fLaC").unwrap();
        fs::write(dir.join("mic-0001.flac"), b"half").unwrap();
        assert_eq!(store::samples(dir, Track::Mic), 18_000);
        pack(dir, &mut |_| {}).unwrap();
        assert!(raw_files(dir).is_empty() && !dir.join("mic-0000.flac.part").exists());
        for segment in open_track(dir, Track::Mic).unwrap() {
            let mut out = vec![0; 9000];
            assert_eq!(segment.read(0, &mut out).unwrap(), 9000);
            let bytes: Vec<u8> = out.iter().flat_map(|s| s.to_le_bytes()).collect();
            assert_eq!(bytes, audio);
        }
    }

    #[test]
    fn a_damaged_file_is_an_error_not_a_crash() {
        let tmp = recording(&[("mic-0000.pcm", sound(50_000))]);
        pack(tmp.path(), &mut |_| {}).unwrap();
        let path = tmp.path().join("mic-0000.flac");
        let good = fs::read(&path).unwrap();
        for cut in [0, 3, 30, 200, good.len() / 2, good.len() - 1] {
            fs::write(&path, &good[..cut]).unwrap();
            let read = Segment::open(&path).and_then(|s| s.read(0, &mut vec![0; 50_000]));
            assert!(read.is_err(), "{cut}");
        }
        let mut bad = good.clone();
        let middle = bad.len() / 2;
        bad[middle] ^= 0x55;
        fs::write(&path, &bad).unwrap();
        let read = Segment::open(&path).and_then(|s| s.read(0, &mut vec![0; 50_000]));
        assert!(read.is_err());
    }
}
