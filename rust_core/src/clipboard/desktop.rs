//! Clipboard of macOS, Windows and Linux.

use std::io::Cursor;
use std::path::Path;

use arboard::ImageData;
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, codecs::png::PngEncoder};

use super::{Clipboard, Reading};
use crate::content::{Content, save_files};
use crate::error::{Error, Result};

/// Bound for decoded images, against tiny files that expand enormously.
const MAX_DECODED_IMAGE: u64 = 512 * 1024 * 1024;

pub struct SystemClipboard(arboard::Clipboard);

impl From<arboard::Error> for Error {
    fn from(error: arboard::Error) -> Self {
        Self::Clipboard(error.to_string())
    }
}

/// "This format is not on the clipboard" is an answer, not a failure.
fn available<T>(result: Result<T, arboard::Error>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(arboard::Error::ContentNotAvailable | arboard::Error::ConversionFailure) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

impl SystemClipboard {
    pub fn new() -> Result<Self> {
        Ok(Self(arboard::Clipboard::new()?))
    }

    fn read_content(&mut self, max_bytes: usize) -> Result<Option<Content>> {
        if let Some(paths) = available(self.0.get().file_list())?.filter(|p| !p.is_empty()) {
            return Content::from_paths(&paths, max_bytes).map(Some);
        }
        if let Some(text) = available(self.0.get_text())?.filter(|t| !t.is_empty()) {
            return Ok(Some(match available(self.0.get().html())? {
                Some(html) if !html.is_empty() => Content::Html { html, text },
                _ => Content::Text(text),
            }));
        }
        match available(self.0.get_image())? {
            Some(image) => encode_png(&image).map(|png| Some(Content::Image(png))),
            None => Ok(None),
        }
    }
}

impl Clipboard for SystemClipboard {
    fn revision(&mut self) -> Option<u64> {
        platform::revision()
    }

    fn read(&mut self, max_bytes: usize) -> Result<Reading> {
        if platform::is_confidential() {
            return Ok(Reading::Confidential);
        }
        match self.read_content(max_bytes)? {
            None => Ok(Reading::Empty),
            Some(content) if content.size() > max_bytes => Err(Error::TooLarge),
            Some(content) => Ok(Reading::Content(content)),
        }
    }

    fn write(&mut self, content: &Content, download_dir: &Path) -> Result<()> {
        match content {
            Content::Text(text) => self.0.set_text(text)?,
            Content::Html { html, text } => self.0.set_html(html, Some(text))?,
            Content::Image(png) => self.0.set_image(decode_png(png)?)?,
            Content::Files(files) => {
                let paths = save_files(files, download_dir)?;
                self.0.set().file_list(&paths)?;
            }
        }
        Ok(())
    }
}

fn encode_png(image: &ImageData<'_>) -> Result<Vec<u8>> {
    let failed = || Error::Clipboard("cannot encode image".into());
    let width = u32::try_from(image.width).map_err(|_| failed())?;
    let height = u32::try_from(image.height).map_err(|_| failed())?;
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&image.bytes, width, height, ExtendedColorType::Rgba8)
        .map_err(|_| failed())?;
    Ok(png)
}

fn decode_png(png: &[u8]) -> Result<ImageData<'static>> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODED_IMAGE);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| Error::Clipboard("cannot decode image".into()))?
        .into_rgba8();
    Ok(ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        bytes: image.into_raw().into(),
    })
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_app_kit::NSPasteboard;

    /// See <http://nspasteboard.org>.
    const CONFIDENTIAL_TYPES: [&str; 3] = [
        "org.nspasteboard.ConcealedType",
        "org.nspasteboard.TransientType",
        "com.agilebits.onepassword",
    ];

    pub fn revision() -> Option<u64> {
        u64::try_from(NSPasteboard::generalPasteboard().changeCount()).ok()
    }

    pub fn is_confidential() -> bool {
        NSPasteboard::generalPasteboard()
            .types()
            .is_some_and(|types| {
                types
                    .iter()
                    .any(|t| CONFIDENTIAL_TYPES.contains(&t.to_string().as_str()))
            })
    }
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod platform {
    use windows_sys::Win32::System::DataExchange::{
        GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };

    /// Documented under "Cloud Clipboard and Clipboard History Formats".
    const EXCLUDE_FORMAT: &str = "ExcludeClipboardContentFromMonitorProcessing";

    pub fn revision() -> Option<u64> {
        // SAFETY: takes no arguments and has no preconditions.
        match unsafe { GetClipboardSequenceNumber() } {
            0 => None,
            number => Some(number.into()),
        }
    }

    pub fn is_confidential() -> bool {
        let name: Vec<u16> = EXCLUDE_FORMAT.encode_utf16().chain([0]).collect();
        // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call.
        unsafe {
            let format = RegisterClipboardFormatW(name.as_ptr());
            format != 0 && IsClipboardFormatAvailable(format) != 0
        }
    }
}

/// X11 and Wayland have no change counter, and arboard does not expose the
/// `x-kde-passwordManagerHint` marker, so Linux detects changes by comparing
/// content and cannot recognize confidential items.
#[cfg(target_os = "linux")]
mod platform {
    pub fn revision() -> Option<u64> {
        None
    }

    pub fn is_confidential() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_round_trip_through_png() {
        let image = ImageData {
            width: 2,
            height: 1,
            bytes: vec![255, 0, 0, 255, 0, 255, 0, 128].into(),
        };
        let decoded = decode_png(&encode_png(&image).unwrap()).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.bytes, image.bytes);
    }

    #[test]
    fn invalid_images_are_errors() {
        assert!(decode_png(b"not a png").is_err());
    }

    /// Uses the clipboard of the logged-in user, so it only runs on request.
    /// It refuses to replace anything but plain text, which it puts back.
    #[test]
    #[ignore = "changes the system clipboard"]
    fn system_clipboard_round_trips() {
        const LIMIT: usize = 100 * 1024 * 1024;
        let dir = tempfile::tempdir().unwrap();
        let mut clipboard = SystemClipboard::new().unwrap();
        let previous = match clipboard.read(LIMIT).unwrap() {
            Reading::Empty => None,
            Reading::Content(Content::Text(text)) => Some(Content::Text(text)),
            _ => panic!("the clipboard holds something that cannot be put back"),
        };

        let image = ImageData {
            width: 2,
            height: 2,
            bytes: [200, 100, 50, 255].repeat(4).into(),
        };
        let items = [
            Content::Text("toss test ünï 🎉".into()),
            Content::Html {
                html: "<b>toss</b>".into(),
                text: "toss".into(),
            },
            Content::Image(encode_png(&image).unwrap()),
            Content::Files(vec![crate::content::FileItem {
                name: "toss test.txt".into(),
                data: b"hello".to_vec(),
            }]),
        ];
        let mut results = Vec::new();
        for item in &items {
            let before = clipboard.revision();
            clipboard.write(item, dir.path()).unwrap();
            let changed = before.is_none() || clipboard.revision() != before;
            let read = match clipboard.read(LIMIT) {
                Ok(Reading::Content(content)) => Some(content),
                _ => None,
            };
            results.push((changed, read));
        }
        match previous {
            Some(text) => clipboard.write(&text, dir.path()).unwrap(),
            None => clipboard.0.clear().unwrap(),
        }

        for (item, (changed, read)) in items.iter().zip(results) {
            let kind = item.kind();
            assert!(changed, "{kind:?} did not change the revision");
            let read = read.unwrap_or_else(|| panic!("{kind:?} was not readable"));
            match (item, &read) {
                // Systems wrap HTML in a document and re-encode images.
                (Content::Html { text, .. }, Content::Html { html, text: got }) => {
                    assert!(html.contains("toss") && got == text);
                }
                (Content::Image(_), Content::Image(png)) => {
                    let decoded = decode_png(png).unwrap();
                    assert_eq!((decoded.width, decoded.height), (2, 2));
                }
                _ => assert!(*item == read, "{kind:?} changed"),
            }
        }
    }
}
