//! Recordings on disk, in the format of docs/formato-gravacao.md.
use crate::flac::Segment;
use crate::transcript::write_whole;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

#[cfg_attr(target_os = "linux", path = "store/trash_linux.rs")]
#[cfg_attr(target_os = "macos", path = "store/trash_macos.rs")]
mod trash;

pub const SAMPLE_RATE: u64 = 16_000;

/// Audio files hold 5 minutes each.
pub const SEGMENT_SAMPLES: u64 = 5 * 60 * SAMPLE_RATE;

/// Who is heard on a track. The file prefix is the engine's track name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    Mic,
    Sys,
}

impl Track {
    pub const ALL: [Track; 2] = [Track::Mic, Track::Sys];

    pub fn prefix(self) -> &'static str {
        match self {
            Track::Mic => "mic",
            Track::Sys => "sys",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Track::Mic => "Eu",
            Track::Sys => "Os outros",
        }
    }

    pub fn transcript_dir(self) -> &'static str {
        match self {
            Track::Mic => "transcript",
            Track::Sys => "transcript-sys",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub version: u32,
    pub id: String,
    pub title: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// `$TIPITI_HOME`, or `tipiti` inside the user's data directory.
    pub fn open_default() -> Result<Self> {
        if let Some(home) = std::env::var_os("TIPITI_HOME") {
            return Ok(Self::new(home.into()));
        }
        let home = || {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .context("HOME não está definido")
        };
        let data = if cfg!(target_os = "macos") {
            home()?.join("Library/Application Support")
        } else {
            match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
                Some(dir) => PathBuf::from(dir),
                None => home()?.join(".local/share"),
            }
        };
        Ok(Self::new(data.join("tipiti")))
    }

    pub fn default_model(&self) -> PathBuf {
        self.root
            .join("models/cohere-transcribe-2.0-nano-Q8_0.gguf")
    }

    pub fn recordings(&self) -> PathBuf {
        self.root.join("recordings")
    }

    pub fn path(&self, id: &str) -> Result<PathBuf> {
        let safe = (1..=64).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !safe {
            bail!("identificador de gravação inválido: {id}");
        }
        Ok(self.recordings().join(id))
    }

    pub fn create(&self, title: Option<String>) -> Result<(Meta, PathBuf)> {
        let now = jiff::ZonedDateTime::now();
        let id = format!(
            "{}-{}",
            now.strftime("%Y%m%d-%H%M%S"),
            suffix(now.timestamp().as_nanosecond())
        );
        let title = title.unwrap_or_else(|| now.strftime("Gravação de %d/%m às %H:%M").to_string());
        let meta = Meta {
            version: 1,
            id,
            title,
            created_at: now.timestamp().as_millisecond(),
        };
        let dir = self.path(&meta.id)?;
        fs::create_dir_all(self.recordings())?;
        fs::create_dir(&dir)
            .with_context(|| format!("não foi possível criar {}", dir.display()))?;
        fs::write(dir.join("recording.json"), serde_json::to_vec(&meta)?)?;
        Ok((meta, dir))
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let dir = self.path(id)?;
        let mut meta = read_meta(&dir).context("essa gravação não existe")?;
        meta.title = title.trim().to_owned();
        if meta.title.is_empty() {
            bail!("o título não pode ficar vazio");
        }
        write_whole(&dir.join("recording.json"), &serde_json::to_vec(&meta)?)
    }

    /// Moves a recording to the desktop's trash, from where it can be restored.
    /// Nothing is deleted: when it cannot be moved, it stays where it is.
    pub fn trash(&self, id: &str) -> Result<()> {
        let dir = self.path(id)?;
        if lock_state(&dir) == Lock::Recording {
            bail!("Essa gravação ainda está em andamento.");
        }
        trash::put(&dir.canonicalize()?, &self.root)
    }

    /// Newest first. Folders without valid metadata are skipped.
    pub fn list(&self) -> Result<Vec<(Meta, PathBuf)>> {
        let mut found = Vec::new();
        let entries = match fs::read_dir(self.recordings()) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
            Err(e) => return Err(e.into()),
        };
        for entry in entries {
            let dir = entry?.path();
            if let Some(meta) = read_meta(&dir) {
                found.push((meta, dir));
            }
        }
        found.sort_by_key(|(meta, _)| std::cmp::Reverse(meta.created_at));
        Ok(found)
    }
}

fn suffix(seed: i128) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let mut n = (seed / 1000).unsigned_abs();
    let mut out = String::new();
    for _ in 0..4 {
        out.push(ALPHABET[(n % 26) as usize] as char);
        n /= 26;
    }
    out
}

fn read_meta(dir: &Path) -> Option<Meta> {
    let meta: Meta = serde_json::from_slice(&fs::read(dir.join("recording.json")).ok()?).ok()?;
    (meta.version == 1).then_some(meta)
}

/// Audio files of a track, in order, stopping at the first missing number.
/// The `.pcm` counts while there is also a `.flac` of it (see `flac`).
pub fn segments(dir: &Path, track: Track) -> Vec<PathBuf> {
    let file = |i| {
        let raw = dir.join(segment_name(track, i));
        let packed = raw.with_extension("flac");
        [raw, packed].into_iter().find(|p| p.exists())
    };
    (0..).map_while(file).collect()
}

pub fn segment_name(track: Track, index: u32) -> String {
    format!("{}-{index:04}.pcm", track.prefix())
}

pub fn samples(dir: &Path, track: Track) -> u64 {
    segments(dir, track)
        .iter()
        .filter_map(|p| Segment::open(p).ok())
        .map(|s| s.samples())
        .sum()
}

pub fn duration_ms(dir: &Path) -> u64 {
    Track::ALL
        .iter()
        .map(|t| samples(dir, *t))
        .max()
        .unwrap_or(0)
        * 1000
        / SAMPLE_RATE
}

/// Blocks done and planned, over the tracks that have audio.
pub fn blocks(dir: &Path) -> (usize, usize) {
    let (mut done, mut planned) = (0, 0);
    for track in Track::ALL.into_iter().filter(|t| samples(dir, *t) > 0) {
        let dir = dir.join(track.transcript_dir());
        let Ok(plan) = fs::read_to_string(dir.join("plan.txt")) else {
            planned += 1; // not planned yet: something is still missing
            continue;
        };
        let total = plan.lines().count().saturating_sub(2);
        planned += total;
        done += (0..total)
            .filter(|i| dir.join(format!("block-{i:04}.json")).exists())
            .count();
    }
    (done, planned)
}

pub fn free_bytes(dir: &Path) -> Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: zeroed statvfs is a valid out parameter; the path is NUL-terminated.
    unsafe {
        let mut stat = std::mem::zeroed::<libc::statvfs>();
        if libc::statvfs(path.as_ptr(), &mut stat) != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    None,
    /// A live process is recording now.
    Recording,
    /// The recorder died: the audio so far is valid.
    Interrupted,
}

/// The recorder holds an exclusive lock on `recording.lock`, so a file left
/// behind by a dead process can be told apart from a live recording.
pub fn lock_state(dir: &Path) -> Lock {
    let Ok(file) = File::open(dir.join("recording.lock")) else {
        return Lock::None;
    };
    match file.try_lock_shared() {
        Err(TryLockError::WouldBlock) => Lock::Recording,
        _ => Lock::Interrupted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_lists_and_refuses_paths_outside() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().into());
        assert!(store.list().unwrap().is_empty());
        let (meta, dir) = store.create(Some("Aula".into())).unwrap();
        fs::write(dir.join("mic-0000.pcm"), vec![0; 32_000]).unwrap();
        fs::write(dir.join("mic-0002.pcm"), vec![0; 32_000]).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed[0].0.id, meta.id);
        assert_eq!(duration_ms(&dir), 1000, "stops at the missing segment");
        for bad in ["", "../x", "a/b", "."] {
            assert!(store.path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tells_a_live_recording_from_an_interrupted_one() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(lock_state(tmp.path()), Lock::None);
        let file = File::create(tmp.path().join("recording.lock")).unwrap();
        file.lock().unwrap();
        assert_eq!(lock_state(tmp.path()), Lock::Recording);
        drop(file);
        assert_eq!(lock_state(tmp.path()), Lock::Interrupted);
    }

    #[test]
    fn counts_blocks_of_both_tracks_and_renames() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().into());
        let (meta, dir) = store.create(None).unwrap();
        assert_eq!(blocks(&dir), (0, 0));
        for (track, blocks) in [(Track::Mic, 2), (Track::Sys, 0)] {
            fs::write(dir.join(segment_name(track, 0)), [0; 4]).unwrap();
            let out = dir.join(track.transcript_dir());
            fs::create_dir(&out).unwrap();
            for i in 0..blocks {
                fs::write(out.join(format!("block-{i:04}.json")), "").unwrap();
            }
        }
        fs::write(
            dir.join("transcript/plan.txt"),
            "tipiti-plan 1\nsamples 2\n0 1\n1 2\n",
        )
        .unwrap();
        assert_eq!(blocks(&dir), (2, 3), "the other track was not planned yet");
        store.rename(&meta.id, " Reunião ").unwrap();
        assert_eq!(store.list().unwrap()[0].0.title, "Reunião");
        assert!(store.rename(&meta.id, " ").is_err() && store.rename("nao-existe", "x").is_err());
    }
}
