//! Captures through Core Audio.
//!
//! The computer's sound comes from a process tap on one output device: a copy
//! of what the apps send there, before the volume, that never changes what is
//! heard. A tap is only readable through an aggregate device, private to this
//! process, that holds nothing else.
//!
//! The audio threads only copy samples out. One thread of ours converts them
//! and, a few times per second, checks that each track still comes from the
//! right device: the chosen one, or the default when none was chosen or the
//! chosen one is gone.
use super::{Access, Device, Devices, Intake, Options, Quit};
use crate::store::{SAMPLE_RATE, Track};
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, runtime::Bool};
use objc2_audio_toolbox::{
    AudioConverterDispose, AudioConverterFillComplexBuffer, AudioConverterNew, AudioConverterRef,
};
use objc2_core_audio::*;
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioStreamPacketDescription,
    AudioTimeStamp, kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked,
    kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString};
use objc2_foundation::{
    NSActivityOptions, NSArray, NSDictionary, NSNumber, NSObject, NSProcessInfo, NSString,
};
use rune::privacy::{self, Permission, PermissionStatus};
use std::ffi::{CStr, c_int, c_void};
use std::ptr::{self, NonNull};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

/// How often the devices are checked.
const CHECK: Duration = Duration::from_millis(200);
/// Wait before trying again a device that did not open.
const RETRY: Duration = Duration::from_secs(1);

pub enum Event {
    Quit,
    Sound {
        /// Which opening of the track it belongs to.
        stream: u32,
        track: Track,
        mono: Vec<f32>,
        /// Host time of the first sample.
        at: u64,
    },
}

#[derive(Clone)]
pub struct Quitter(mpsc::Sender<Event>);

impl Quitter {
    pub fn send(&self, _: Quit) -> Result<()> {
        self.0
            .send(Event::Quit)
            .map_err(|_| anyhow!("a captura já terminou"))
    }
}

pub struct QuitRequests {
    events: mpsc::Receiver<Event>,
    sender: mpsc::Sender<Event>,
}

pub fn channel() -> (Quitter, QuitRequests) {
    let (sender, events) = mpsc::channel();
    (Quitter(sender.clone()), QuitRequests { events, sender })
}

/// Captures until `quit`, handing everything to `intake`.
pub fn run_loop(
    options: Options,
    intake: Intake,
    quit: QuitRequests,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    if access(&options)? == Access::Undecided {
        bail!("O macOS ainda não perguntou se o Tipiti pode gravar.");
    }
    let _awake = Awake::new();
    listen_without_run_loop();
    let mut feeds = vec![Feed::new(Track::Mic, options.mic)];
    if options.system {
        feeds.push(Feed::new(Track::Sys, options.output));
    }
    for feed in &mut feeds {
        feed.check(&quit.sender, &intake);
    }
    let _ = ready.send(Ok(()));

    let mut checked = Instant::now();
    loop {
        match quit
            .events
            .recv_timeout(CHECK.saturating_sub(checked.elapsed()))
        {
            Ok(Event::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Event::Sound {
                stream,
                track,
                mono,
                at,
            }) => {
                if let Some(feed) = feeds.iter_mut().find(|f| f.track == track) {
                    feed.sound(stream, &mono, at, &intake);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if checked.elapsed() >= CHECK {
            for feed in &mut feeds {
                feed.check(&quit.sender, &intake);
            }
            checked = Instant::now();
        }
    }
}

/// One track and the device it is coming from now.
struct Feed {
    track: Track,
    chosen: Option<String>,
    open: Option<Stream>,
    opened: u32,
    retry: Option<Instant>,
    /// The last thing that went wrong, said once.
    said: Option<String>,
}

impl Feed {
    fn new(track: Track, chosen: Option<String>) -> Self {
        Self {
            track,
            chosen,
            open: None,
            opened: 0,
            retry: None,
            said: None,
        }
    }

    fn source(&self) -> Option<Source> {
        let (default, scope) = match self.track {
            Track::Mic => (
                kAudioHardwarePropertyDefaultInputDevice,
                kAudioObjectPropertyScopeInput,
            ),
            Track::Sys => (
                kAudioHardwarePropertyDefaultOutputDevice,
                kAudioObjectPropertyScopeOutput,
            ),
        };
        let device = self
            .chosen
            .as_deref()
            .and_then(|uid| {
                device_list()
                    .into_iter()
                    .find(|d| has_streams(*d, scope) && device_uid(*d).as_deref() == Some(uid))
            })
            .or_else(|| default_device(default))?;
        Some(Source {
            device,
            uid: device_uid(device)?,
            rate: sample_rate(device)?,
        })
    }

    /// Opens the right device when it is not the one in use.
    fn check(&mut self, events: &mpsc::Sender<Event>, intake: &Intake) {
        let source = self.source();
        if self.open.as_ref().map(|s| &s.source) == source.as_ref() && self.open.is_some() {
            return;
        }
        if self.open.take().is_some() {
            self.retry = None; // it changed: open the new one at once
        }
        let Some(source) = source else { return };
        if self.retry.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        self.opened += 1;
        match Stream::open(self.track, source, self.opened, events.clone()) {
            Ok(stream) => {
                self.open = Some(stream);
                self.retry = None;
                self.said = None;
            }
            Err(error) => {
                self.retry = Some(Instant::now());
                let text = format!("{error:#}");
                if self.said.as_ref() != Some(&text) {
                    intake.problem(Some(self.track), text.clone());
                    self.said = Some(text);
                }
            }
        }
    }

    fn sound(&mut self, stream: u32, mono: &[f32], at: u64, intake: &Intake) {
        let Some(open) = self.open.as_mut().filter(|_| stream == self.opened) else {
            return; // left over from the device before
        };
        let pcm = match open.resampler.push(mono) {
            Ok(pcm) => pcm,
            Err(error) => return intake.problem(Some(self.track), format!("{error:#}")),
        };
        let lasted = Duration::from_secs_f64(mono.len() as f64 / open.rate);
        // SAFETY: both only read the clock and its scale.
        let since =
            unsafe { AudioConvertHostTimeToNanos(AudioGetCurrentHostTime().saturating_sub(at)) };
        let waited = Duration::from_nanos(since).saturating_sub(lasted);
        intake.sound(self.track, pcm, waited);
    }
}

/// What a track is read from. Any difference means opening it again.
#[derive(Clone, Debug, PartialEq)]
struct Source {
    device: AudioObjectID,
    uid: String,
    rate: f64,
}

struct Stream {
    source: Source,
    device: AudioObjectID,
    callback: AudioDeviceIOProcID,
    rate: f64,
    resampler: Resampler,
    // Goes away after the callback: see Drop.
    _tap: Option<Tap>,
}

impl Stream {
    fn open(
        track: Track,
        source: Source,
        stream: u32,
        events: mpsc::Sender<Event>,
    ) -> Result<Self> {
        let tap = match track {
            Track::Mic => None,
            Track::Sys => Some(Tap::new(&source.uid)?),
        };
        let device = tap.as_ref().map_or(source.device, |t| t.aggregate);
        let rate = sample_rate(device).context("o aparelho de som não respondeu")?;
        let resampler = Resampler::new(rate)?;
        let block = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  at: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _out_at: NonNull<AudioTimeStamp>| {
                // SAFETY: Core Audio keeps both valid during the call.
                let (mono, at) = unsafe { (mix(input), at.as_ref().mHostTime) };
                if !mono.is_empty() {
                    let _ = events.send(Event::Sound {
                        stream,
                        track,
                        mono,
                        at,
                    });
                }
            },
        );
        let mut callback: AudioDeviceIOProcID = None;
        // SAFETY: Core Audio copies the block and frees it with the callback.
        check(
            unsafe {
                AudioDeviceCreateIOProcIDWithBlock(
                    NonNull::from(&mut callback),
                    device,
                    None,
                    RcBlock::as_ptr(&block),
                )
            },
            "não deu para ouvir o aparelho de som",
        )?;
        let opened = Self {
            source,
            device,
            callback,
            rate,
            resampler,
            _tap: tap,
        };
        // SAFETY: the callback was created for this device just above.
        check(
            unsafe { AudioDeviceStart(device, callback) },
            "o aparelho de som não começou",
        )?;
        Ok(opened)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: created in `open` and destroyed once. A device that is gone
        // answers with an error, and then there is nothing left to stop.
        unsafe {
            AudioDeviceStop(self.device, self.callback);
            AudioDeviceDestroyIOProcID(self.device, self.callback);
        }
    }
}

/// Every channel added up. Two are averaged; more than that are usually empty
/// ones, and dividing by all of them would only make a voice quieter.
///
/// # Safety
/// `list` must be valid, with 32-bit float samples, as devices deliver them.
unsafe fn mix(list: NonNull<AudioBufferList>) -> Vec<f32> {
    // SAFETY: the list is followed by `mNumberBuffers` buffers.
    let buffers = unsafe {
        let first = &raw const (*list.as_ptr()).mBuffers;
        std::slice::from_raw_parts(
            first.cast::<AudioBuffer>(),
            (*list.as_ptr()).mNumberBuffers as usize,
        )
    };
    let mut mono: Vec<f32> = Vec::new();
    let mut channels = 0;
    for buffer in buffers {
        let width = buffer.mNumberChannels as usize;
        if buffer.mData.is_null() || width == 0 {
            continue;
        }
        channels += width;
        // SAFETY: Core Audio filled `mDataByteSize` bytes of floats.
        let samples = unsafe {
            std::slice::from_raw_parts(
                buffer.mData.cast::<f32>(),
                buffer.mDataByteSize as usize / size_of::<f32>(),
            )
        };
        mono.resize(mono.len().max(samples.len() / width), 0.0);
        for (sum, frame) in mono.iter_mut().zip(samples.chunks_exact(width)) {
            *sum += frame.iter().sum::<f32>();
        }
    }
    if channels > 1 {
        mono.iter_mut().for_each(|s| *s /= 2.0);
    }
    mono
}

/// A tap on one output, inside the device that lets it be read.
struct Tap {
    tap: AudioObjectID,
    aggregate: AudioObjectID,
}

impl Tap {
    fn new(output: &str) -> Result<Self> {
        // SAFETY: plain initialiser; no process is left out, stream 0 is the main one.
        let description = unsafe {
            CATapDescription::initExcludingProcesses_andDeviceUID_withStream(
                CATapDescription::alloc(),
                &NSArray::new(),
                &NSString::from_str(output),
                0,
            )
        };
        // SAFETY: simple properties of an object only we hold.
        let uid = unsafe {
            description.setName(&NSString::from_str("Tipiti"));
            description.setPrivate(true);
            description.setMuteBehavior(CATapMuteBehavior::Unmuted);
            description.UUID().UUIDString()
        };
        let mut made = Self {
            tap: kAudioObjectUnknown,
            aggregate: kAudioObjectUnknown,
        };
        // SAFETY: valid description and out pointer.
        check(
            unsafe { AudioHardwareCreateProcessTap(Some(&description), &mut made.tap) },
            "o macOS não deixou gravar essa saída de som",
        )?;
        let tap = dictionary(&[
            (kAudioSubTapUIDKey, &uid),
            (kAudioSubTapDriftCompensationKey, &NSNumber::new_bool(true)),
        ]);
        let aggregate = dictionary(&[
            (kAudioAggregateDeviceNameKey, &NSString::from_str("Tipiti")),
            (
                kAudioAggregateDeviceUIDKey,
                &NSString::from_str(&format!("app.tipiti.{}", uid)),
            ),
            (kAudioAggregateDeviceIsPrivateKey, &NSNumber::new_bool(true)),
            (
                kAudioAggregateDeviceTapListKey,
                &NSArray::from_retained_slice(&[tap]),
            ),
        ]);
        // SAFETY: NSDictionary and CFDictionary are the same object; the keys and values are the documented ones.
        check(
            unsafe {
                AudioHardwareCreateAggregateDevice(
                    &*Retained::as_ptr(&aggregate).cast::<CFDictionary>(),
                    NonNull::from(&mut made.aggregate),
                )
            },
            "o macOS não deixou ler essa saída de som",
        )?;
        Ok(made)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: created in `new` and destroyed once, when they exist.
        unsafe {
            if self.aggregate != kAudioObjectUnknown {
                AudioHardwareDestroyAggregateDevice(self.aggregate);
            }
            if self.tap != kAudioObjectUnknown {
                AudioHardwareDestroyProcessTap(self.tap);
            }
        }
    }
}

fn dictionary(entries: &[(&CStr, &NSObject)]) -> Retained<NSDictionary<NSString, NSObject>> {
    let keys: Vec<_> = entries
        .iter()
        .map(|(key, _)| NSString::from_str(&key.to_string_lossy()))
        .collect();
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&NSObject> = entries.iter().map(|(_, value)| *value).collect();
    NSDictionary::from_slices(&keys, &values)
}

pub(crate) fn pcm_format(rate: f64, float: bool) -> AudioStreamBasicDescription {
    let (kind, bytes) = match float {
        true => (kAudioFormatFlagIsFloat, 4),
        false => (kAudioFormatFlagIsSignedInteger, 2),
    };
    AudioStreamBasicDescription {
        mSampleRate: rate,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kind | kAudioFormatFlagIsPacked,
        mBytesPerPacket: bytes,
        mFramesPerPacket: 1,
        mBytesPerFrame: bytes,
        mChannelsPerFrame: 1,
        mBitsPerChannel: bytes * 8,
        mReserved: 0,
    }
}

/// From the device's rate to what the engine reads: 16 kHz mono s16le.
struct Resampler {
    converter: AudioConverterRef,
    ratio: f64,
}

/// "Nothing more for now": keeps the converter's memory between pieces.
const NO_MORE: i32 = 1;

impl Resampler {
    fn new(rate: f64) -> Result<Self> {
        let mut converter: AudioConverterRef = ptr::null_mut();
        // SAFETY: valid formats and out pointer.
        check(
            unsafe {
                AudioConverterNew(
                    NonNull::from(&mut pcm_format(rate, true)),
                    NonNull::from(&mut pcm_format(SAMPLE_RATE as f64, false)),
                    NonNull::from(&mut converter),
                )
            },
            "o macOS não converteu o som desse aparelho",
        )?;
        Ok(Self {
            converter,
            ratio: SAMPLE_RATE as f64 / rate,
        })
    }

    fn push(&mut self, mono: &[f32]) -> Result<Vec<u8>> {
        extern "C-unwind" fn feed(
            _: AudioConverterRef,
            packets: NonNull<u32>,
            list: NonNull<AudioBufferList>,
            _: *mut *mut AudioStreamPacketDescription,
            user: *mut c_void,
        ) -> i32 {
            // SAFETY: `user` is the slice below, which outlives the conversion.
            unsafe {
                let left = &mut *user.cast::<&[f32]>();
                *packets.as_ptr() = left.len() as u32;
                if left.is_empty() {
                    return NO_MORE;
                }
                let buffer = &mut (*list.as_ptr()).mBuffers[0];
                buffer.mNumberChannels = 1;
                buffer.mDataByteSize = size_of_val(*left) as u32;
                buffer.mData = left.as_ptr().cast_mut().cast();
                *left = &[];
                0
            }
        }
        // Room for what the converter was still holding too.
        let mut out = vec![0u8; ((mono.len() as f64 * self.ratio) as usize + 1024) * 2];
        let mut frames = out.len() as u32 / 2;
        let mut list = AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: 1,
                mDataByteSize: out.len() as u32,
                mData: out.as_mut_ptr().cast(),
            }],
        };
        let mut left = mono;
        // SAFETY: every pointer outlives the call, and `list` says how much fits in `out`.
        let status = unsafe {
            AudioConverterFillComplexBuffer(
                self.converter,
                Some(feed),
                (&raw mut left).cast(),
                NonNull::from(&mut frames),
                NonNull::from(&mut list),
                ptr::null_mut(),
            )
        };
        if status != NO_MORE {
            check(status, "o macOS não converteu o som desse aparelho")?;
        }
        out.truncate(frames as usize * 2);
        Ok(out)
    }
}

impl Drop for Resampler {
    fn drop(&mut self) {
        // SAFETY: created in `new` and disposed once.
        unsafe { AudioConverterDispose(self.converter) };
    }
}

pub(crate) fn check(status: i32, what: &str) -> Result<()> {
    if status == 0 {
        return Ok(());
    }
    // Most are four letters, like '!dev'.
    let code = status.to_be_bytes();
    if code.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
        bail!("{what} (erro {})", String::from_utf8_lossy(&code));
    }
    bail!("{what} (erro {status})")
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// # Safety
/// `T` must be the plain type the property holds.
unsafe fn property<T>(object: AudioObjectID, selector: u32, empty: T) -> Option<T> {
    let mut value = empty;
    let mut size = size_of::<T>() as u32;
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    // SAFETY: `size` says how much fits in `value`.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

fn text(object: AudioObjectID, selector: u32) -> Option<String> {
    // SAFETY: both selectors used here hold a CFString that we must release.
    let string = unsafe {
        let raw = property::<*mut CFString>(object, selector, ptr::null_mut())?;
        CFRetained::from_raw(NonNull::new(raw)?)
    };
    Some(string.to_string())
}

fn device_uid(device: AudioObjectID) -> Option<String> {
    text(device, kAudioDevicePropertyDeviceUID)
}

fn sample_rate(device: AudioObjectID) -> Option<f64> {
    // SAFETY: a Float64.
    unsafe { property(device, kAudioDevicePropertyNominalSampleRate, 0.0) }
        .filter(|rate| *rate > 0.0)
}

fn default_device(selector: u32) -> Option<AudioObjectID> {
    // SAFETY: an AudioObjectID.
    unsafe {
        property(
            kAudioObjectSystemObject as AudioObjectID,
            selector,
            kAudioObjectUnknown,
        )
    }
    .filter(|device| *device != kAudioObjectUnknown)
}

fn size_of_property(object: AudioObjectID, selector: u32, scope: u32) -> u32 {
    let mut size = 0;
    let mut address = address(selector, scope);
    // SAFETY: valid pointers.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&mut address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status == 0 { size } else { 0 }
}

fn has_streams(device: AudioObjectID, scope: u32) -> bool {
    size_of_property(device, kAudioDevicePropertyStreams, scope) > 0
}

fn device_list() -> Vec<AudioObjectID> {
    let system = kAudioObjectSystemObject as AudioObjectID;
    let selector = kAudioHardwarePropertyDevices;
    let mut size = size_of_property(system, selector, kAudioObjectPropertyScopeGlobal);
    let mut list = vec![kAudioObjectUnknown; size as usize / size_of::<AudioObjectID>()];
    if list.is_empty() {
        return list;
    }
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    // SAFETY: `size` says how much fits in the list.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(list.as_mut_ptr()).cast(),
        )
    };
    let found = size as usize / size_of::<AudioObjectID>();
    list.truncate(if status == 0 { found } else { 0 });
    list
}

/// Microphones and sound outputs, the default ones marked.
pub fn devices() -> Result<Devices> {
    listen_without_run_loop();
    let list = |scope, selector| {
        let default = default_device(selector);
        device_list()
            .into_iter()
            .filter(|d| has_streams(*d, scope))
            .filter_map(|d| {
                let name = device_uid(d)?;
                let description = text(d, kAudioObjectPropertyName)
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "Aparelho sem nome".into());
                Some(Device {
                    name,
                    description,
                    default: Some(d) == default,
                })
            })
            .collect()
    };
    Ok(Devices {
        microphones: list(
            kAudioObjectPropertyScopeInput,
            kAudioHardwarePropertyDefaultInputDevice,
        ),
        outputs: list(
            kAudioObjectPropertyScopeOutput,
            kAudioHardwarePropertyDefaultOutputDevice,
        ),
    })
}

/// Lets Core Audio use a thread of its own to notice devices coming and going.
/// Without it that waits for a main run loop, which the terminal does not have.
fn listen_without_run_loop() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let none: *const c_void = ptr::null();
        let mut address = address(
            kAudioHardwarePropertyRunLoop,
            kAudioObjectPropertyScopeGlobal,
        );
        // SAFETY: the property is a CFRunLoopRef, and null is the documented value for this.
        unsafe {
            AudioObjectSetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&mut address),
                0,
                ptr::null(),
                size_of::<*const c_void>() as u32,
                NonNull::from(&none).cast(),
            );
        }
    });
}

/// Keeps macOS from sleeping, or slowing us down in the background.
struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    fn new() -> Self {
        Self(
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                NSActivityOptions::UserInitiated,
                &NSString::from_str("Gravando"),
            ),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: it came from `beginActivity`.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

const NO_MICROPHONE: &str = "O macOS não deixa o Tipiti usar o microfone. Abra Ajustes do Sistema > Privacidade e Segurança > Microfone, ligue o Tipiti e comece de novo.";
const NO_SYSTEM: &str = "O macOS não deixa o Tipiti gravar o som do computador. Abra Ajustes do Sistema > Privacidade e Segurança > Gravação de Tela e Áudio do Sistema, ligue o Tipiti em \"Somente Gravação de Áudio do Sistema\" e comece de novo. Para gravar só o microfone, desmarque o som do computador.";

/// Without permission macOS hands over silence instead of an error, so this
/// has to be known before recording.
pub fn access(options: &Options) -> Result<Access> {
    let mut access = Access::Granted;
    match privacy::status(Permission::Microphone) {
        PermissionStatus::Denied | PermissionStatus::Restricted => bail!(NO_MICROPHONE),
        PermissionStatus::NotDetermined => access = Access::Undecided,
        _ => {}
    }
    if options.system {
        match SystemAudio::get().map(SystemAudio::status) {
            Some(SystemAudio::DENIED) => bail!(NO_SYSTEM),
            Some(SystemAudio::UNDECIDED) => access = Access::Undecided,
            _ => {}
        }
    }
    Ok(access)
}

/// Has macOS ask, and waits for the answers.
pub fn ask_access(options: &Options) -> Result<()> {
    let (answer, answers) = mpsc::channel();
    privacy::request(Permission::Microphone, move |_| {
        let _ = answer.send(());
    });
    let _ = answers.recv();
    // Without the microphone there is no recording: no point in asking more.
    if access(options)? == Access::Undecided
        && let Some(system) = SystemAudio::get()
        && system.status() == SystemAudio::UNDECIDED
    {
        system.ask();
    }
    access(options).map(|_| ())
}

/// macOS has no public way to know whether the computer's sound may be
/// recorded. These two functions are what its own settings use. When a future
/// version drops them, recording still works, only without this warning.
struct SystemAudio {
    preflight: unsafe extern "C" fn(*const NSString, *const c_void) -> c_int,
    request: unsafe extern "C" fn(*const NSString, *const c_void, *const c_void),
}

impl SystemAudio {
    const DENIED: c_int = 1;
    const UNDECIDED: c_int = 2;

    fn get() -> Option<&'static Self> {
        static FOUND: OnceLock<Option<SystemAudio>> = OnceLock::new();
        FOUND
            .get_or_init(|| {
                // SAFETY: a system library that stays loaded, and functions with these signatures.
                unsafe {
                    let library = libc::dlopen(
                        c"/System/Library/PrivateFrameworks/TCC.framework/TCC".as_ptr(),
                        libc::RTLD_LAZY,
                    );
                    if library.is_null() {
                        return None;
                    }
                    let preflight = libc::dlsym(library, c"TCCAccessPreflight".as_ptr());
                    let request = libc::dlsym(library, c"TCCAccessRequest".as_ptr());
                    if preflight.is_null() || request.is_null() {
                        return None;
                    }
                    Some(Self {
                        preflight: std::mem::transmute::<
                            *mut c_void,
                            unsafe extern "C" fn(*const NSString, *const c_void) -> c_int,
                        >(preflight),
                        request: std::mem::transmute::<
                            *mut c_void,
                            unsafe extern "C" fn(*const NSString, *const c_void, *const c_void),
                        >(request),
                    })
                }
            })
            .as_ref()
    }

    fn service() -> Retained<NSString> {
        NSString::from_str("kTCCServiceAudioCapture")
    }

    fn status(&self) -> c_int {
        // SAFETY: a live string and no options.
        unsafe { (self.preflight)(Retained::as_ptr(&Self::service()), ptr::null()) }
    }

    fn ask(&self) {
        let (answer, answers) = mpsc::channel();
        let block = RcBlock::new(move |_granted: Bool| {
            let _ = answer.send(());
        });
        // SAFETY: a live string, no options, and a block that is copied.
        unsafe {
            (self.request)(
                Retained::as_ptr(&Self::service()),
                ptr::null(),
                RcBlock::as_ptr(&block).cast(),
            );
        }
        drop(block);
        let _ = answers.recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, hz: f64, seconds: f64) -> Vec<f32> {
        (0..(rate * seconds) as usize)
            .map(|i| (i as f64 / rate * hz * std::f64::consts::TAU).sin() as f32 * 0.5)
            .collect()
    }

    #[test]
    fn resampling_in_pieces_keeps_the_time_and_the_pitch() {
        for rate in [44_100.0, 48_000.0, 16_000.0, 96_000.0] {
            let mut resampler = Resampler::new(rate).unwrap();
            let mut pcm = Vec::new();
            for piece in tone(rate, 440.0, 10.0).chunks(512) {
                pcm.extend(resampler.push(piece).unwrap());
            }
            let samples: Vec<i16> = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes(*s))
                .collect();
            assert!(
                samples.len().abs_diff(160_000) < 160,
                "{rate}: {}",
                samples.len()
            );
            let turns = samples.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            assert!(turns.abs_diff(4400) <= 2, "{rate}: {turns}");
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((16_000..17_000).contains(&peak), "{rate}: {peak}");
        }
    }

    #[test]
    fn mixes_channels_of_one_or_more_buffers() {
        #[repr(C)]
        struct Two {
            count: u32,
            buffers: [AudioBuffer; 2],
        }
        let (mut stereo, mut mono) = ([0.2f32, 0.4, -0.2, 0.0], [0.4f32, 0.2]);
        let buffer = |channels, data: &mut [f32]| AudioBuffer {
            mNumberChannels: channels,
            mDataByteSize: size_of_val(data) as u32,
            mData: data.as_mut_ptr().cast(),
        };
        let mut list = Two {
            count: 2,
            buffers: [buffer(2, &mut stereo), buffer(1, &mut mono)],
        };
        // SAFETY: the same layout as an AudioBufferList with two buffers.
        let mixed = unsafe { mix(NonNull::from(&mut list).cast()) };
        assert!((mixed[0] - 0.5).abs() < 1e-6 && mixed[1].abs() < 1e-6);
    }
}
