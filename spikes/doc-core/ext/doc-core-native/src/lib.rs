//! The document kernel spike: one Rust document owns text, history, revision
//! and dirty state; TSX shows it through `<Editor>` views and drives Vim
//! through `winc-vim`'s synchronous `Host`.

mod document;
pub mod position;

use nsh_core::prelude::*;

use document::{DocState, Document, SelectionState, TextEdit};
pub use position::Position;

/// One open document.
#[class]
pub struct Doc {
    inner: Document,
}

#[class]
impl Doc {
    /// A document whose text is `text`.
    pub fn new(text: String) -> Self {
        Doc {
            inner: Document::new(&text),
        }
    }

    /// The document's text.
    pub fn text(&self) -> String {
        self.inner.text()
    }

    /// The current snapshot: text, revision, dirty state and selection.
    pub fn state(&self) -> DocState {
        self.inner.state()
    }

    /// The document's revision.
    #[getter]
    pub fn revision(&self) -> u32 {
        self.inner.revision().min(u32::MAX as u64) as u32
    }

    /// Whether the document has changes since the last saved revision.
    #[getter]
    pub fn dirty(&self) -> bool {
        self.inner.dirty()
    }

    /// Applies an edit batch based on `baseRevision`; rejects a stale batch.
    pub fn apply_edits(
        &mut self,
        base_revision: u32,
        edits: Vec<TextEdit>,
    ) -> Result<DocState, String> {
        self.inner.apply_edits(base_revision, edits)
    }

    /// Replaces the whole text as one formatter step based on `baseRevision`.
    pub fn replace_all(&mut self, base_revision: u32, text: String) -> Result<DocState, String> {
        self.inner.replace_all(base_revision, text)
    }

    /// Takes the whole text an `<Editor>` reported as the minimal change.
    pub fn sync_editor(&mut self, value: String) -> DocState {
        self.inner.sync_editor(value)
    }

    /// Sets the primary selection without editing text.
    pub fn set_selection(&mut self, selection: SelectionState) -> DocState {
        self.inner.set_selection(selection)
    }

    /// Undoes one step; `null` when there is nothing to undo.
    pub fn undo(&mut self) -> Option<DocState> {
        self.inner.undo()
    }

    /// Redoes one step; `null` when there is nothing to redo.
    pub fn redo(&mut self) -> Option<DocState> {
        self.inner.redo()
    }

    /// Marks the current revision saved, so the document is clean.
    pub fn mark_saved(&mut self) -> DocState {
        self.inner.mark_saved()
    }
}

/// What the nshm exports to TSX.
#[native_module("doc-core-native")]
fn native(registry: &mut Registry) {
    registry.class::<Doc>();
}
