//! Work off the UI thread, with progress and cancelling.
use anyhow::{Result, anyhow};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, mpsc};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Control {
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    wake: Wake,
}

impl Control {
    /// 0 to 1. The interface is woken only when the whole percentage changes.
    pub fn progress(&self, value: f64) {
        let percent = (value.clamp(0.0, 1.0) * 100.0) as u32;
        if self.progress.swap(percent, Ordering::Relaxed) != percent {
            (self.wake)();
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub struct Job<T> {
    control: Control,
    result: mpsc::Receiver<Result<T>>,
}

impl<T: Send + 'static> Job<T> {
    pub fn start(
        wake: Wake,
        work: impl FnOnce(&Control) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        let control = Control {
            progress: Arc::default(),
            cancel: Arc::default(),
            wake,
        };
        let (send, result) = mpsc::channel();
        let inside = control.clone();
        std::thread::Builder::new()
            .name("tipiti-job".into())
            .spawn(move || {
                let _ = send.send(work(&inside));
                // Hang up first, so whoever wakes finds the answer.
                drop(send);
                (inside.wake)();
            })?;
        Ok(Self { control, result })
    }

    pub fn percent(&self) -> u32 {
        self.control.progress.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.control.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelling(&self) -> bool {
        self.control.cancelled()
    }

    /// The answer, once.
    pub fn poll(&self) -> Option<Result<T>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err(anyhow!("a tarefa parou de repente")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn reports_progress_cancels_and_survives_a_panic() {
        let job = Job::start(Arc::new(|| {}), |c| {
            c.progress(0.42);
            while !c.cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok("parou")
        })
        .unwrap();
        assert!(job.poll().is_none());
        while job.percent() != 42 {
            std::thread::yield_now();
        }
        job.cancel();
        assert_eq!(job.result.recv().unwrap().unwrap(), "parou");

        let broken = Job::<()>::start(Arc::new(|| {}), |_| panic!("de propósito")).unwrap();
        let answer = loop {
            if let Some(answer) = broken.poll() {
                break answer;
            }
        };
        assert!(answer.is_err());
    }
}
