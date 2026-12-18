//! The document: text, one undo history, revision, dirty state and the
//! primary selection. One instance per open buffer; views are projections.

use nsh_core::prelude::*;
use ropey::Rope;
use winc_core::edit::shift_selection;
use winc_core::{Change, EditKind, History, Lines, Selection, Transaction};

use crate::position::{char_to_position, position_to_char, Position};

/// One range replacement from the app or a language server.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct TextEdit {
    /// The range of the document (as of `baseRevision`) to replace.
    pub range: TextRange,
    /// The replacement text.
    pub text: String,
}

/// A half-open range of NSH/LSP positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
pub struct TextRange {
    /// Start of the range (inclusive).
    pub start: Position,
    /// End of the range (exclusive).
    pub end: Position,
}

/// A selection in NSH/LSP positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
pub struct SelectionState {
    /// The selection's anchor end.
    pub anchor: Position,
    /// The selection's caret (head) end.
    pub head: Position,
}

/// A folded range of lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
pub struct FoldState {
    /// First folded line, zero-based.
    pub start: u32,
    /// Last folded line, zero-based and inclusive.
    pub end: u32,
}

/// A snapshot of the document after an operation.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DocState {
    /// The text.
    pub text: String,
    /// The monotonically increasing revision.
    pub revision: u32,
    /// Whether the text differs from the last saved revision.
    pub dirty: bool,
    /// The primary selection.
    pub selection: SelectionState,
    /// Every selection, the primary last (for the Editor view).
    pub selections: Vec<SelectionState>,
    /// The Vim mode: `normal`, `visual`, `visualLine`, `visualBlock`, `insert`.
    pub mode: String,
    /// The pending keys of an unfinished Vim command.
    pub pending: String,
    /// The folded line ranges.
    pub folded: Vec<FoldState>,
    /// The last message the host showed.
    pub message: String,
}

impl DocState {
    fn of(doc: &Document) -> Self {
        DocState {
            text: doc.text.to_string(),
            revision: doc.revision.min(u32::MAX as u64) as u32,
            dirty: doc.history.is_dirty(),
            selection: SelectionState {
                anchor: char_to_position(&doc.text, doc.selection.anchor),
                head: char_to_position(&doc.text, doc.selection.head),
            },
            selections: Vec::new(),
            mode: "normal".to_owned(),
            pending: String::new(),
            folded: Vec::new(),
            message: String::new(),
        }
    }
}

/// One open document, owned in Rust.
pub struct Document {
    /// The text.
    pub(crate) text: Rope,
    /// The undo and redo history.
    pub(crate) history: History,
    /// The revision: changes on every text change.
    pub(crate) revision: u64,
    /// The primary selection, in Winc scalar offsets.
    pub(crate) selection: Selection,
}

impl Document {
    /// A document with `text`, revision 0 and no history.
    pub fn new(text: &str) -> Self {
        Document {
            text: Rope::from_str(text),
            history: History::default(),
            revision: 0,
            selection: Selection::point(0),
        }
    }

    /// The current snapshot.
    pub fn state(&self) -> DocState {
        DocState::of(self)
    }

    /// The text.
    pub fn text(&self) -> String {
        self.text.to_string()
    }

    /// The revision.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the text has unsaved changes.
    pub fn dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// Sets the primary selection without editing text.
    pub fn set_selection(&mut self, anchor: SelectionState) -> DocState {
        let len = self.text.len_chars();
        self.selection = Selection::new(
            position_to_char(&self.text, anchor.anchor),
            position_to_char(&self.text, anchor.head),
        )
        .clamped(len);
        self.state()
    }

    /// Applies an edit batch against `base_revision`. A stale base revision
    /// rejects the whole batch and changes nothing.
    pub fn apply_edits(
        &mut self,
        base_revision: u32,
        edits: Vec<TextEdit>,
    ) -> Result<DocState, String> {
        if base_revision as u64 != self.revision {
            return Err(format!(
                "stale revision: batch is based on {}, document is at {}",
                base_revision, self.revision
            ));
        }
        if edits.is_empty() {
            return Ok(self.state());
        }
        // Convert every range against the base text first, so a bad range
        // rejects the batch before anything is applied.
        let mut ranges = Vec::with_capacity(edits.len());
        let len = self.text.len_chars();
        for edit in &edits {
            let start = position_to_char(&self.text, edit.range.start);
            let end = position_to_char(&self.text, edit.range.end);
            if start > end || end > len {
                return Err(format!("invalid range: {start}..{end}"));
            }
            ranges.push((start, end, edit.text.clone()));
        }
        ranges.sort_by_key(|(start, end, _)| (*start, *end));
        for pair in ranges.windows(2) {
            if pair[1].0 < pair[0].1 {
                return Err("overlapping edits in one batch".to_owned());
            }
        }
        let mut changes = Vec::with_capacity(ranges.len());
        let mut delta: isize = 0;
        let base = self.text.clone();
        for (base_start, base_end, inserted) in ranges {
            let removed = base.substring(base_start, base_end);
            let start = base_start.saturating_add_signed(delta);
            let change = Change {
                start,
                removed,
                inserted,
            };
            let inserted_len = change.inserted.chars().count();
            let removed_len = change.removed.chars().count();
            change.apply(&mut self.text);
            delta += inserted_len as isize - removed_len as isize;
            changes.push(change);
        }
        if changes.is_empty() {
            return Ok(self.state());
        }
        self.commit(changes, EditKind::Other);
        Ok(self.state())
    }

    /// Replaces the whole text as one formatter step, against `base_revision`.
    pub fn replace_all(&mut self, base_revision: u32, text: String) -> Result<DocState, String> {
        if base_revision as u64 != self.revision {
            return Err(format!(
                "stale revision: batch is based on {}, document is at {}",
                base_revision, self.revision
            ));
        }
        if text == self.text.to_string() {
            return Ok(self.state());
        }
        let old = self.text.to_string();
        let change = Change {
            start: 0,
            removed: old,
            inserted: text,
        };
        change.apply(&mut self.text);
        let changes = vec![change];
        self.commit(changes, EditKind::Other);
        Ok(self.state())
    }

    /// Replaces the document with the whole text an `<Editor>` reported; the
    /// minimal single change between the two is one undo step.
    pub fn sync_editor(&mut self, value: String) -> DocState {
        let old = self.text.to_string();
        if old == value {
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
        let removed: String = old_chars[prefix..old_chars.len() - suffix].iter().collect();
        let inserted: String = new_chars[prefix..new_chars.len() - suffix].iter().collect();
        let change = Change {
            start: prefix,
            removed,
            inserted,
        };
        change.apply(&mut self.text);
        self.commit(vec![change], EditKind::Other);
        self.state()
    }

    /// Undoes one undo step; `None` when there is nothing to undo.
    pub fn undo(&mut self) -> Option<DocState> {
        let restored = self.history.undo(&mut self.text)?;
        let len = self.text.len_chars();
        self.selection = restored.selection.clamped(len);
        self.revision += 1;
        Some(self.state())
    }

    /// Redoes one undo step; `None` when there is nothing to redo.
    pub fn redo(&mut self) -> Option<DocState> {
        let restored = self.history.redo(&mut self.text)?;
        let len = self.text.len_chars();
        self.selection = restored.selection.clamped(len);
        self.revision += 1;
        Some(self.state())
    }

    /// Marks the current revision as saved.
    pub fn mark_saved(&mut self) -> DocState {
        self.history.mark_saved();
        self.state()
    }

    /// Records `changes` already applied to `self.text` and bumps the revision.
    pub(crate) fn commit(&mut self, changes: Vec<Change>, kind: EditKind) {
        let before = self.selection;
        let after = shift_selection(before, &changes).clamped(self.text.len_chars());
        self.selection = after;
        self.history
            .push(Transaction::new(changes, before, after, kind));
        self.revision += 1;
    }

    /// Records changes already applied to `self.text` with explicit before and
    /// after selections, and bumps the revision.
    pub(crate) fn commit_with_selections(
        &mut self,
        changes: Vec<Change>,
        before: Selection,
        after: Selection,
        kind: EditKind,
    ) {
        let len = self.text.len_chars();
        self.selection = after.clamped(len);
        self.history.push(Transaction::new(
            changes,
            before,
            self.selection,
            kind,
        ));
        self.revision += 1;
    }

    /// Applies Winc-vim's `Host::apply` changes: ordered from the back of the
    /// text to the front, with starts in the text before the batch. Records
    /// one history transaction. Returns false if a change does not fit.
    pub(crate) fn apply_vim_changes(
        &mut self,
        mut changes: Vec<Change>,
        before: usize,
        after: usize,
    ) -> bool {
        if changes.is_empty() {
            return true;
        }
        // Winc-vim gives changes right-to-left; transactions store edits in
        // application order (left-to-right) with starts adjusted for earlier
        // insertions in the same batch.
        changes.sort_by_key(|change| change.start);
        let mut ordered = Vec::with_capacity(changes.len());
        let mut delta: isize = 0;
        for change in changes {
            let start = change.start.saturating_add_signed(delta);
            let inserted_len = change.inserted.chars().count();
            let removed_len = change.removed.chars().count();
            if start + removed_len > self.text.len_chars() {
                return false;
            }
            let next = Change {
                start,
                removed: change.removed,
                inserted: change.inserted,
            };
            next.apply(&mut self.text);
            delta += inserted_len as isize - removed_len as isize;
            ordered.push(next);
        }
        let len = self.text.len_chars();
        let before = Selection::point(before);
        let after = Selection::point(after).clamped(len);
        self.selection = after;
        self.history
            .push(Transaction::new(ordered, before, after, EditKind::Other));
        self.revision += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: u32, column: u32) -> Position {
        Position { line, column }
    }

    fn state_texts(doc: &Document) -> (String, u32, bool) {
        let s = doc.state();
        (s.text, s.revision, s.dirty)
    }

    #[test]
    fn history_is_linear_and_dirty_follows_the_base_revision() {
        let mut doc = Document::new("alpha\nbeta\n");
        assert_eq!(state_texts(&doc), ("alpha\nbeta\n".into(), 0, false));
        let r = doc.revision;
        doc.apply_edits(
            r as u32,
            vec![TextEdit {
                range: TextRange {
                    start: pos(0, 0),
                    end: pos(0, 5),
                },
                text: "ALPHA".into(),
            }],
        )
        .unwrap();
        assert_eq!(state_texts(&doc), ("ALPHA\nbeta\n".into(), 1, true));
        let r = doc.revision;
        doc.replace_all(r as u32, "ALPHA\nBETA\n".into()).unwrap();
        assert_eq!(state_texts(&doc), ("ALPHA\nBETA\n".into(), 2, true));
        assert_eq!(doc.undo().unwrap().text, "ALPHA\nbeta\n");
        assert_eq!(doc.undo().unwrap().text, "alpha\nbeta\n");
        assert!(!doc.dirty());
        assert_eq!(doc.revision(), 4);
        assert_eq!(doc.redo().unwrap().text, "ALPHA\nbeta\n");
        assert!(doc.dirty());
        assert!(doc.redo().is_some());
        assert!(doc.redo().is_none());
    }

    #[test]
    fn stale_edit_batches_are_rejected_and_change_nothing() {
        let mut doc = Document::new("one\ntwo\n");
        let stale = doc.revision() as u32;
        let first = doc
            .apply_edits(
                stale,
                vec![TextEdit {
                    range: TextRange {
                        start: pos(0, 0),
                        end: pos(0, 3),
                    },
                    text: "ONE".into(),
                }],
            )
            .unwrap();
        assert_eq!(first.text, "ONE\ntwo\n");
        let err = doc
            .apply_edits(
                stale,
                vec![TextEdit {
                    range: TextRange {
                        start: pos(1, 0),
                        end: pos(1, 3),
                    },
                    text: "TWO".into(),
                }],
            )
            .unwrap_err();
        assert!(err.contains("stale revision"), "{err}");
        assert_eq!(doc.text(), "ONE\ntwo\n");
        assert_eq!(doc.revision(), 1);
    }

    #[test]
    fn multiple_edits_apply_against_the_base_text_in_one_step() {
        let mut doc = Document::new("a\nb\nc\n");
        let r = doc.revision() as u32;
        let state = doc
            .apply_edits(
                r,
                vec![
                    TextEdit {
                        range: TextRange {
                            start: pos(2, 0),
                            end: pos(2, 1),
                        },
                        text: "CC".into(),
                    },
                    TextEdit {
                        range: TextRange {
                            start: pos(0, 0),
                            end: pos(0, 1),
                        },
                        text: "AA".into(),
                    },
                ],
            )
            .unwrap();
        assert_eq!(state.text, "AA\nb\nCC\n");
        assert_eq!(state.revision, 1);
        assert_eq!(doc.undo().unwrap().text, "a\nb\nc\n");
    }

    #[test]
    fn editor_sync_is_one_undo_step_per_report() {
        let mut doc = Document::new("hello\nworld\n");
        let s = doc.sync_editor("Ahello\nworld\n".into());
        assert_eq!(s.text, "Ahello\nworld\n");
        assert_eq!(s.revision, 1);
        assert!(s.dirty);
        let s = doc.sync_editor("Ahello\nworld!\n".into());
        assert_eq!(s.text, "Ahello\nworld!\n");
        assert_eq!(s.revision, 2);
        assert_eq!(doc.undo().unwrap().text, "Ahello\nworld\n");
        assert_eq!(doc.undo().unwrap().text, "hello\nworld\n");
        assert!(!doc.dirty());
    }

    #[test]
    fn edits_on_crlf_and_astral_text_produce_exact_bytes() {
        let original = "a\r\n😀中e\u{0301}\r\nz";
        let mut doc = Document::new(original);
        let r = doc.revision() as u32;
        // Insert "X" at the end of line 1 (after 😀中é, column in UTF-16 is
        // 2 + 1 + 2 = 5), and replace the first 😀 (columns 0..2) with "Y".
        let state = doc
            .apply_edits(
                r,
                vec![
                    TextEdit {
                        range: TextRange {
                            start: pos(1, 5),
                            end: pos(1, 5),
                        },
                        text: "X".into(),
                    },
                    TextEdit {
                        range: TextRange {
                            start: pos(1, 0),
                            end: pos(1, 2),
                        },
                        text: "Y".into(),
                    },
                ],
            )
            .unwrap();
        assert_eq!(state.text, "a\r\nY中e\u{0301}X\r\nz");
        assert_eq!(state.text.as_bytes(), b"a\r\nY\xe4\xb8\xad\x65\xcc\x81X\r\nz");
    }
}
