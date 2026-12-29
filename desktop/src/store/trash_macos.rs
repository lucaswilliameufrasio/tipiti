//! The Finder's trash.
use anyhow::{Result, anyhow};
use std::path::Path;

pub fn put(dir: &Path, root: &Path) -> Result<()> {
    if cfg!(test) {
        // Tests must not leave things in the person's real trash.
        let trash = root.with_file_name("Trash");
        std::fs::create_dir_all(&trash)?;
        std::fs::rename(dir, trash.join(dir.file_name().unwrap_or_default()))?;
        return Ok(());
    }
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let path = dir
        .to_str()
        .ok_or_else(|| anyhow!("caminho de gravação inválido"))?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(
            &NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), true),
            None,
        )
        .map_err(|e| {
            anyhow!(
                "Não deu para mandar para a lixeira; a gravação continua aqui: {}",
                e.localizedDescription()
            )
        })
}
