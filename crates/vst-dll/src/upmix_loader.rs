//! Loads the upmixer on its own thread and hands it to the audio callback without locks.

use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use xfi_shared_ipc::UpmixStatus;

use crate::cmss::CmssUpmixer;
use crate::com::{Apartment, HResult};
use crate::stereo_upmix::StereoUpmixer;

/// The sound card can still be starting when the audio service loads the plugin.
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
const MAX_RETRIES: u32 = 6;

struct Loaded {
    sample_rate: u32,
    upmixer: Box<dyn StereoUpmixer>,
}

/// Both pointers own a `Box<Loaded>` or are null, and change hands only by `swap`.
struct Mailbox {
    /// Sample rate to load for, 0 = none.
    wanted: AtomicU32,
    ready: AtomicPtr<Loaded>,
    /// Given back by the audio callback, which must not free memory or unload DLLs.
    retired: AtomicPtr<Loaded>,
    status: AtomicU32,
    error: AtomicI32,
    is_closing: AtomicBool,
}

impl Mailbox {
    fn new() -> Self {
        Self {
            wanted: AtomicU32::new(0),
            ready: AtomicPtr::new(ptr::null_mut()),
            retired: AtomicPtr::new(ptr::null_mut()),
            status: AtomicU32::new(UpmixStatus::Off as u32),
            error: AtomicI32::new(0),
            is_closing: AtomicBool::new(false),
        }
    }

    /// Frees what the slot holds and returns the sample rate it was made for.
    fn discard(slot: &AtomicPtr<Loaded>) -> Option<u32> {
        let loaded = slot.swap(ptr::null_mut(), Ordering::AcqRel);
        if loaded.is_null() {
            return None;
        }
        Some(unsafe { Box::from_raw(loaded) }.sample_rate)
    }

    fn report(&self, status: UpmixStatus, error: HResult) {
        self.error.store(error, Ordering::Relaxed);
        self.status.store(status as u32, Ordering::Release);
    }
}

impl Drop for Mailbox {
    fn drop(&mut self) {
        Self::discard(&self.ready);
        Self::discard(&self.retired);
    }
}

pub struct UpmixLoader {
    mailbox: Arc<Mailbox>,
    worker: Option<JoinHandle<()>>,
    current: Option<Box<Loaded>>,
    requested: u32,
}

impl UpmixLoader {
    /// Starts the worker, which sleeps until the upmix is switched on.
    pub fn start() -> Self {
        let mut loader = Self::idle();
        let mailbox = Arc::clone(&loader.mailbox);
        match thread::Builder::new()
            .name("xfi-upmix-loader".into())
            .spawn(move || run_worker(&mailbox))
        {
            Ok(worker) => loader.worker = Some(worker),
            Err(e) => loader
                .mailbox
                .report(UpmixStatus::Unavailable, e.raw_os_error().unwrap_or(-1)),
        }
        loader
    }

    /// A loader without a worker: nothing is ever upmixed.
    pub fn idle() -> Self {
        Self {
            mailbox: Arc::new(Mailbox::new()),
            worker: None,
            current: None,
            requested: 0,
        }
    }

    #[cfg(test)]
    pub fn with_loaded(sample_rate: u32, upmixer: Box<dyn StereoUpmixer>) -> Self {
        let mut loader = Self::idle();
        loader.current = Some(Box::new(Loaded {
            sample_rate,
            upmixer,
        }));
        loader
    }

    /// Asks for an upmixer at `sample_rate`, or for none with 0. Safe in the callback.
    pub fn request(&mut self, sample_rate: u32) {
        if self.requested != sample_rate {
            self.requested = sample_rate;
            self.mailbox.wanted.store(sample_rate, Ordering::Release);
            self.wake();
        }
        self.exchange();
    }

    fn exchange(&mut self) {
        let is_stale = |loaded: &Loaded| loaded.sample_rate != self.requested;
        if self.current.as_deref().is_some_and(is_stale)
            && self.mailbox.retired.load(Ordering::Acquire).is_null()
        {
            if let Some(old) = self.current.take() {
                self.mailbox
                    .retired
                    .store(Box::into_raw(old), Ordering::Release);
                self.wake();
            }
        }
        if self.current.is_none() && !self.mailbox.ready.load(Ordering::Acquire).is_null() {
            let ready = self.mailbox.ready.swap(ptr::null_mut(), Ordering::AcqRel);
            if !ready.is_null() {
                self.current = Some(unsafe { Box::from_raw(ready) });
            }
        }
    }

    pub fn upmixer(&mut self) -> Option<&mut dyn StereoUpmixer> {
        let loaded = self.current.as_deref_mut()?;
        (loaded.sample_rate == self.requested).then_some(loaded.upmixer.as_mut())
    }

    pub fn status(&self) -> (UpmixStatus, HResult) {
        let status = UpmixStatus::from_u32(self.mailbox.status.load(Ordering::Acquire));
        (status, self.mailbox.error.load(Ordering::Relaxed))
    }

    fn wake(&self) {
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }
}

impl Drop for UpmixLoader {
    /// Waits for the worker: the host may unload this DLL right afterwards.
    fn drop(&mut self) {
        // Freed by the worker, which has COM initialized.
        if let Some(loaded) = self.current.take() {
            let raw = Box::into_raw(loaded);
            let previous = self.mailbox.retired.swap(raw, Ordering::AcqRel);
            if !previous.is_null() {
                let spare = self.mailbox.ready.swap(previous, Ordering::AcqRel);
                if !spare.is_null() {
                    drop(unsafe { Box::from_raw(spare) });
                }
            }
        }
        self.mailbox.is_closing.store(true, Ordering::Release);
        self.wake();
        if let Some(worker) = self.worker.take() {
            // A panic aborts the process in release builds, so there is nothing to report.
            let _ = worker.join();
        }
    }
}

fn run_worker(mailbox: &Mailbox) {
    // Without COM every load fails, which `status` then shows.
    let apartment = Apartment::enter();
    let mut loaded_rate = 0;
    let mut retries_left = 0;
    loop {
        // Off and on again can be over before this thread wakes. Then the wish looks
        // unchanged, but the upmixer it refers to has come back.
        if Mailbox::discard(&mailbox.retired) == Some(loaded_rate) {
            loaded_rate = 0;
        }
        if mailbox.is_closing.load(Ordering::Acquire) {
            Mailbox::discard(&mailbox.ready);
            return;
        }
        let wanted = mailbox.wanted.load(Ordering::Acquire);
        let is_new = wanted != loaded_rate;
        if is_new {
            retries_left = MAX_RETRIES;
            Mailbox::discard(&mailbox.ready);
            loaded_rate = wanted;
        }
        if wanted == 0 {
            mailbox.report(UpmixStatus::Off, 0);
            thread::park();
            continue;
        }
        if retries_left == 0 {
            thread::park();
            continue;
        }
        mailbox.report(UpmixStatus::Loading, 0);
        let result = match &apartment {
            Ok(apartment) => CmssUpmixer::load(apartment, wanted),
            Err(hr) => Err(*hr),
        };
        match result {
            Ok(upmixer) => {
                let loaded = Box::new(Loaded {
                    sample_rate: wanted,
                    upmixer: Box::new(upmixer),
                });
                let raw = Box::into_raw(loaded);
                mailbox.ready.store(raw, Ordering::Release);
                mailbox.report(UpmixStatus::Ready, 0);
                retries_left = 0;
            }
            Err(hr) => {
                mailbox.report(UpmixStatus::Unavailable, hr);
                retries_left -= 1;
                thread::park_timeout(RETRY_INTERVAL);
            }
        }
    }
}
