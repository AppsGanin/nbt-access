use crate::contracts::VolumeIssue;
// Only for read-only OS queries. Never interrupt a disk write on a deadline.
use std::{
    io::{self, Read},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

type Cache = std::collections::HashMap<Vec<std::ffi::OsString>, std::process::Output>;
thread_local! {
    static DEADLINE:std::cell::Cell<Option<Instant>>=const{std::cell::Cell::new(None)};
    static ISSUE:std::cell::Cell<Option<VolumeIssue>>=const{std::cell::Cell::new(None)};
    static CACHE:std::cell::RefCell<Option<Cache>>=const{std::cell::RefCell::new(None)};
}

pub fn report(issue: VolumeIssue) {
    if DEADLINE.with(|d| d.get().is_some()) {
        ISSUE.with(|i| {
            let old = i.take();
            i.set(old.or(Some(issue)))
        })
    }
}
pub fn take_issue() -> Option<VolumeIssue> {
    ISSUE.with(|i| i.take())
}
fn remaining() -> io::Result<Duration> {
    let maximum = Duration::from_secs(8);
    let limit = DEADLINE.with(|slot| {
        slot.get().map_or(maximum, |d| {
            d.saturating_duration_since(Instant::now()).min(maximum)
        })
    });
    if limit.is_zero() {
        Err(io::ErrorKind::TimedOut.into())
    } else {
        Ok(limit)
    }
}
// Scope caching to one read-only inventory. Revalidation always runs outside this scope.
pub(crate) fn inventory<T>(read: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            CACHE.with(|slot| slot.replace(None));
            DEADLINE.with(|d| d.set(None));
            take_issue();
        }
    }
    let _reset = Reset;
    DEADLINE.with(|d| d.set(Some(Instant::now() + Duration::from_secs(12))));
    CACHE.with(|slot| slot.replace(Some(Cache::new())));
    read()
}

pub(crate) trait Probe {
    fn probe(&mut self) -> io::Result<std::process::Output>;
}

impl Probe for Command {
    fn probe(&mut self) -> io::Result<std::process::Output> {
        let key: Vec<_> = std::iter::once(self.get_program())
            .chain(self.get_args())
            .map(|v| v.to_owned())
            .collect();
        if let Some(hit) = CACHE.with(|slot| slot.borrow().as_ref()?.get(&key).cloned()) {
            return Ok(hit);
        }
        let result = remaining()
            .and_then(|limit| bounded(self, limit))
            .inspect_err(|err| {
                report(match err.kind() {
                    io::ErrorKind::PermissionDenied => VolumeIssue::Permission,
                    io::ErrorKind::NotFound => VolumeIssue::MissingTool,
                    io::ErrorKind::TimedOut => VolumeIssue::TimedOut,
                    _ => VolumeIssue::Unreadable,
                })
            })?;
        if result.status.success() {
            CACHE.with(|slot| {
                if let Some(cache) = slot.borrow_mut().as_mut() {
                    cache.insert(key, result.clone());
                }
            });
        }
        Ok(result)
    }
}

fn bounded(command: &mut Command, limit: Duration) -> io::Result<std::process::Output> {
    let deadline = Instant::now() + limit;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut pipe = child.stdout.take().expect("piped stdout");
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = send.send(pipe.read_to_end(&mut bytes).map(|_| bytes));
    });
    let outcome = (|| {
        let stdout = recv
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| io::ErrorKind::TimedOut)??;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(std::process::Output {
                    stdout,
                    status,
                    stderr: vec![],
                });
            }
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(5));
        }
    })();
    if outcome.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn cache_does_not_outlive_inventory() {
        inventory(|| {
            for _ in 0..2 {
                assert!(Command::new("/bin/echo")
                    .arg("ok")
                    .probe()
                    .unwrap()
                    .status
                    .success())
            }
            CACHE.with(|slot| assert_eq!(slot.borrow().as_ref().unwrap().len(), 1));
        });
        CACHE.with(|slot| assert!(slot.borrow().is_none()));
    }
    #[test]
    fn expired_budget_does_not_spawn_new_processes() {
        inventory(|| {
            DEADLINE.with(|d| d.set(Some(Instant::now())));
            assert_eq!(
                Command::new("/nonexistent").probe().unwrap_err().kind(),
                io::ErrorKind::TimedOut
            );
            assert!(matches!(take_issue(), Some(VolumeIssue::TimedOut)));
        });
        assert_eq!(remaining().unwrap(), Duration::from_secs(8));
    }
    #[test]
    fn stalled_query_is_bounded() {
        let err = bounded(
            Command::new("/bin/sleep").arg("4"),
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }
    #[test]
    fn drains_output_exceeding_pipe_capacity() {
        let out = Command::new("/bin/sh")
            .args(["-c", "head -c 262144 /dev/zero"])
            .probe()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 262144);
    }
}
