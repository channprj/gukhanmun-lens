//! What the lens knows about the screen, without input or output.

mod patch;
#[cfg(test)]
mod tests;
mod track;
mod types;

pub use patch::{patches, pitch};
pub use track::{Cache, add, follow, unread};
pub use types::{Frame, Line, Patch, Reading, Rect, Span};
