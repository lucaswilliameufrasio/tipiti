//! Safe wrapper over the C engine (engine/include/tipiti_engine.h).
use crate::store::Track;
use anyhow::{Result, anyhow};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

const TP_OK: c_int = 0;
const TP_ABORTED: c_int = 1;

#[repr(C)]
struct TpEngine {
    _private: [u8; 0],
}

#[repr(C)]
struct RunOptions {
    track: *const c_char,
    language: *const c_char,
    block_ms: c_int,
    on_progress: Option<extern "C" fn(*mut c_void, i64, i64, c_int, c_int)>,
    should_abort: Option<extern "C" fn(*mut c_void) -> c_int>,
    user_data: *mut c_void,
}

unsafe extern "C" {
    fn tp_run_options_init(opts: *mut RunOptions);
    fn tp_engine_open(
        path: *const c_char,
        threads: c_int,
        out: *mut *mut TpEngine,
        err: *mut c_char,
        len: usize,
    ) -> c_int;
    fn tp_engine_close(engine: *mut TpEngine);
    fn tp_engine_transcribe(
        engine: *mut TpEngine,
        dir: *const c_char,
        opts: *const RunOptions,
        err: *mut c_char,
        len: usize,
    ) -> c_int;
}

#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub done_ms: i64,
    pub total_ms: i64,
    pub blocks_done: i32,
    pub blocks_total: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Finished blocks stay on disk; the next call goes on from there.
    Cancelled,
}

/// The engine is built for AVX2; without it the first block would crash.
fn check_processor() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2"))
    {
        return Err(anyhow!(
            "O processador deste computador é antigo demais para transcrever (falta AVX2). A gravação está salva."
        ));
    }
    Ok(())
}

pub struct Engine(*mut TpEngine);

// The engine has no thread affinity; `&mut self` keeps it to one at a time.
unsafe impl Send for Engine {}

struct Callbacks<'a> {
    progress: &'a mut dyn FnMut(Progress),
    cancelled: &'a dyn Fn() -> bool,
}

extern "C" fn on_progress(
    user: *mut c_void,
    done_ms: i64,
    total_ms: i64,
    blocks_done: c_int,
    blocks_total: c_int,
) {
    // SAFETY: `user` is the Callbacks that outlives tp_engine_transcribe.
    let callbacks = unsafe { &mut *user.cast::<Callbacks>() };
    (callbacks.progress)(Progress {
        done_ms,
        total_ms,
        blocks_done,
        blocks_total,
    });
}

extern "C" fn should_abort(user: *mut c_void) -> c_int {
    // SAFETY: as above; the engine calls both from the calling thread.
    let callbacks = unsafe { &*user.cast::<Callbacks>() };
    (callbacks.cancelled)().into()
}

fn c_path(path: &Path) -> Result<CString> {
    Ok(CString::new(path.as_os_str().as_bytes())?)
}

fn message(buffer: &[c_char]) -> anyhow::Error {
    // SAFETY: the engine writes with snprintf, so it is NUL-terminated.
    anyhow!(
        "{}",
        unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy()
    )
}

impl Engine {
    /// `threads` 0 lets the runtime choose.
    pub fn open(model: &Path, threads: i32) -> Result<Self> {
        check_processor()?;
        let path = c_path(model)?;
        let mut err = [0 as c_char; 512];
        let mut engine = ptr::null_mut();
        // SAFETY: valid pointers that outlive the call.
        let status = unsafe {
            tp_engine_open(
                path.as_ptr(),
                threads,
                &mut engine,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if status != TP_OK {
            return Err(message(&err));
        }
        Ok(Self(engine))
    }

    pub fn transcribe(
        &mut self,
        dir: &Path,
        track: Track,
        progress: &mut dyn FnMut(Progress),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Outcome> {
        let dir = c_path(dir)?;
        let track = CString::new(track.prefix())?;
        let mut callbacks = Callbacks {
            progress,
            cancelled,
        };
        let mut err = [0 as c_char; 512];
        // SAFETY: every pointer outlives the call; init fills the struct.
        let status = unsafe {
            let mut opts = std::mem::zeroed::<RunOptions>();
            tp_run_options_init(&mut opts);
            opts.track = track.as_ptr();
            opts.on_progress = Some(on_progress);
            opts.should_abort = Some(should_abort);
            opts.user_data = (&raw mut callbacks).cast();
            tp_engine_transcribe(self.0, dir.as_ptr(), &opts, err.as_mut_ptr(), err.len())
        };
        match status {
            TP_OK => Ok(Outcome::Done),
            TP_ABORTED => Ok(Outcome::Cancelled),
            _ => Err(message(&err)),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: opened by tp_engine_open and closed once.
        unsafe { tp_engine_close(self.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_model_is_an_error_not_a_crash() {
        let error = Engine::open(Path::new("/nao/existe.gguf"), 1)
            .err()
            .unwrap();
        assert!(
            error.to_string().contains("modelo não encontrado"),
            "{error}"
        );
    }
}
