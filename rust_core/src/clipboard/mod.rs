//! Clipboard access.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::content::Content;
use crate::error::Result;

pub enum Reading {
    Empty,
    /// Marked as confidential by its source, usually a password manager.
    Confidential,
    Content(Content),
}

/// Access to one clipboard. Used from a single dedicated thread.
pub trait Clipboard: Send {
    /// A number that changes with every copy, where the platform has one.
    fn revision(&mut self) -> Option<u64>;
    /// Fails with [`crate::Error::TooLarge`] instead of loading huge items.
    fn read(&mut self, max_bytes: usize) -> Result<Reading>;
    /// Received files are saved to `download_dir` first.
    fn write(&mut self, content: &Content, download_dir: &Path) -> Result<()>;
}

/// The clipboard of the operating system.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn system_clipboard() -> Result<Box<dyn Clipboard>> {
    Ok(Box::new(desktop::SystemClipboard::new()?))
}

/// Mobile systems only let the foreground app touch the clipboard, so the
/// Flutter side handles it.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn system_clipboard() -> Result<Box<dyn Clipboard>> {
    Ok(Box::new(NoClipboard))
}

pub struct NoClipboard;

impl Clipboard for NoClipboard {
    fn revision(&mut self) -> Option<u64> {
        Some(0)
    }
    fn read(&mut self, _: usize) -> Result<Reading> {
        Ok(Reading::Empty)
    }
    fn write(&mut self, _: &Content, _: &Path) -> Result<()> {
        Ok(())
    }
}

/// In-memory clipboard for tests. Clones share their contents.
#[derive(Clone, Default)]
pub struct MemoryClipboard(Arc<Mutex<MemoryState>>);

#[derive(Default)]
struct MemoryState {
    revision: u64,
    content: Option<Content>,
    confidential: bool,
}

impl MemoryClipboard {
    /// Acts like a user copying something.
    pub fn copy(&self, content: Content) {
        self.set(content, false);
    }

    pub fn copy_confidential(&self, content: Content) {
        self.set(content, true);
    }

    pub fn content(&self) -> Option<Content> {
        self.0.lock().expect("clipboard lock").content.clone()
    }

    fn set(&self, content: Content, confidential: bool) {
        let mut state = self.0.lock().expect("clipboard lock");
        state.revision += 1;
        state.content = Some(content);
        state.confidential = confidential;
    }
}

impl Clipboard for MemoryClipboard {
    fn revision(&mut self) -> Option<u64> {
        Some(self.0.lock().expect("clipboard lock").revision)
    }

    fn read(&mut self, max_bytes: usize) -> Result<Reading> {
        let state = self.0.lock().expect("clipboard lock");
        match &state.content {
            None => Ok(Reading::Empty),
            Some(_) if state.confidential => Ok(Reading::Confidential),
            Some(content) if content.size() > max_bytes => Err(crate::Error::TooLarge),
            Some(content) => Ok(Reading::Content(content.clone())),
        }
    }

    fn write(&mut self, content: &Content, _: &Path) -> Result<()> {
        self.set(content.clone(), false);
        Ok(())
    }
}
