//! Rust side of the large-file spike: the whole-text ceiling probes
//! (`Bench`), the disk-backed windowed document (`Document`), and the
//! Winc syntax highlighter adapter.

mod bench;
mod document;

use nsh_core::prelude::*;

pub use bench::Bench;
pub use document::Document;

/// What the crate exports to TSX, imported from `large-file-native`.
#[native_module("large-file-native")]
fn native(registry: &mut Registry) {
    registry.module::<Bench>().class::<Document>();
}
