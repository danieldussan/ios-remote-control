//! How much the video may send, for slow links.

use serde::{Deserialize, Serialize};

/// Each one lighter than the one before. Resolution and frames per second cannot be asked
/// for, so a level is only a ceiling on the bitrate, and the iPhone may not obey it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Normal,
    Light,
    Fast,
    Ultra,
}

impl Level {
    /// Bits per second; `None` leaves the offer as it is.
    // ponytail: provisional numbers, corrected by what `probe levels` measures.
    pub fn ceiling(self) -> Option<u64> {
        match self {
            Level::Normal => None,
            Level::Light => Some(600_000),
            Level::Fast => Some(300_000),
            Level::Ultra => Some(150_000),
        }
    }
}
