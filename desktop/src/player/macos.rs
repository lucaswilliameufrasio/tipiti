//! Plays through an audio queue, which follows the system's default output.
use super::{Mixer, Shared, Stretch, fill};
use crate::capture::{check, pcm_format};
use crate::store::SAMPLE_RATE;
use anyhow::Result;
use objc2_audio_toolbox::{
    AudioQueueAllocateBuffer, AudioQueueBufferRef, AudioQueueDispose, AudioQueueEnqueueBuffer,
    AudioQueueNewOutput, AudioQueueRef, AudioQueueStart, AudioQueueStop,
};
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const BUFFERS: usize = 3;
/// 40 ms each.
const BUFFER_BYTES: u32 = SAMPLE_RATE as u32 / 25 * 2;

struct Source {
    mixer: Mixer,
    shared: Arc<Shared>,
    stretch: Mutex<Stretch>,
    /// False while the queue is being stopped, so its buffers come to rest.
    running: AtomicBool,
}

impl Source {
    /// # Safety
    /// `buffer` must belong to `queue` and be out of it.
    unsafe fn refill(&self, queue: AudioQueueRef, buffer: AudioQueueBufferRef) {
        // SAFETY: the queue allocated BUFFER_BYTES for it, and nobody else has it now.
        unsafe {
            let data = std::slice::from_raw_parts_mut(
                (*buffer).mAudioData.as_ptr().cast::<u8>(),
                BUFFER_BYTES as usize,
            );
            let mut stretch = self.stretch.lock().unwrap_or_else(|e| e.into_inner());
            fill(&self.mixer, &self.shared, &mut stretch, data);
            (*buffer).mAudioDataByteSize = BUFFER_BYTES;
            if AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()) != 0 {
                self.shared.failed.store(true, Ordering::Relaxed);
            }
        }
    }
}

pub struct Output {
    queue: AudioQueueRef,
    buffers: [AudioQueueBufferRef; BUFFERS],
    source: Box<Source>,
}

unsafe extern "C-unwind" fn played(
    user: *mut c_void,
    queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
) {
    // SAFETY: `user` is the Source, which is freed only after the queue.
    let source = unsafe { &*user.cast::<Source>() };
    // At the end of the recording the queue runs dry and lets the device rest.
    if source.running.load(Ordering::Acquire) && source.shared.playing.load(Ordering::Relaxed) {
        // SAFETY: the queue has just given this buffer back.
        unsafe { source.refill(queue, buffer) };
    }
}

impl Output {
    pub fn open(mixer: Mixer, shared: Arc<Shared>) -> Result<Self> {
        let mut output = Self {
            queue: ptr::null_mut(),
            buffers: [ptr::null_mut(); BUFFERS],
            source: Box::new(Source {
                mixer,
                shared,
                stretch: Mutex::new(Stretch::at(0)),
                running: AtomicBool::new(false),
            }),
        };
        let problem = "não deu para abrir a saída de som";
        // SAFETY: valid pointers; the Source is boxed, so its address stays, and Drop frees the queue first.
        unsafe {
            check(
                AudioQueueNewOutput(
                    NonNull::from(&mut pcm_format(SAMPLE_RATE as f64, false)),
                    Some(played),
                    (&raw const *output.source).cast_mut().cast(),
                    None,
                    None,
                    0,
                    NonNull::from(&mut output.queue),
                ),
                problem,
            )?;
            for buffer in &mut output.buffers {
                check(
                    AudioQueueAllocateBuffer(output.queue, BUFFER_BYTES, NonNull::from(buffer)),
                    problem,
                )?;
            }
        }
        Ok(output)
    }

    pub fn active(&self, on: bool) {
        self.source.running.store(false, Ordering::Release);
        // SAFETY: stopping at once gives every buffer back before it returns,
        // so they can be filled again.
        unsafe {
            AudioQueueStop(self.queue, true);
            if !on {
                return;
            }
            self.source.running.store(true, Ordering::Release);
            for buffer in self.buffers {
                self.source.refill(self.queue, buffer);
            }
            if AudioQueueStart(self.queue, ptr::null()) != 0 {
                self.source.shared.failed.store(true, Ordering::Relaxed);
                self.source.shared.playing.store(false, Ordering::Relaxed);
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.source.running.store(false, Ordering::Release);
        if !self.queue.is_null() {
            // SAFETY: disposing at once ends the callbacks before the Source goes away.
            unsafe { AudioQueueDispose(self.queue, true) };
        }
    }
}
