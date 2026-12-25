//! Logs to a daily file and to stderr. Clipboard contents never get here.

use std::path::Path;
use std::sync::OnceLock;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

const FILTER_VARIABLE: &str = "TOSS_LOG";
const DEFAULT_FILTER: &str = "info,mdns_sd=warn";
const KEPT_FILES: usize = 5;

/// Flushes the log file for as long as the process lives.
static GUARD: OnceLock<WorkerGuard> = OnceLock::new();

pub fn init(directory: &Path) {
    #[cfg(windows)]
    crate::crash::install(directory);
    let filter = EnvFilter::try_from_env(FILTER_VARIABLE).unwrap_or_else(|_| DEFAULT_FILTER.into());
    let file = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("toss")
        .filename_suffix("log")
        .max_log_files(KEPT_FILES)
        .build(directory);
    let file_layer = match file {
        Ok(file) => {
            let (writer, guard) = tracing_appender::non_blocking(file);
            let _ = GUARD.set(guard);
            Some(fmt::layer().with_ansi(false).with_writer(writer))
        }
        Err(error) => {
            eprintln!("cannot write a log file: {error}");
            None
        }
    };
    // Already set when the app hot-restarts.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(fmt::layer().with_writer(std::io::stderr))
        .try_init();
    std::panic::set_hook(Box::new(|info| {
        // The message could contain user data, the location cannot.
        let location = info.location().map(ToString::to_string);
        tracing::error!(?location, "internal error");
    }));
}
