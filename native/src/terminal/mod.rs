//! 端末（TM1）。`libghostty-vt` で状態を持ち、GPUI で描く。PTY は `sdedit_core::pty_manager`。

mod find;
pub mod header;
mod keys;
mod links;
mod paste;
mod screen;
mod select;
mod view;

pub use screen::Signal;
pub use view::{Copy, Find, Paste, SelectAll, TerminalEvent, TerminalView};
