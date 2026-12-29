//! The freedesktop.org trash.
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

/// `root` is Tipiti's own folder: the trash is next to it.
pub fn put(dir: &Path, root: &Path) -> Result<()> {
    let trash = root
        .parent()
        .context("pasta de dados inválida")?
        .join("Trash");
    let id = dir
        .file_name()
        .and_then(|n| n.to_str())
        .context("nome de gravação inválido")?;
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
        percent_encoded(dir)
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
                false => fs::rename(dir, &to),
            });
        if let Err(e) = moved {
            fs::remove_file(&info)?;
            return Err(e).context("Não deu para mandar para a lixeira; a gravação continua aqui");
        }
        return Ok(());
    }
    bail!("Não deu para mandar para a lixeira; a gravação continua aqui.")
}

fn percent_encoded(path: &Path) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
    let encode = |b: &u8| match plain(*b) {
        true => char::from(*b).to_string(),
        false => format!("%{b:02X}"),
    };
    path.as_os_str().as_bytes().iter().map(encode).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Store, Track, samples, segment_name};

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

        store.trash(&meta.id).unwrap();
        assert!(!dir.exists());
        let kept = trash.join(format!("files/{}.1", meta.id));
        assert_eq!(samples(&kept, Track::Mic), 32);
        let info = fs::read_to_string(trash.join(format!("info/{}.1.trashinfo", meta.id))).unwrap();
        assert!(
            info.contains("/dados%20%C3%A0%20parte/recordings/"),
            "{info}"
        );
        assert!(store.trash(&meta.id).is_err());
    }

    #[test]
    fn what_cannot_go_to_the_trash_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("data"));
        let (meta, dir) = store.create(None).unwrap();
        fs::write(tmp.path().join("Trash"), "not a folder").unwrap();
        assert!(store.trash(&meta.id).is_err());
        assert!(dir.exists());
    }
}
