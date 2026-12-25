//! Clipboard items as they travel between devices.

use std::fmt;
use std::path::PathBuf;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

const PREVIEW_CHARS: usize = 400;
const PREVIEW_FILES: usize = 20;
const MAX_FILE_NAME_CHARS: usize = 120;
const FALLBACK_FILE_NAME: &str = "file";
/// Device names Windows reserves regardless of extension.
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContentKind {
    Text,
    Html,
    Image,
    Files,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileItem {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Text(String),
    Html {
        html: String,
        text: String,
    },
    /// PNG-encoded.
    Image(Vec<u8>),
    Files(Vec<FileItem>),
}

/// Clipboard contents must never reach a log, so `Debug` shows only the shape.
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}({} bytes)", self.kind(), self.size())
    }
}

/// What the UI shows without loading the full item.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    pub kind: ContentKind,
    /// Start of the text, or file names separated by newlines.
    pub text: String,
    pub size: u64,
}

impl Content {
    pub fn kind(&self) -> ContentKind {
        match self {
            Self::Text(_) => ContentKind::Text,
            Self::Html { .. } => ContentKind::Html,
            Self::Image(_) => ContentKind::Image,
            Self::Files(_) => ContentKind::Files,
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Html { html, text } => html.len() + text.len(),
            Self::Image(png) => png.len(),
            Self::Files(files) => files.iter().map(|f| f.data.len()).sum(),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Files(files) => files.is_empty(),
            _ => self.size() == 0,
        }
    }

    pub fn preview(&self) -> Preview {
        let text = match self {
            Self::Text(text) | Self::Html { text, .. } => {
                text.chars().take(PREVIEW_CHARS).collect()
            }
            Self::Image(_) => String::new(),
            Self::Files(files) => files
                .iter()
                .take(PREVIEW_FILES)
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        };
        Preview {
            kind: self.kind(),
            text,
            size: self.size() as u64,
        }
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("content always serializes")
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        let mut content: Self =
            postcard::from_bytes(bytes).map_err(|_| Error::Invalid("clipboard item"))?;
        if let Self::Files(files) = &mut content {
            for file in files {
                file.name = safe_file_name(&file.name);
            }
        }
        Ok(content)
    }

    pub(crate) fn digest(&self) -> [u8; 32] {
        Sha256::digest(self.encode()).into()
    }

    /// Loads files, checking sizes before reading anything.
    pub fn from_paths(paths: &[PathBuf], max_bytes: usize) -> Result<Self> {
        let mut total = 0u64;
        for path in paths {
            let metadata = std::fs::metadata(path)?;
            if !metadata.is_file() {
                return Err(Error::Invalid("only regular files can be sent"));
            }
            total = total.saturating_add(metadata.len());
        }
        if total > max_bytes as u64 {
            return Err(Error::TooLarge);
        }
        let files = paths
            .iter()
            .map(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Ok(FileItem {
                    name: safe_file_name(&name),
                    data: std::fs::read(path)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self::Files(files))
    }
}

/// Reduces a name chosen by another device to a harmless single path component.
fn safe_file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    // Leading dots would hide the file, Windows drops trailing dots and spaces.
    let trimmed = cleaned
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' ']);
    let stem = trimmed.split('.').next().unwrap_or_default();
    if trimmed.is_empty()
        || RESERVED_NAMES
            .iter()
            .any(|r| r.eq_ignore_ascii_case(stem.trim()))
    {
        return FALLBACK_FILE_NAME.to_owned();
    }
    let count = trimmed.chars().count();
    // Keep the end, which carries the extension.
    trimmed
        .chars()
        .skip(count.saturating_sub(MAX_FILE_NAME_CHARS))
        .collect::<String>()
        .trim_start_matches(['.', ' '])
        .to_owned()
}

/// Writes files into `dir` without ever overwriting an existing one.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn save_files(files: &[FileItem], dir: &Path) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    files
        .iter()
        .map(|file| save_file(file, dir).map_err(Error::from))
        .collect()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn save_file(file: &FileItem, dir: &Path) -> std::io::Result<PathBuf> {
    use std::io::{ErrorKind, Write};
    const MAX_COPIES: u32 = 10_000;

    let name = safe_file_name(&file.name);
    let as_path = Path::new(&name);
    debug_assert!(
        as_path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    );
    let stem = as_path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = as_path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for copy in 0..MAX_COPIES {
        let path = match copy {
            0 => dir.join(&name),
            n => dir.join(format!("{stem} ({n}){extension}")),
        };
        match std::fs::File::create_new(&path) {
            Ok(mut target) => {
                target.write_all(&file.data)?;
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_file_names_are_neutralized() {
        for (input, expected) in [
            ("../../etc/passwd", "passwd"),
            ("..\\..\\boot.ini", "boot.ini"),
            ("C:\\x\\a.txt", "a.txt"),
            ("..", "file"),
            ("", "file"),
            (".bashrc", "bashrc"),
            ("con.txt", "file"),
            ("a\0b?.png", "ab.png"),
            ("report. ", "report"),
        ] {
            assert_eq!(safe_file_name(input), expected, "{input:?}");
        }
        let long = format!("{}.png", "x".repeat(500));
        assert!(safe_file_name(&long).ends_with(".png"));
    }

    #[test]
    fn decoding_sanitizes_names() {
        let hostile = Content::Files(vec![FileItem {
            name: "../evil.sh".into(),
            data: vec![1],
        }]);
        let Content::Files(files) = Content::decode(&hostile.encode()).unwrap() else {
            panic!("wrong kind");
        };
        assert_eq!(files[0].name, "evil.sh");
    }

    #[test]
    fn saving_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let file = |data: &[u8]| FileItem {
            name: "a.txt".into(),
            data: data.to_vec(),
        };
        let paths = save_files(&[file(b"1"), file(b"2")], dir.path()).unwrap();
        assert_eq!(std::fs::read(&paths[0]).unwrap(), b"1");
        assert_eq!(std::fs::read(&paths[1]).unwrap(), b"2");
        assert_eq!(paths[1].file_name().unwrap(), "a (1).txt");
    }

    #[test]
    fn size_is_checked_before_reading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big");
        std::fs::write(&path, vec![0; 100]).unwrap();
        assert!(matches!(
            Content::from_paths(std::slice::from_ref(&path), 99),
            Err(Error::TooLarge)
        ));
        assert_eq!(Content::from_paths(&[path], 100).unwrap().size(), 100);
        assert!(Content::from_paths(&[dir.path().to_owned()], 100).is_err());
    }

    #[test]
    fn debug_hides_contents() {
        let content = Content::Text("hunter2".into());
        assert!(!format!("{content:?}").contains("hunter2"));
    }

    #[test]
    fn garbage_does_not_decode() {
        assert!(Content::decode(&[0xff; 16]).is_err());
    }
}
