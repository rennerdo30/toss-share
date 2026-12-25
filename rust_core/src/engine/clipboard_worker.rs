//! The one thread that touches the clipboard. It watches for local copies and
//! applies received items, so the two can never race each other.

use std::sync::Weak;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use super::{Event, Inner};
use crate::clipboard::{Clipboard, Reading};
use crate::content::Content;
use crate::error::{Error, Result};

const THREAD_NAME: &str = "toss-clipboard";

pub enum Command {
    Write(Content),
    SendCurrent,
    Stop,
}

pub struct ClipboardWorker(Sender<Command>);

impl ClipboardWorker {
    pub fn new() -> (Self, Receiver<Command>) {
        let (tx, rx) = channel();
        (Self(tx), rx)
    }

    // A closed channel means the engine is shutting down.
    pub fn write(&self, content: Content) {
        let _ = self.0.send(Command::Write(content));
    }

    pub fn send_current(&self) {
        let _ = self.0.send(Command::SendCurrent);
    }

    pub fn stop(&self) {
        let _ = self.0.send(Command::Stop);
    }
}

struct Worker {
    clipboard: Box<dyn Clipboard>,
    engine: Weak<Inner>,
    revision: Option<u64>,
    digest: Option<[u8; 32]>,
}

pub fn spawn(
    clipboard: Box<dyn Clipboard>,
    commands: Receiver<Command>,
    engine: Weak<Inner>,
    poll: Duration,
) -> Result<()> {
    let mut worker = Worker {
        clipboard,
        engine,
        revision: None,
        digest: None,
    };
    std::thread::Builder::new()
        .name(THREAD_NAME.into())
        .spawn(move || {
            // What was copied before the start is not news.
            worker.remember_current();
            loop {
                match commands.recv_timeout(poll) {
                    Ok(Command::Write(content)) => worker.write(&content),
                    Ok(Command::SendCurrent) => worker.check(true),
                    Err(RecvTimeoutError::Timeout) => worker.check(false),
                    Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        })?;
    Ok(())
}

impl Worker {
    fn emit(&self, event: Event) {
        if let Some(engine) = self.engine.upgrade() {
            engine.emit(event);
        }
    }

    fn max_bytes(&self) -> usize {
        self.engine
            .upgrade()
            .map_or(0, |engine| engine.settings().max_item_bytes())
    }

    /// Marks the present contents as already handled. They are read back
    /// rather than assumed, because systems re-encode what is written.
    fn remember_current(&mut self) {
        self.revision = self.clipboard.revision();
        // With a revision counter there is no need to load the contents.
        if self.revision.is_none() {
            self.digest = match self.clipboard.read(self.max_bytes()) {
                Ok(Reading::Content(content)) => Some(content.digest()),
                _ => None,
            };
        }
    }

    fn write(&mut self, content: &Content) {
        let Some(engine) = self.engine.upgrade() else {
            return;
        };
        if let Err(error) = self.clipboard.write(content, &engine.config.download_dir) {
            tracing::warn!(%error, "cannot write clipboard");
            engine.emit(Event::ClipboardFailed);
        }
        self.remember_current();
    }

    fn check(&mut self, requested: bool) {
        let revision = self.clipboard.revision();
        if !requested && revision.is_some() && revision == self.revision {
            return;
        }
        self.revision = revision;
        match self.clipboard.read(self.max_bytes()) {
            Ok(Reading::Empty) => {}
            Ok(Reading::Confidential) => self.emit(Event::ItemConfidential),
            Ok(Reading::Content(content)) => {
                if revision.is_none() {
                    let digest = Some(content.digest());
                    if !requested && digest == self.digest {
                        return;
                    }
                    self.digest = digest;
                }
                if let Some(engine) = self.engine.upgrade() {
                    engine.local_copy(content, requested);
                }
            }
            Err(Error::TooLarge) => self.emit(Event::ItemTooLarge),
            // Another program may hold the clipboard, or the format may be
            // unsupported. The next copy gets a new chance.
            Err(error) => tracing::debug!(%error, "cannot read clipboard"),
        }
    }
}
