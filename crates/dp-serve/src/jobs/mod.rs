mod store;
mod worker;

pub use store::{Also, Job, JobForm, State, Store, now};
pub use worker::{request, spawn_worker};

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

/// FIFO of job ids waiting for the single worker.
#[derive(Default)]
pub struct Queue {
    ids: Mutex<VecDeque<String>>,
    ready: Condvar,
    /// The running job that was asked to stop.
    stop: Mutex<Option<String>>,
}

impl Queue {
    pub fn push(&self, id: String) {
        self.ids.lock().unwrap().push_back(id);
        self.ready.notify_one();
    }

    pub fn pop_blocking(&self) -> String {
        let mut ids = self.ids.lock().unwrap();
        loop {
            if let Some(id) = ids.pop_front() {
                return id;
            }
            ids = self.ready.wait(ids).unwrap();
        }
    }

    /// Takes a waiting job out of the queue; false when it wasn't waiting.
    pub fn remove(&self, id: &str) -> bool {
        let mut ids = self.ids.lock().unwrap();
        let n = ids.len();
        ids.retain(|q| q != id);
        ids.len() < n
    }

    /// Asks the running job `id` to stop; it ends within seconds.
    pub fn stop(&self, id: &str) {
        *self.stop.lock().unwrap() = Some(id.into());
    }

    pub fn stopped(&self, id: &str) -> bool {
        self.stop.lock().unwrap().as_deref() == Some(id)
    }

    /// Number of jobs waiting ahead of `id`, or `None` if it isn't queued.
    pub fn ahead_of(&self, id: &str) -> Option<usize> {
        self.ids.lock().unwrap().iter().position(|q| q == id)
    }
}
