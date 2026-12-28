//! Recordings on disk, in the format of docs/formato-gravacao.md.
use crate::transcript::write_whole;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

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

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let dir = self.path(id)?;
        let mut meta = read_meta(&dir).context("essa gravação não existe")?;
        meta.title = title.trim().to_owned();
        if meta.title.is_empty() {
            bail!("o título não pode ficar vazio");
        }
        write_whole(&dir.join("recording.json"), &serde_json::to_vec(&meta)?)
    }

    /// Newest first. Folders without valid metadata are skipped.
    /// Moves a recording to the desktop's trash, from where it can be restored.
    /// Nothing is deleted: when it cannot be moved, it stays where it is.
    pub fn trash(&self, id: &str) -> Result<()> {
        let trash = self
            .root
            .parent()
            .context("pasta de dados inválida")?
            .join("Trash");
        self.trash_into(id, &trash)
    }

    fn trash_into(&self, id: &str, trash: &Path) -> Result<()> {
        let dir = self.path(id)?;
        if lock_state(&dir) == Lock::Recording {
            bail!("Essa gravação ainda está em andamento.");
        }
        let dir = dir.canonicalize()?;
        let (files, info) = (trash.join("files"), trash.join("info"));
        for part in [&files, &info] {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(part)?;
        }
        let now = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%dT%H:%M:%S")
            .to_string();
        let entry = format!(
            "[Trash Info]\nPath={}\nDeletionDate={now}\n",
            percent_encoded(&dir)
        );
        for copy in 0..100 {
            let name = if copy == 0 {
                id.to_owned()
            } else {
                format!("{id}.{copy}")
            };
            let info = info.join(format!("{name}.trashinfo"));
            // Creating the info file reserves the name (freedesktop trash spec).
            let mut file = match File::create_new(&info) {
                Ok(file) => file,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            };
            let to = files.join(&name);
            let moved = file
                .write_all(entry.as_bytes())
                .and_then(|()| match to.exists() {
                    true => Err(ErrorKind::AlreadyExists.into()),
                    false => fs::rename(&dir, &to),
                });
            if let Err(e) = moved {
                fs::remove_file(&info)?;
                return Err(e)
                    .context("Não deu para mandar para a lixeira; a gravação continua aqui");
            }
            return Ok(());
        }
        bail!("Não deu para mandar para a lixeira; a gravação continua aqui.")
    }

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
fn percent_encoded(path: &Path) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
    let encode = |b: &u8| match plain(*b) {
        true => char::from(*b).to_string(),
        false => format!("%{b:02X}"),
    };
    path.as_os_str().as_bytes().iter().map(encode).collect()
}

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

    #[test]
    fn trash_keeps_everything_and_says_where_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("dados à parte"));
        let (meta, dir) = store.create(None).unwrap();
        fs::write(dir.join(segment_name(Track::Mic, 0)), [1; 64]).unwrap();
        let trash = tmp.path().join("Trash");
        // The name is taken by an older one.
        fs::create_dir_all(trash.join("info")).unwrap();
        fs::write(trash.join(format!("info/{}.trashinfo", meta.id)), "old").unwrap();

        store.trash_into(&meta.id, &trash).unwrap();
        assert!(!dir.exists());
        let kept = trash.join(format!("files/{}.1", meta.id));
        assert_eq!(samples(&kept, Track::Mic), 32);
        let info = fs::read_to_string(trash.join(format!("info/{}.1.trashinfo", meta.id))).unwrap();
        assert!(
            info.contains("/dados%20%C3%A0%20parte/recordings/"),
            "{info}"
        );
        assert!(store.trash_into(&meta.id, &trash).is_err());
    }

    #[test]
    fn what_cannot_go_to_the_trash_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("data"));
        let (meta, dir) = store.create(None).unwrap();
        fs::write(tmp.path().join("Trash"), "not a folder").unwrap();
        assert!(
            store
                .trash_into(&meta.id, &tmp.path().join("Trash"))
                .is_err()
        );
        assert!(dir.exists());
    }
}
