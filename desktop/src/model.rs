//! The speech model: downloaded once, or copied from a file, and checked.
use crate::job::Control;
use crate::store::free_bytes;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub struct Model {
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

/// Same file as the Android app (src/domain/model.ts).
pub const NANO: Model = Model {
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf",
    sha256: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
    bytes: 527_797_280,
};

const RESERVE: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    Done,
    Cancelled,
}

fn part(path: &Path) -> PathBuf {
    path.with_extension("part")
}

fn check_space(dir: &Path, needed: u64) -> Result<()> {
    if free_bytes(dir)? < needed + RESERVE {
        bail!(
            "Falta espaço no disco: o modelo precisa de {} MB livres.",
            (needed + RESERVE) / 1_000_000
        );
    }
    Ok(())
}

/// Downloads to a `.part` file, going on from where an earlier try stopped.
pub fn download(model: &Model, to: &Path, control: &Control) -> Result<Installed> {
    let dir = to.parent().context("caminho do modelo inválido")?;
    fs::create_dir_all(dir)?;
    let part = part(to);
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > model.bytes {
        fs::remove_file(&part)?;
        have = 0;
    }
    if have < model.bytes {
        check_space(dir, model.bytes - have)?;
        let mut request = ureq::get(model.url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request
            .call()
            .context("Não foi possível baixar o modelo. Confira a internet e tente de novo")?;
        let resumed = response.status().as_u16() == 206;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&part)?;
        if !resumed {
            have = 0;
        }
        let mut body = response
            .body_mut()
            .with_config()
            .limit(model.bytes + 1)
            .reader();
        if !copy(&mut body, &mut file, have, model.bytes, control)
            .context("O download parou. O que já veio está guardado")?
        {
            return Ok(Installed::Cancelled);
        }
    }
    finish(model, &part, to, control)
}

/// Copies a file the user already has.
pub fn import(model: &Model, from: &Path, to: &Path, control: &Control) -> Result<Installed> {
    if fs::metadata(from)?.len() != model.bytes {
        bail!("Esse arquivo não é o modelo do Tipiti.");
    }
    let dir = to.parent().context("caminho do modelo inválido")?;
    fs::create_dir_all(dir)?;
    check_space(dir, model.bytes)?;
    let part = part(to);
    let mut file = File::create(&part)?;
    if !copy(&mut File::open(from)?, &mut file, 0, model.bytes, control)? {
        fs::remove_file(&part)?;
        return Ok(Installed::Cancelled);
    }
    finish(model, &part, to, control)
}

/// False when cancelled.
fn copy(
    from: &mut impl Read,
    to: &mut File,
    mut done: u64,
    total: u64,
    control: &Control,
) -> Result<bool> {
    let mut buffer = vec![0; 1 << 18];
    loop {
        if control.cancelled() {
            to.sync_data()?;
            return Ok(false);
        }
        let n = from.read(&mut buffer)?;
        if n == 0 {
            to.sync_data()?;
            return Ok(true);
        }
        to.write_all(&buffer[..n])?;
        done += n as u64;
        control.progress(done as f64 / total as f64);
    }
}

fn finish(model: &Model, part: &Path, to: &Path, control: &Control) -> Result<Installed> {
    if fs::metadata(part)?.len() < model.bytes {
        bail!("O download parou antes do fim. O que já veio está guardado; tente de novo.");
    }
    let mut hash = Sha256::new();
    let mut file = File::open(part)?;
    let mut buffer = vec![0; 1 << 18];
    loop {
        if control.cancelled() {
            return Ok(Installed::Cancelled);
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != model.sha256 {
        fs::remove_file(part)?;
        bail!("O arquivo do modelo veio com defeito e foi apagado. Tente de novo.");
    }
    fs::rename(part, to)?;
    Ok(Installed::Done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Job;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    // sha256 of b"0123456789"
    const SHA: &str = "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882";

    fn wait<T: Send + 'static>(job: Job<T>) -> Result<T> {
        loop {
            if let Some(result) = job.poll() {
                return result;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn goes_on_from_a_partial_download() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url: &'static str = format!("http://{}/m", server.local_addr().unwrap()).leak();
        let asked = std::thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let lines = BufReader::new(client.try_clone().unwrap()).lines();
            let head: Vec<String> = lines
                .map(|l| l.unwrap())
                .take_while(|l| !l.is_empty())
                .collect();
            client.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 6\r\nConnection: close\r\n\r\n456789").unwrap();
            head.join("\n").to_lowercase()
        });
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("models/m.gguf");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(part(&to), b"0123").unwrap();
        let target = to.clone();
        let job = Job::start(Arc::new(|| {}), move |c| {
            download(
                &Model {
                    url,
                    sha256: SHA,
                    bytes: 10,
                },
                &target,
                c,
            )
        })
        .unwrap();
        assert_eq!(wait(job).unwrap(), Installed::Done);
        assert!(asked.join().unwrap().contains("range: bytes=4-"));
        assert_eq!(fs::read(&to).unwrap(), b"0123456789");
        assert!(!part(&to).exists());
    }

    #[test]
    fn refuses_another_file() {
        let tmp = tempfile::tempdir().unwrap();
        let (from, to) = (tmp.path().join("x"), tmp.path().join("m.gguf"));
        fs::write(&from, b"9876543210").unwrap();
        let target = to.clone();
        let job = Job::start(Arc::new(|| {}), move |c| {
            import(
                &Model {
                    url: "",
                    sha256: SHA,
                    bytes: 10,
                },
                &from,
                &target,
                c,
            )
        })
        .unwrap();
        assert!(wait(job).unwrap_err().to_string().contains("defeito"));
        assert!(!to.exists() && !part(&to).exists());
    }
}
