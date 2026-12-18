//! Rust side of the large-file spike: the whole-text ceiling probes
//! (`Bench`), the disk-backed windowed document (`Document`), and the
//! Winc syntax highlighter adapter.

mod bench;
mod document;
mod winc_highlight;

use nsh_core::prelude::*;

pub use bench::Bench;
pub use document::Document;
pub use winc_highlight::{
    HighlightBench, HighlightComparison, MismatchExample, SyntaxCoverage, WincHighlighter,
};

/// What the crate exports to TSX, imported from `large-file-native`.
#[native_module("large-file-native")]
fn native(registry: &mut Registry) {
    registry.module::<Bench>().class::<Document>();
    registry.setup(winc_highlight::install);
}
