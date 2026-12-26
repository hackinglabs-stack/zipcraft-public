// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs engine commands on a background thread so the window stays responsive.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use zipcraft_engine::{CancelToken, Command, CommandId, Context, Error, Limits, Outcome, Progress, Result};

#[derive(Default)]
pub struct Counter {
    pub bytes: AtomicU64,
    /// Expected bytes; 0 when unknown.
    pub total: AtomicU64,
    pub entries: AtomicU64,
    pub current: Mutex<String>,
}

impl Counter {
    /// Fraction done (0.0–1.0), when the total is known.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.bytes.load(Ordering::Relaxed) as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }
}

impl Progress for Counter {
    fn entry(&self, name: &str, _index: u64, _total: u64) {
        self.entries.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut current) = self.current.lock() {
            current.clear();
            current.push_str(name);
        }
    }

    fn bytes(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    fn total(&self, bytes: u64) {
        self.total.store(bytes, Ordering::Relaxed);
    }
}

pub struct Job {
    pub id: CommandId,
    pub command: Command,
    pub cancel: CancelToken,
    pub progress: Arc<Counter>,
    receiver: mpsc::Receiver<Result<Outcome>>,
}

impl Job {
    /// Starts `command` on a new thread. `notify` is called once it ends
    /// (used to wake the UI).
    pub fn spawn(command: Command, limits: Limits, notify: impl Fn() + Send + 'static) -> Self {
        let cancel = CancelToken::new();
        let progress = Arc::new(Counter::default());
        let (sender, receiver) = mpsc::channel();
        let (thread_cancel, thread_progress, thread_command) = (cancel.clone(), Arc::clone(&progress), command.clone());
        let spawned = std::thread::Builder::new().name(String::from("zipcraft-job")).spawn(move || {
            let mut ctx = Context::new(&thread_cancel, thread_progress.as_ref());
            ctx.limits = limits;
            let result = zipcraft_engine::execute(&thread_command, &ctx);
            let _ = sender.send(result);
            notify();
        });
        let job = Self { id: command.id(), command, cancel, progress, receiver };
        if let Err(e) = spawned {
            // Report the failure through the normal channel.
            let (sender, receiver) = mpsc::channel();
            let _ = sender.send(Err(Error::io("start worker thread", "", e)));
            return Self { receiver, ..job };
        }
        job
    }

    /// The result, once available.
    pub fn poll(&self) -> Option<Result<Outcome>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Error::Cancelled)),
        }
    }

    /// Blocks until the result is available (tests and shutdown).
    pub fn wait(&self) -> Result<Outcome> {
        self.receiver.recv().unwrap_or(Err(Error::Cancelled))
    }
}
