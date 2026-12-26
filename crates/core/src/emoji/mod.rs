//! Emoji suggestions for file names and the contents of the emoji picker.

mod catalog;
mod guesser;

pub use catalog::{EmojiGroup, groups, search};
pub use guesser::guess;
