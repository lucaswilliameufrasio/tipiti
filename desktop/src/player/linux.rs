//! Plays through PipeWire.
use super::{Mixer, Shared, Stretch, fill};
use crate::capture::{connect, format_pod};
use anyhow::{Context, Result, anyhow};
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::Pod;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

enum Order {
    Active(bool),
    Quit,
}

pub struct Output {
    orders: pw::channel::Sender<Order>,
    thread: Option<JoinHandle<()>>,
}

impl Output {
    pub fn open(mixer: Mixer, shared: Arc<Shared>) -> Result<Self> {
        let (orders, inbox) = pw::channel::channel();
        let (ready, is_ready) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("tipiti-player".into())
            .spawn(move || {
                if let Err(error) = run(mixer, &shared, inbox, &ready) {
                    let _ = ready.send(Err(error));
                }
                shared.playing.store(false, Ordering::Relaxed);
            })?;
        is_ready
            .recv()
            .unwrap_or_else(|_| Err(anyhow!("o som terminou antes de começar")))?;
        Ok(Self {
            orders,
            thread: Some(thread),
        })
    }

    pub fn active(&self, on: bool) {
        let _ = self.orders.send(Order::Active(on));
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    mixer: Mixer,
    shared: &Arc<Shared>,
    inbox: pw::channel::Receiver<Order>,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    let (mainloop, core) = connect()?;
    let _core = core
        .add_listener_local()
        .error({
            let (mainloop, shared) = (mainloop.clone(), shared.clone());
            move |id, _, _, _| {
                if id == pw::core::PW_ID_CORE {
                    shared.failed.store(true, Ordering::Relaxed);
                    mainloop.quit();
                }
            }
        })
        .register();
    let props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::MEDIA_ROLE => "Music",
        *pw::keys::APP_NAME => "Tipiti",
        *pw::keys::NODE_NAME => "tipiti-player",
    };
    let stream = pw::stream::StreamRc::new(core.clone(), "Tipiti", props)?;
    let _inbox = inbox.attach(mainloop.loop_(), {
        let (mainloop, stream) = (mainloop.clone(), stream.clone());
        move |order| match order {
            Order::Active(on) => {
                let _ = stream.set_active(on);
            }
            Order::Quit => mainloop.quit(),
        }
    });
    let _stream = stream
        .add_local_listener::<()>()
        .process({
            let shared = shared.clone();
            let mut stretch = Stretch::at(0);
            move |stream, _| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let wanted = buffer.requested() as usize;
                let Some(data) = buffer.datas_mut().first_mut() else {
                    return;
                };
                let mut frames = 0;
                if let Some(slice) = data.data() {
                    let room = slice.len() / 2;
                    frames = if wanted == 0 { room } else { wanted.min(room) };
                    fill(&mixer, &shared, &mut stretch, &mut slice[..frames * 2]);
                }
                let chunk = data.chunk_mut();
                *chunk.offset_mut() = 0;
                *chunk.stride_mut() = 2;
                *chunk.size_mut() = frames as u32 * 2;
            }
        })
        .register()?;
    let format = format_pod()?;
    let mut params = [Pod::from_bytes(&format).context("formato de áudio inválido")?];
    stream.connect(
        spa::utils::Direction::Output,
        None,
        pw::stream::StreamFlags::AUTOCONNECT
            | pw::stream::StreamFlags::MAP_BUFFERS
            | pw::stream::StreamFlags::INACTIVE,
        &mut params,
    )?;
    let _ = ready.send(Ok(()));
    mainloop.run();
    Ok(())
}
