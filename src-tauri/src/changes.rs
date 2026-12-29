//! Collapse repeated events into one wake-up and a bit set of changed sections.
use std::sync::{
    atomic::{AtomicU8, Ordering},
    mpsc::{self, Receiver, SyncSender, TrySendError},
    Arc,
};
#[derive(Clone)]
pub struct Changes {
    flags: Arc<AtomicU8>,
    signal: SyncSender<()>,
}
pub struct Inbox {
    flags: Arc<AtomicU8>,
    ready: Receiver<()>,
}
pub fn channel() -> (Changes, Inbox) {
    let flags = Arc::new(AtomicU8::new(0));
    let (signal, ready) = mpsc::sync_channel(1);
    (
        Changes {
            flags: flags.clone(),
            signal,
        },
        Inbox { flags, ready },
    )
}
impl Changes {
    pub fn send(&self, kind: &str) -> Result<(), ()> {
        let bits = match kind {
            "volumes" => 1,
            "adapters" => 2,
            "wake" => 4,
            _ => 3,
        };
        if self.flags.fetch_or(bits, Ordering::AcqRel) != 0 {
            return Ok(());
        }
        match self.signal.try_send(()) {
            Err(TrySendError::Disconnected(_)) => Err(()),
            _ => Ok(()),
        }
    }
}
impl Inbox {
    pub fn wait(&self) -> bool {
        self.ready.recv().is_ok()
    }
    pub fn take(&self) -> &'static str {
        match self.flags.swap(0, Ordering::AcqRel) {
            1 => "volumes",
            2 => "adapters",
            3 => "all",
            _ => "wake",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bursts_keep_both_sections() {
        let (tx, rx) = channel();
        for _ in 0..10000 {
            tx.send("volumes").unwrap();
        }
        assert!(rx.wait());
        tx.send("adapters").unwrap();
        assert_eq!(rx.take(), "all");
        assert!(rx.ready.try_recv().is_err());
    }
    #[test]
    fn wake_takes_priority_and_resets() {
        let (tx, rx) = channel();
        for event in ["adapters", "wake", "volumes"] {
            tx.send(event).unwrap();
        }
        assert!(rx.wait());
        assert_eq!(rx.take(), "wake");
        tx.send("volumes").unwrap();
        assert!(rx.wait());
        assert_eq!(rx.take(), "volumes");
    }
}
