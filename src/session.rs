use crate::quest_api::QuestsSyncEvent;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Single,
    Random,
    Queue,
}

#[derive(Default)]
pub struct Session {
    active: Option<(Kind, Instant)>,
    accumulated: Duration,
}

impl Session {
    pub fn start(&mut self, kind: Kind, now: Instant) {
        self.stop(now);
        self.active = Some((kind, now));
    }

    pub fn stop(&mut self, now: Instant) {
        self.accumulated = self.total(now);
        self.active = None;
    }

    pub fn kind(&self) -> Option<Kind> {
        self.active.map(|(kind, _)| kind)
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        self.active
            .map_or(Duration::ZERO, |(_, start)| now.duration_since(start))
    }

    pub fn total(&self, now: Instant) -> Duration {
        self.accumulated + self.elapsed(now)
    }

    pub fn expired(&self, now: Instant, minutes: u32) -> Option<Kind> {
        let kind = self.kind()?;
        (kind != Kind::Queue && self.elapsed(now) >= Duration::from_secs(u64::from(minutes) * 60))
            .then_some(kind)
    }
}

// Dropping a run's receivers discards queued messages and disconnects late senders.
// Catalog refresh and enrollment use their own long-lived channel.
pub struct WorkerMessages {
    pub events: Sender<QuestsSyncEvent>,
    pub logs: Sender<String>,
    pub event_rx: Receiver<QuestsSyncEvent>,
    pub log_rx: Receiver<String>,
}

impl Default for WorkerMessages {
    fn default() -> Self {
        let (events, event_rx) = channel();
        let (logs, log_rx) = channel();
        Self {
            events,
            logs,
            event_rx,
            log_rx,
        }
    }
}
