//! Peak resident set size of this process.

use nix::sys::resource::{UsageWho, getrusage};

/// The process's peak resident set size so far, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PeakRss(u64);

impl PeakRss {
    /// Read the current peak from `getrusage(RUSAGE_SELF)`.
    ///
    /// # Errors
    ///
    /// Returns the system error.
    pub fn now() -> Result<Self, nix::Error> {
        let raw = u64::try_from(getrusage(UsageWho::RUSAGE_SELF)?.max_rss()).unwrap_or(0);
        // macOS reports bytes; Linux reports KiB.
        let bytes = if cfg!(target_os = "macos") {
            raw
        } else {
            raw * 1024
        };
        Ok(Self(bytes))
    }

    /// The peak in MiB.
    #[must_use]
    pub fn mebibytes(self) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "a printed approximation")]
        let bytes = self.0 as f64;
        bytes / (1024.0 * 1024.0)
    }
}
