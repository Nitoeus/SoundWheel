//! Everything about the microphone side.

mod feed;
mod preview;
mod protocol;

pub use feed::{MicFeed, MicState, VoiceCleanup, is_studio_running};
pub use preview::MicPreview;
