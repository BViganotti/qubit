//! Bounded in-memory job store for Server-Sent Events.
//!
//! The Studio has no database. Jobs live for a short time in memory, are capped
//! in number and event volume, and are polled by one SSE connection. Finished
//! jobs are removed opportunistically.

use crate::json::Json;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Maximum retained jobs.
pub const MAX_JOBS: usize = 64;
/// Maximum events per job (including progress and result).
pub const MAX_JOB_EVENTS: usize = 512;
/// Maximum age of a finished job.
pub const JOB_TTL: Duration = Duration::from_secs(120);

/// Poll response for one job.
#[derive(Clone, Debug, PartialEq)]
pub struct JobPoll {
    /// New events since the cursor.
    pub events: Vec<Json>,
    /// True when the producer called `finish`.
    pub done: bool,
    /// False when the job id is unknown or expired.
    pub found: bool,
}

impl JobPoll {
    fn missing() -> Self {
        Self {
            events: Vec::new(),
            done: true,
            found: false,
        }
    }
}

struct JobRecord {
    events: Vec<Json>,
    done: bool,
    created: Instant,
    finished_at: Option<Instant>,
}

/// Thread-safe bounded job store.
pub struct JobStore {
    inner: Mutex<HashMap<String, JobRecord>>,
    counter: AtomicU64,
    salt: u64,
}

impl Default for JobStore {
    fn default() -> Self {
        Self::new()
    }
}

impl JobStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos() as u64);
        let address = &time as *const u64 as usize as u64;
        Self {
            inner: Mutex::new(HashMap::new()),
            counter: AtomicU64::new(1),
            salt: time ^ address.rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Creates a job and returns its id, or `None` when the store is full.
    pub fn create(&self) -> Option<String> {
        let mut inner = self.inner.lock().ok()?;
        cleanup(&mut inner);
        if inner.len() >= MAX_JOBS {
            return None;
        }
        let counter = self.counter.fetch_add(1, Ordering::Relaxed);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos() as u64);
        let id = format!("{:016x}{:08x}", self.salt ^ time, counter);
        inner.insert(
            id.clone(),
            JobRecord {
                events: Vec::new(),
                done: false,
                created: Instant::now(),
                finished_at: None,
            },
        );
        Some(id)
    }

    /// Appends one event. Silently drops events beyond the per-job cap.
    pub fn push(&self, id: &str, event: Json) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        let Some(job) = inner.get_mut(id) else {
            return;
        };
        if job.done || job.events.len() >= MAX_JOB_EVENTS {
            return;
        }
        job.events.push(event);
    }

    /// Marks a job complete.
    pub fn finish(&self, id: &str) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        if let Some(job) = inner.get_mut(id) {
            job.done = true;
            job.finished_at = Some(Instant::now());
        }
    }

    /// Returns events after `cursor` without blocking.
    #[must_use]
    pub fn poll(&self, id: &str, cursor: usize) -> JobPoll {
        let Ok(inner) = self.inner.lock() else {
            return JobPoll::missing();
        };
        let Some(job) = inner.get(id) else {
            return JobPoll::missing();
        };
        let start = cursor.min(job.events.len());
        JobPoll {
            events: job.events[start..].to_vec(),
            done: job.done,
            found: true,
        }
    }

    /// Number of retained jobs (test/diagnostics).
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.lock().map_or(0, |inner| inner.len())
    }

    /// True when no jobs are retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn cleanup(inner: &mut HashMap<String, JobRecord>) {
    let now = Instant::now();
    inner.retain(|_, job| {
        if let Some(finished) = job.finished_at {
            now.duration_since(finished) < JOB_TTL
        } else {
            now.duration_since(job.created) < JOB_TTL * 4
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_push_poll_and_finish() {
        let store = JobStore::new();
        let id = store.create().unwrap();
        assert_eq!(store.len(), 1);
        store.push(&id, Json::from("one"));
        store.push(&id, Json::from("two"));
        let first = store.poll(&id, 0);
        assert!(first.found);
        assert!(!first.done);
        assert_eq!(first.events.len(), 2);
        let second = store.poll(&id, 2);
        assert!(second.events.is_empty());
        store.finish(&id);
        let final_poll = store.poll(&id, 2);
        assert!(final_poll.done);
        store.push(&id, Json::from("ignored"));
        assert!(store.poll(&id, 2).events.is_empty());
    }

    #[test]
    fn missing_jobs_are_reported() {
        let store = JobStore::new();
        let poll = store.poll("nope", 0);
        assert!(!poll.found);
        assert!(poll.done);
    }

    #[test]
    fn event_cap_is_enforced() {
        let store = JobStore::new();
        let id = store.create().unwrap();
        for index in 0..(MAX_JOB_EVENTS + 10) {
            store.push(&id, Json::from(index as u64));
        }
        let poll = store.poll(&id, 0);
        assert_eq!(poll.events.len(), MAX_JOB_EVENTS);
    }

    #[test]
    fn ids_are_unique() {
        let store = JobStore::new();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..32 {
            assert!(seen.insert(store.create().unwrap()));
        }
    }

    #[test]
    fn job_cap_is_enforced() {
        let store = JobStore::new();
        for _ in 0..MAX_JOBS {
            assert!(store.create().is_some());
        }
        assert!(store.create().is_none());
        assert_eq!(store.len(), MAX_JOBS);
    }

    #[test]
    fn cursor_beyond_end_is_safe() {
        let store = JobStore::new();
        let id = store.create().unwrap();
        store.push(&id, Json::Null);
        assert!(store.poll(&id, 99).events.is_empty());
    }
}
