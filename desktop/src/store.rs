//! Recordings on disk, in the format of docs/formato-gravacao.md.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

pub const SAMPLE_RATE: u64 = 16_000;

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

    /// `$TIPITI_HOME`, or `tipiti` inside the XDG data directory.
    pub fn open_default() -> Result<Self> {
        if let Some(home) = std::env::var_os("TIPITI_HOME") {
            return Ok(Self::new(home.into()));
        }
        let data = match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(std::env::var_os("HOME").context("HOME não está definido")?)
                .join(".local/share"),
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

/// Segment files of a track, in order, stopping at the first missing number.
pub fn segments(dir: &Path, track: Track) -> Vec<PathBuf> {
    (0..)
        .map(|i| dir.join(segment_name(track, i)))
        .take_while(|p| p.exists())
        .collect()
}

pub fn segment_name(track: Track, index: u32) -> String {
    format!("{}-{index:04}.pcm", track.prefix())
}

pub fn samples(dir: &Path, track: Track) -> u64 {
    segments(dir, track)
        .iter()
        .filter_map(|p| fs::metadata(p).ok())
        .map(|m| m.len() / 2)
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
}
