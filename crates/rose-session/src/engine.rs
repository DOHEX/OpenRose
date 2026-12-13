//! The session task: tokio I/O driver over the sans-I/O [`Session`] core. One
//! task owns the core, the link's writer and its notification stream, and the
//! reply channels of in-flight requests, so none of it needs locking.
//!
//! Loop shape: write the frame the core hands out (notifications and requests
//! keep being served while the write is in flight), otherwise sleep until the
//! core's next deadline or the next notification / request. Every input is
//! stamped with the current time; every decision the core made is delivered
//! right after.

mod clock;

use std::collections::HashMap;

use rose_proto::{BatteryCell, ModelSpec};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};

use crate::link::{FrameWriter, Link, TransportError};
use crate::session::{Output, Session};
use crate::state::{DeviceState, LogEntry, Reported, WriteOutcome};
use crate::{CommandError, Request, SessionHandle};

const LOG_CAPACITY: usize = 512;
const REQUEST_QUEUE: usize = 64;

type CommandReply = oneshot::Sender<Result<WriteOutcome, CommandError>>;
type RefreshReply = oneshot::Sender<Result<(), CommandError>>;

enum Flow {
    Continue,
    End,
}

fn std_now() -> std::time::Instant {
    Instant::now().into_std()
}

async fn sleep_until_opt(deadline: Option<std::time::Instant>) {
    match deadline {
        Some(t) => sleep_until(Instant::from_std(t)).await,
        None => std::future::pending().await,
    }
}

pub(crate) fn spawn(
    model: &'static ModelSpec,
    link: Link,
    saved_case: Option<Reported<BatteryCell>>,
) -> (SessionHandle, broadcast::Receiver<LogEntry>) {
    let (requests_tx, requests_rx) = mpsc::channel(REQUEST_QUEUE);
    let session = Session::new(model, std_now(), clock::local_now(), saved_case);
    let (state_tx, state_rx) = watch::channel(session.state().clone());
    let (log_tx, log_rx) = broadcast::channel(LOG_CAPACITY);
    let engine = Engine {
        session,
        state: state_tx,
        log: log_tx,
        requests: requests_rx,
        sends: HashMap::new(),
        refreshes: HashMap::new(),
    };
    tokio::spawn(engine.run(link));
    (SessionHandle { requests: requests_tx, state: state_rx }, log_rx)
}

struct Engine {
    session: Session,
    state: watch::Sender<DeviceState>,
    log: broadcast::Sender<LogEntry>,
    requests: mpsc::Receiver<Request>,
    sends: HashMap<u64, CommandReply>,
    refreshes: HashMap<u64, RefreshReply>,
}

impl Engine {
    async fn run(mut self, link: Link) {
        let Link { mut writer, mut notifications } = link;
        loop {
            if let Some(frame) = self.session.next_write(std_now()) {
                self.deliver();
                match self.write(&mut *writer, &mut notifications, &frame).await {
                    Flow::Continue => continue,
                    Flow::End => break,
                }
            }
            let deadline = self.session.next_deadline();
            tokio::select! {
                biased;
                chunk = notifications.recv() => match chunk {
                    Some(chunk) => self.on_chunk(&chunk),
                    None => break,
                },
                request = self.requests.recv() => match self.on_request(request) {
                    Flow::Continue => {}
                    Flow::End => break,
                },
                () = sleep_until_opt(deadline) => {
                    self.session.tick(std_now());
                    self.deliver();
                }
            }
        }
        self.shut_down();
    }

    async fn write(
        &mut self,
        writer: &mut dyn FrameWriter,
        notifications: &mut mpsc::Receiver<Vec<u8>>,
        frame: &[u8],
    ) -> Flow {
        let result = {
            let write = writer.write(frame);
            tokio::pin!(write);
            loop {
                tokio::select! {
                    result = &mut write => break result,
                    chunk = notifications.recv() => match chunk {
                        Some(chunk) => self.on_chunk(&chunk),
                        None => return Flow::End,
                    },
                    request = self.requests.recv() => match self.on_request(request) {
                        Flow::Continue => {}
                        Flow::End => return Flow::End,
                    },
                }
            }
        };
        match result {
            Ok(()) => self.session.written(Ok(()), std_now()),
            Err(TransportError::Disconnected) => return Flow::End,
            Err(TransportError::Write(e)) => self.session.written(Err(e), std_now()),
        }
        self.deliver();
        Flow::Continue
    }

    fn on_chunk(&mut self, chunk: &[u8]) {
        self.session.feed(chunk, std_now());
        self.deliver();
    }

    fn on_request(&mut self, request: Option<Request>) -> Flow {
        match request {
            Some(Request::Send(command, reply)) => {
                let id = self.session.send(command);
                self.sends.insert(id, reply);
            }
            Some(Request::Refresh(reply)) => {
                let id = self.session.refresh();
                self.refreshes.insert(id, reply);
            }
            Some(Request::Close) | None => return Flow::End,
        }
        self.deliver();
        Flow::Continue
    }

    /// Publishes the core's state when it changed, then forwards what it
    /// decided: log entries to the log channel, outcomes to their requests.
    fn deliver(&mut self) {
        if self.session.take_state_changed() {
            self.state.send_replace(self.session.state().clone());
        }
        while let Some(output) = self.session.pop_output() {
            match output {
                Output::Log(entry) => {
                    let _ = self.log.send(entry);
                }
                Output::Sent { id, result } => {
                    if let Some(reply) = self.sends.remove(&id) {
                        let _ = reply.send(result);
                    }
                }
                Output::Refreshed { id, result } => {
                    if let Some(reply) = self.refreshes.remove(&id) {
                        let _ = reply.send(result);
                    }
                }
            }
        }
    }

    /// The session is over: the last snapshot stays, every waiter fails.
    fn shut_down(&mut self) {
        self.session.close();
        self.deliver();
        self.requests.close();
        while let Ok(request) = self.requests.try_recv() {
            match request {
                Request::Send(_, reply) => {
                    let _ = reply.send(Err(CommandError::Closed));
                }
                Request::Refresh(reply) => {
                    let _ = reply.send(Err(CommandError::Closed));
                }
                Request::Close => {}
            }
        }
    }
}
