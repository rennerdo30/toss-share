//! A bidirectional stream of frames, independent of what carries it.

use tokio::sync::mpsc;

use crate::error::{Error, Result};

/// Largest frame: one Noise message.
pub const MAX_FRAME: usize = 65_535;
/// Frames buffered per direction (about 1 MiB at most).
pub const BUFFER: usize = 16;

pub type Frame = Vec<u8>;

/// Dropping a link closes it. Frames already queued are still delivered.
#[derive(Debug)]
pub struct Link {
    pub tx: mpsc::Sender<Frame>,
    pub rx: mpsc::Receiver<Frame>,
}

impl Link {
    /// Two connected ends.
    pub fn pair() -> (Self, Self) {
        let (a_tx, b_rx) = mpsc::channel(BUFFER);
        let (b_tx, a_rx) = mpsc::channel(BUFFER);
        (Self { tx: a_tx, rx: a_rx }, Self { tx: b_tx, rx: b_rx })
    }

    pub async fn send(&self, frame: Frame) -> Result<()> {
        self.tx.send(frame).await.map_err(|_| Error::Closed)
    }

    pub async fn recv(&mut self) -> Result<Frame> {
        self.rx.recv().await.ok_or(Error::Closed)
    }
}
