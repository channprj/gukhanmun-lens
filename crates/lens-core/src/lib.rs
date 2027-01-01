//! What the lens knows about the screen, without input or output.

mod patch;
mod screen;
mod sight;
#[cfg(test)]
mod tests;
mod tint;
mod track;
mod types;

pub use patch::{patches, pitch};
pub use screen::Screen;
pub use track::{Cache, add, unread};
pub use types::{Frame, Line, Patch, Picture, Reading, Rect, Shift, Span};
