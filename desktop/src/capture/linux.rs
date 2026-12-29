//! Captures through PipeWire.
use super::{Access, Device, Devices, Intake, Options, Quit};
use crate::store::{SAMPLE_RATE, Track};
use anyhow::{Context, Result, anyhow, bail};
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::Pod;
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

pub type Quitter = pw::channel::Sender<Quit>;
pub type QuitRequests = pw::channel::Receiver<Quit>;

pub fn channel() -> (Quitter, QuitRequests) {
    pw::channel::channel()
}

/// Nothing on Linux asks before an app listens.
pub fn access(_: &Options) -> Result<Access> {
    Ok(Access::Granted)
}

pub fn ask_access(_: &Options) -> Result<()> {
    Ok(())
}

pub(crate) fn connect() -> Result<(pw::main_loop::MainLoopRc, pw::core::CoreRc)> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context
        .connect_rc(None)
        .context("não foi possível falar com o PipeWire")?;
    Ok((mainloop, core))
}

/// Captures until `quit`, handing everything to `intake`.
pub fn run_loop(
    options: Options,
    intake: Intake,
    quit: QuitRequests,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    let (mainloop, core) = connect()?;
    let _quit = quit.attach(mainloop.loop_(), {
        let mainloop = mainloop.clone();
        move |_| mainloop.quit()
    });
    let _core = core
        .add_listener_local()
        .error({
            let (mainloop, intake) = (mainloop.clone(), intake.clone());
            move |id, _, _, text| {
                if id == pw::core::PW_ID_CORE {
                    intake.problem(
                        None,
                        format!("O PipeWire parou: {text}. O áudio até aqui foi salvo."),
                    );
                    mainloop.quit();
                }
            }
        })
        .register();

    let mut streams = Vec::new();
    for track in Track::ALL {
        if track == Track::Sys && !options.system {
            continue;
        }
        let mut props = properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Communication",
            *pw::keys::APP_NAME => "Tipiti",
            *pw::keys::NODE_NAME => format!("tipiti-{}", track.prefix()),
        };
        match track {
            Track::Sys => {
                props.insert(*pw::keys::STREAM_CAPTURE_SINK, "true");
                target(&mut props, options.output.as_deref());
            }
            Track::Mic => target(&mut props, options.mic.as_deref()),
        }
        let stream = pw::stream::StreamRc::new(core.clone(), "Tipiti", props)?;
        let listener = stream
            .add_local_listener::<()>()
            .state_changed({
                let intake = intake.clone();
                move |_, _, _, new| {
                    if let pw::stream::StreamState::Error(text) = new {
                        intake.problem(Some(track), text);
                    }
                }
            })
            .process({
                let intake = intake.clone();
                move |stream, _| {
                    while let Some((pcm, waited)) = take(stream) {
                        intake.sound(track, pcm, waited);
                    }
                }
            })
            .register()?;

        let format = format_pod()?;
        let mut params = [Pod::from_bytes(&format).context("formato de áudio inválido")?];
        stream.connect(
            spa::utils::Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )?;
        streams.push((stream, listener));
    }
    drop(intake);
    let _ = ready.send(Ok(()));
    mainloop.run();
    Ok(())
}

/// The next piece of sound and how long ago it was captured: when the computer
/// is overloaded it waits here for its turn. The crate's safe buffer hides that time.
fn take(stream: &pw::stream::Stream) -> Option<(Vec<u8>, Duration)> {
    // SAFETY: null, or a buffer that stays valid and ours until it is queued back below.
    let buffer = unsafe { stream.dequeue_raw_buffer() };
    if buffer.is_null() {
        return None;
    }
    // SAFETY: PipeWire fills these before handing the buffer over, and MAP_BUFFERS maps `data`.
    let (captured, pcm) = unsafe {
        let pcm = (*buffer).buffer.as_ref().and_then(|b| {
            let data = b.datas.as_ref().filter(|_| b.n_datas > 0)?;
            let chunk = data.chunk.as_ref()?;
            let (offset, size) = (chunk.offset as usize, chunk.size as usize);
            if data.data.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(data.data.cast::<u8>(), data.maxsize as usize);
            Some(all.get(offset..offset + size)?.to_vec())
        });
        ((*buffer).time, pcm.unwrap_or_default())
    };
    // SAFETY: it came from this stream and nothing points into it any more.
    unsafe { stream.queue_raw_buffer(buffer) };
    let waited = match captured {
        0 => Duration::ZERO,
        at => monotonic().saturating_sub(Duration::from_nanos(at)),
    };
    Some((pcm, waited))
}

/// The clock PipeWire stamps buffers with, the same one behind `Instant`.
fn monotonic() -> Duration {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: writes to the struct above.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

fn target(props: &mut pw::properties::PropertiesBox, name: Option<&str>) {
    if let Some(name) = name {
        props.insert("target.object", name);
    }
}

/// 16 kHz mono s16le, what the engine reads. PipeWire resamples and mixes down.
pub(crate) fn format_pod() -> Result<Vec<u8>> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::S16LE);
    info.set_rate(SAMPLE_RATE as u32);
    info.set_channels(1);
    let mut position = info.position();
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let cursor = std::io::Cursor::new(Vec::new());
    let (cursor, _) =
        spa::pod::serialize::PodSerializer::serialize(cursor, &spa::pod::Value::Object(object))
            .map_err(|e| anyhow!("formato de áudio inválido: {e:?}"))?;
    Ok(cursor.into_inner())
}

/// Microphones and sound outputs PipeWire knows about, the default ones marked.
pub fn devices() -> Result<Devices> {
    let (mainloop, core) = connect()?;
    let registry = core.get_registry_rc()?;
    let found: Rc<RefCell<Devices>> = Rc::default();
    // Microphone, output.
    let defaults: Rc<RefCell<[Option<String>; 2]>> = Rc::default();
    let metadata = Rc::new(RefCell::new(Vec::new()));
    let pending = Rc::new(Cell::new(None));
    let failed: Rc<RefCell<Option<String>>> = Rc::default();

    let _registry = registry
        .add_listener_local()
        .global({
            let (registry, found, defaults) = (registry.clone(), found.clone(), defaults.clone());
            move |global| {
                let Some(props) = global.props else { return };
                if global.type_ == ObjectType::Node {
                    let mut found = found.borrow_mut();
                    let list = match props.get("media.class") {
                        Some("Audio/Source" | "Audio/Source/Virtual") => &mut found.microphones,
                        Some("Audio/Sink") => &mut found.outputs,
                        _ => return,
                    };
                    let name = props.get("node.name").unwrap_or_default().to_owned();
                    let description = props.get("node.description").unwrap_or(&name).to_owned();
                    list.push(Device {
                        name,
                        description,
                        default: false,
                    });
                }
                if global.type_ == ObjectType::Metadata
                    && props.get("metadata.name") == Some("default")
                {
                    let Ok(object) = registry.bind::<pw::metadata::Metadata, _>(global) else {
                        return;
                    };
                    let defaults = defaults.clone();
                    let listener = object
                        .add_listener_local()
                        .property(move |_, key, _, value| {
                            let kind = match key {
                                Some("default.audio.source") => 0,
                                Some("default.audio.sink") => 1,
                                _ => return 0,
                            };
                            defaults.borrow_mut()[kind] = value
                                .and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
                                .and_then(|v| Some(v.get("name")?.as_str()?.to_owned()));
                            0
                        })
                        .register();
                    metadata.borrow_mut().push((object, listener));
                }
            }
        })
        .register();
    let _core = core
        .add_listener_local()
        .done({
            let (mainloop, pending) = (mainloop.clone(), pending.clone());
            move |_, seq| {
                if pending.get() == Some(seq) {
                    mainloop.quit();
                }
            }
        })
        .error({
            let (mainloop, failed) = (mainloop.clone(), failed.clone());
            move |_, _, _, text| {
                *failed.borrow_mut() = Some(text.to_owned());
                mainloop.quit();
            }
        })
        .register();
    // Twice: the first round lists the objects, the second brings the default's value.
    for _ in 0..2 {
        pending.set(Some(core.sync(0)?));
        mainloop.run();
        if let Some(text) = failed.borrow_mut().take() {
            bail!("o PipeWire respondeu com erro: {text}");
        }
    }
    let [microphone, output] = defaults.take();
    let mut found = found.take();
    for (list, default) in [
        (&mut found.microphones, microphone),
        (&mut found.outputs, output),
    ] {
        for device in list {
            device.default = Some(&device.name) == default.as_ref();
        }
    }
    Ok(found)
}
