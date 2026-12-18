//! The document kernel spike: one Rust document owns text, history, revision
//! and dirty state; TSX shows it through `<Editor>` views and drives Vim
//! through `winc-vim`'s synchronous `Host`.

mod document;
mod host;
pub mod position;

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use winc_core::{Lines, Selection};
use winc_vim::{HostOption, Message, Mode, Shared, Vim, VisualKind, notation};

use document::{DocState, Document, FoldState, SelectionState, TextEdit};
pub use position::Position;

/// One open document.
#[class]
pub struct Doc {
    pub(crate) inner: Document,
    pub(crate) vim: Vim,
    pub(crate) shared: Shared,
    pub(crate) others: Vec<Selection>,
    pub(crate) marks: BTreeMap<char, usize>,
    pub(crate) changes: Vec<usize>,
    pub(crate) jumps: Vec<usize>,
    pub(crate) jump_index: usize,
    pub(crate) tracked: Vec<usize>,
    pub(crate) clipboard: Option<String>,
    pub(crate) messages: Vec<Message>,
    pub(crate) last_message: String,
    pub(crate) folds: Vec<(usize, usize)>,
    pub(crate) options: Vec<(HostOption, usize)>,
}

impl Doc {
    fn mode_name(&self) -> String {
        match self.vim.mode() {
            Mode::Normal | Mode::OperatorPending => "normal".to_owned(),
            Mode::Insert => "insert".to_owned(),
            Mode::Visual => match self.vim.visual_kind() {
                Some(VisualKind::Block) => "visualBlock".to_owned(),
                Some(VisualKind::Line) => "visualLine".to_owned(),
                _ => "visual".to_owned(),
            },
        }
    }

    fn selection_state(&self, selection: Selection) -> SelectionState {
        SelectionState {
            anchor: position::char_to_position(&self.inner.text, selection.anchor),
            head: position::char_to_position(&self.inner.text, selection.head),
        }
    }

    fn snapshot(&self) -> DocState {
        let mut state = self.inner.state();
        let mut others = self.others.clone();
        others.sort_by_key(|selection| selection.from());
        let mut selections: Vec<SelectionState> = others
            .into_iter()
            .map(|selection| self.selection_state(selection))
            .collect();
        selections.push(state.selection);
        state.selections = selections;
        state.mode = self.mode_name();
        state.pending = notation::write(self.vim.pending());
        state.folded = self
            .folds
            .iter()
            .map(|&(first, last)| FoldState {
                start: first.min(u32::MAX as usize) as u32,
                end: last.min(u32::MAX as usize) as u32,
            })
            .collect();
        state.message = self.last_message.clone();
        state
    }
}

#[class]
impl Doc {
    /// A document whose text is `text`.
    pub fn new(text: String) -> Self {
        Doc {
            inner: Document::new(&text),
            vim: Vim::default(),
            shared: Shared::default(),
            others: Vec::new(),
            marks: BTreeMap::new(),
            changes: Vec::new(),
            jumps: Vec::new(),
            jump_index: 0,
            tracked: Vec::new(),
            clipboard: None,
            messages: Vec::new(),
            last_message: String::new(),
            folds: Vec::new(),
            options: Vec::new(),
        }
    }

    /// The document's text.
    pub fn text(&self) -> String {
        self.inner.text()
    }

    /// The current snapshot: text, revision, dirty state, selection and Vim
    /// state.
    pub fn state(&self) -> DocState {
        self.snapshot()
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
        self.inner.apply_edits(base_revision, edits)?;
        Ok(self.state())
    }

    /// Replaces the whole text as one formatter step based on `baseRevision`.
    pub fn replace_all(&mut self, base_revision: u32, text: String) -> Result<DocState, String> {
        self.inner.replace_all(base_revision, text)?;
        Ok(self.state())
    }

    /// Takes the whole text an `<Editor>` reported as the minimal change.
    pub fn sync_editor(&mut self, value: String) -> DocState {
        self.inner.sync_editor(value);
        self.state()
    }

    /// Sets the primary selection without editing text.
    pub fn set_selection(&mut self, selection: SelectionState) -> DocState {
        self.inner.set_selection(selection);
        self.state()
    }

    /// Undoes one step; `null` when there is nothing to undo.
    pub fn undo(&mut self) -> Option<DocState> {
        self.others.clear();
        self.inner.undo()?;
        Some(self.state())
    }

    /// Redoes one step; `null` when there is nothing to redo.
    pub fn redo(&mut self) -> Option<DocState> {
        self.others.clear();
        self.inner.redo()?;
        Some(self.state())
    }

    /// Marks the current revision saved, so the document is clean.
    pub fn mark_saved(&mut self) -> DocState {
        self.inner.mark_saved();
        self.state()
    }

    /// Feeds one or more keys, written in `winc-vim`'s notation (`"ciw"`,
    /// `"<Esc>"`, `"<C-r>"`), through Vim's state machine.
    pub fn vim_key(&mut self, keys: String) -> DocState {
        let parsed = notation::parse(&keys);
        if parsed.is_empty() {
            return self.state();
        }
        self.last_message.clear();
        for key in parsed {
            self.press_key(key);
        }
        self.state()
    }

    /// Takes a whole text change an `<Editor>` reported in insert mode (typed
    /// text or a committed input method) and applies it to the document as
    /// `Input::Text`.
    pub fn sync_typing(&mut self, value: String) -> DocState {
        let old = self.inner.text();
        if old == value {
            return self.state();
        }
        if self.vim.mode() != Mode::Insert {
            return self.state();
        }
        let old_chars: Vec<char> = old.chars().collect();
        let new_chars: Vec<char> = value.chars().collect();
        let mut prefix = 0;
        while prefix < old_chars.len()
            && prefix < new_chars.len()
            && old_chars[prefix] == new_chars[prefix]
        {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < old_chars.len() - prefix
            && suffix < new_chars.len() - prefix
            && old_chars[old_chars.len() - 1 - suffix] == new_chars[new_chars.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let removed_len = old_chars.len() - prefix - suffix;
        let inserted: String = new_chars[prefix..new_chars.len() - suffix]
            .iter()
            .collect();
        if inserted.is_empty() {
            self.inner.sync_editor(value);
            return self.state();
        }
        self.inner.selection = Selection::new(prefix, prefix + removed_len);
        self.insert_typed(inserted);
        self.state()
    }

    /// Sets the folded line range the host reports to Vim.
    pub fn vim_fold(&mut self, start: u32, end: u32) -> DocState {
        let lines = self.inner.text.line_count();
        let first = (start as usize).min(lines.saturating_sub(1));
        let last = (end as usize).min(lines.saturating_sub(1)).max(first);
        self.folds = vec![(first, last)];
        self.state()
    }

    /// Clears all folded ranges.
    pub fn vim_unfold(&mut self) -> DocState {
        self.folds.clear();
        self.state()
    }
}

/// What the nshm exports to TSX.
#[native_module("doc-core-native")]
fn native(registry: &mut Registry) {
    registry.class::<Doc>();
}
