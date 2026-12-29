//! Opens the window, or runs one command in the terminal.
use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tipiti_desktop::capture::{self, Access, Options, Recorder};
use tipiti_desktop::engine::{Engine, Outcome};
use tipiti_desktop::flac;
use tipiti_desktop::store::{self, Lock, Store, Track};
use tipiti_desktop::transcript::{self, clock};
use tipiti_desktop::ui;

/// Grava o microfone e o som do computador e transcreve nesta máquina.
///
/// Sem comando, abre a janela.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Lista os microfones
    Microfones,
    /// Lista as saídas de som
    Saidas,
    /// Grava até Ctrl+C
    Gravar {
        /// Nome do microfone (veja `microfones`); sem isso, usa o padrão do sistema
        #[arg(long)]
        mic: Option<String>,
        /// Grava só o microfone
        #[arg(long)]
        sem_computador: bool,
        /// Nome da saída de som a gravar (veja `saidas`); sem isso, usa a padrão do sistema
        #[arg(long, conflicts_with = "sem_computador")]
        saida: Option<String>,
        #[arg(long)]
        titulo: Option<String>,
        /// Para sozinho depois deste tempo
        #[arg(long)]
        segundos: Option<u64>,
    },
    /// Lista as gravações
    Listar,
    /// Transcreve; Ctrl+C cancela e o mesmo comando continua depois
    Transcrever {
        id: String,
        #[arg(long)]
        modelo: Option<PathBuf>,
        #[arg(long, default_value_t = 0)]
        threads: i32,
    },
    /// Compacta sem perda o áudio já transcrito; sem `id`, o de todas as gravações
    Compactar { id: Option<String> },
    /// Mostra a transcrição
    Ler { id: String },
}

fn print_devices(devices: &[capture::Device]) {
    for device in devices {
        println!(
            "{} {}\n    {}",
            if device.default { "*" } else { " " },
            device.description,
            device.name
        );
    }
}

fn pack(dir: &Path) -> Result<()> {
    let freed = flac::pack(dir, &mut |_| {})?;
    if freed > 0 {
        println!(
            "Áudio compactado em {}: {:.1} MB liberados.",
            dir.display(),
            freed as f64 / 1e6
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    // The interface library's own flags, for screenshots in debug builds.
    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--scene") {
        return ui::run(Store::new(std::env::temp_dir().join("tipiti-demo")));
    }
    let cli = Cli::parse();
    let store = Store::open_default()?;
    let Some(command) = cli.command else {
        ui::run(store)?;
        // A transcription may still be stopping in the engine; finished blocks
        // are on disk, so leave without running its destructors under it.
        // SAFETY: ends the process at once; nothing is left to write.
        unsafe { libc::_exit(0) };
    };
    let stop = Arc::new(AtomicBool::new(false));
    ctrlc::set_handler({
        let stop = stop.clone();
        move || stop.store(true, Ordering::Release)
    })?;
    let stopped = || stop.load(Ordering::Acquire);

    match command {
        Command::Microfones => {
            print_devices(&capture::devices()?.microphones);
        }
        Command::Saidas => {
            print_devices(&capture::devices()?.outputs);
        }
        Command::Gravar {
            mic,
            sem_computador,
            saida,
            titulo,
            segundos,
        } => {
            if mic.is_some() || saida.is_some() {
                let found = capture::devices()?;
                if let Some(name) = &mic
                    && !found.microphones.iter().any(|d| d.name == *name)
                {
                    bail!("não há microfone chamado {name}; veja `microfones`");
                }
                if let Some(name) = &saida
                    && !found.outputs.iter().any(|d| d.name == *name)
                {
                    bail!("não há saída de som chamada {name}; veja `saidas`");
                }
            }
            let options = Options {
                mic,
                system: !sem_computador,
                output: saida,
            };
            if capture::access(&options)? == Access::Undecided {
                println!("Responda à pergunta do sistema para começar a gravar.");
                capture::ask_access(&options)?;
            }
            let (meta, dir) = store.create(titulo)?;
            let recorder = match Recorder::start(&dir, options) {
                Ok(recorder) => recorder,
                Err(error) => {
                    std::fs::remove_dir_all(&dir)?;
                    return Err(error);
                }
            };
            println!("Gravando {}. Ctrl+C para e salva.", meta.id);
            let limit = segundos.map(Duration::from_secs);
            while !stopped() && recorder.is_alive() && limit.is_none_or(|l| recorder.elapsed() < l)
            {
                std::thread::sleep(Duration::from_millis(100));
                eprint!(
                    "\r{}  Eu {:3.0}%  Os outros {:3.0}%  ",
                    clock(recorder.elapsed().as_millis() as i64),
                    recorder.take_level(Track::Mic) * 100.0,
                    recorder.take_level(Track::Sys) * 100.0,
                );
            }
            eprintln!();
            let summary = recorder.stop()?;
            println!(
                "Salvo: {} em {}",
                clock(summary.duration.as_millis() as i64),
                dir.display()
            );
            for (track, filled) in summary.filled.iter().filter(|(_, f)| f.as_millis() > 500) {
                println!(
                    "{}: {:.1} s sem som do aparelho, preenchidos com silêncio",
                    track.label(),
                    filled.as_secs_f32()
                );
            }
            for problem in summary.problems {
                println!("Aviso: {problem}");
            }
        }
        Command::Listar => {
            for (meta, dir) in store.list()? {
                let state = match store::lock_state(&dir) {
                    Lock::Recording => "gravando agora",
                    Lock::Interrupted => "interrompida, áudio salvo",
                    Lock::None => "",
                };
                println!(
                    "{}  {}  {}  {state}",
                    meta.id,
                    clock(store::duration_ms(&dir) as i64),
                    meta.title
                );
            }
        }
        Command::Transcrever {
            id,
            modelo,
            threads,
        } => {
            let dir = store.path(&id)?;
            if store::lock_state(&dir) == Lock::Recording {
                bail!("essa gravação ainda está em curso");
            }
            let tracks: Vec<Track> = Track::ALL
                .into_iter()
                .filter(|t| store::samples(&dir, *t) > 0)
                .collect();
            if tracks.is_empty() {
                bail!("não há áudio em {}", dir.display());
            }
            flac::unpack(&dir)?;
            let (done, planned) = store::blocks(&dir);
            if done >= planned {
                println!("Essa gravação já está transcrita.");
                return pack(&dir);
            }
            let mut engine =
                Engine::open(&modelo.unwrap_or_else(|| store.default_model()), threads)?;
            for track in tracks {
                let mut progress = |p: tipiti_desktop::engine::Progress| {
                    eprint!(
                        "\r{}: parte {} de {}  ",
                        track.label(),
                        p.blocks_done,
                        p.blocks_total
                    );
                    let _ = std::io::stderr().flush();
                };
                let outcome = engine.transcribe(&dir, track, &mut progress, &stopped)?;
                eprintln!();
                if outcome == Outcome::Cancelled {
                    println!(
                        "Cancelado. O que já foi feito está salvo; rode de novo para continuar."
                    );
                    return Ok(());
                }
            }
            pack(&dir)?;
        }
        Command::Compactar { id } => {
            let dirs = match id {
                Some(id) => vec![store.path(&id)?],
                None => store.list()?.into_iter().map(|(_, dir)| dir).collect(),
            };
            for dir in dirs {
                pack(&dir)?;
            }
        }
        Command::Ler { id } => {
            for p in transcript::read(&store.path(&id)?)?.passages {
                println!("{}  {}: {}", clock(p.t0), p.track.label(), p.text);
            }
        }
    }
    Ok(())
}
