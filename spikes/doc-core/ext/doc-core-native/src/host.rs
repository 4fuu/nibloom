//! The minimum of Winc's `DocHost` that this spike needs: `winc-vim`'s
//! synchronous [`Host`] implemented on the Rust-owned document.

use std::ops::Range;

use ropey::Rope;
use winc_core::edit;
use winc_core::{Change, EditKind, Lines, Selection, Transaction, movement};
use winc_vim::{
    AppCommand, Fold, Host, HostOption, Indentation, Input, Key, Message, Query, Scroll,
};

use crate::Doc;

impl Host for Doc {
    type Text = Rope;

    fn text(&self) -> &Rope {
        &self.inner.text
    }

    fn selection(&self) -> Selection {
        self.inner.selection
    }

    fn set_selection(&mut self, selection: Selection) {
        self.inner.selection = selection;
    }

    fn selections(&self) -> Vec<Selection> {
        let mut all = self.others.clone();
        all.push(self.inner.selection);
        all.sort_by_key(|s| s.from());
        all
    }

    fn set_selections(&mut self, mut selections: Vec<Selection>, primary: usize) {
        if primary < selections.len() {
            self.inner.selection = selections.remove(primary);
            selections.retain(|other| *other != self.inner.selection);
            selections.dedup();
            self.others = selections;
        }
    }

    fn apply(&mut self, changes: Vec<Change>, before: usize, after: usize) -> bool {
        self.others.clear();
        let applied = self.inner.apply_vim_changes(changes, before, after);
        if !applied {
            self.message(Message::TooLarge);
        }
        applied
    }

    fn input(&mut self, input: &Input) {
        self.input_at_selections(input);
    }

    fn open_line(&mut self, at: usize) {
        self.others.clear();
        let at = at.min(self.inner.text.len_chars());
        let change = Change {
            start: at,
            removed: String::new(),
            inserted: self.line_ending().to_owned(),
        };
        change.apply(&mut self.inner.text);
        let before = self.inner.selection;
        let after = Selection::point(at + 1);
        self.inner
            .commit_with_selections(vec![change], before, after, EditKind::Other);
    }

    fn undo(&mut self) -> bool {
        self.others.clear();
        self.inner.undo().is_some()
    }

    fn redo(&mut self) -> bool {
        self.others.clear();
        self.inner.redo().is_some()
    }

    fn redo_origin(&self) -> Option<usize> {
        self.inner.history.redo_origin().map(|s| s.head)
    }

    fn begin_group(&mut self) {
        self.inner.history.begin_group();
    }

    fn end_group(&mut self) {
        self.inner.history.end_group();
    }

    fn read_only(&self) -> bool {
        false
    }

    fn tab_width(&self) -> usize {
        4
    }

    fn indentation(&self) -> Indentation {
        Indentation {
            width: 4,
            tabs: false,
        }
    }

    fn line_ending(&self) -> &str {
        "\n"
    }

    fn visible_lines(&self) -> Range<usize> {
        0..self.inner.text.line_count().max(1)
    }

    fn fold(&self, line: usize) -> Option<(usize, usize)> {
        self.folds
            .iter()
            .copied()
            .filter(|(first, last)| (*first..=*last).contains(&line))
            .min_by_key(|(first, _)| *first)
    }

    fn has_folds(&self) -> bool {
        !self.folds.is_empty()
    }

    fn fold_at(&mut self, _line: usize, _fold: Fold) -> bool {
        false
    }

    fn fold_edge(&mut self, line: usize, forward: bool) -> Option<usize> {
        if forward {
            self.folds
                .iter()
                .map(|fold| fold.0)
                .filter(|first| *first > line)
                .min()
        } else {
            self.folds
                .iter()
                .map(|fold| fold.1)
                .filter(|last| *last < line)
                .max()
        }
    }

    fn clipboard(&mut self) -> Option<String> {
        self.clipboard.clone()
    }

    fn set_clipboard(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
    }

    fn message(&mut self, message: Message) {
        self.last_message = format!("{message:?}");
        self.messages.push(message);
    }

    fn mark(&self, name: char) -> Option<usize> {
        self.marks.get(&name).copied()
    }

    fn set_mark(&mut self, name: char, pos: usize) {
        self.marks.insert(name, pos);
    }

    fn changes(&self) -> Vec<usize> {
        self.changes.clone()
    }

    fn record_change(&mut self, pos: usize) {
        let line = self.inner.text.line_of(pos.min(self.inner.text.len_chars()));
        match self.changes.last_mut() {
            Some(last)
                if self.inner.text.line_of((*last).min(self.inner.text.len_chars())) == line =>
            {
                *last = pos;
            }
            _ => self.changes.push(pos),
        }
    }

    fn record_jump(&mut self, pos: usize) {
        self.jumps.push(pos);
        self.jump_index = self.jumps.len();
    }

    fn track(&mut self, positions: Vec<usize>) {
        self.tracked = positions;
    }

    fn next_tracked(&mut self) -> Option<usize> {
        (!self.tracked.is_empty()).then(|| self.tracked.remove(0))
    }

    fn option(&self, option: HostOption) -> Option<usize> {
        let stored = self.options.iter().find(|(name, _)| *name == option);
        Some(stored.map_or_else(
            || match option {
                HostOption::TabStop | HostOption::ShiftWidth => 4,
                HostOption::ExpandTab => 1,
                _ => 0,
            },
            |(_, value)| *value,
        ))
    }

    fn set_option(&mut self, option: HostOption, value: usize) -> bool {
        self.options.retain(|(name, _)| *name != option);
        self.options.push((option, value));
        true
    }

    fn scroll(&mut self, _scroll: Scroll) -> bool {
        false
    }

    fn app(&mut self, _command: AppCommand) -> bool {
        false
    }

    fn find(&mut self, _query: &Query, _from: usize, _forward: bool) -> Option<(usize, usize)> {
        None
    }

    fn find_groups(
        &mut self,
        _query: &Query,
        _from: usize,
    ) -> Option<Vec<Option<(usize, usize)>>> {
        None
    }
}

impl Doc {
    /// Applies an insert-mode input at every selection, as Winc-vim's test
    /// host does: each selection in turn from the back of the text, one
    /// history transaction.
    fn input_at_selections(&mut self, input: &Input) {
        let mut all = self.others.clone();
        all.push(self.inner.selection);
        all.sort_by_key(|s| s.from());
        let primary = all
            .iter()
            .position(|s| *s == self.inner.selection)
            .unwrap_or(all.len().saturating_sub(1));
        let before_primary = self.inner.selection;
        let mut rope = self.inner.text.clone();
        let mut changes = Vec::new();
        let mut kind = EditKind::Other;
        for index in (0..all.len()).rev() {
            let selection = all[index];
            let Some(transaction) = input_transaction(&rope, selection, input, self.indentation())
            else {
                continue;
            };
            for (other, selection) in all.iter_mut().enumerate() {
                if other != index {
                    *selection = edit::shift_selection(*selection, &transaction.changes);
                }
            }
            transaction.apply(&mut rope);
            kind = transaction.kind;
            changes.extend(transaction.changes.iter().cloned());
            all[index] = transaction.after;
        }
        if changes.is_empty() {
            return;
        }
        let after = all.remove(primary);
        self.inner.text = rope;
        self.inner
            .commit_with_selections(changes, before_primary, after, kind);
        self.others = all;
    }

    /// Runs one key through Vim's state machine; an unhandled insert-mode key
    /// becomes the input the host applies and records for `.`.
    pub(crate) fn press_key(&mut self, key: Key) {
        let mut vim = std::mem::take(&mut self.vim);
        let mut shared = std::mem::take(&mut self.shared);
        if vim.prompt().is_some() {
            vim.prompt_key(&mut shared, self, key);
        } else if !vim.key(&mut shared, self, key) && vim.mode() == winc_vim::Mode::Insert {
            let input = match key.code() {
                winc_vim::Code::Char(c) if key.as_char().is_some() => Some(Input::Text(c.to_string())),
                winc_vim::Code::Named(winc_vim::Named::Enter) => Some(Input::Newline),
                winc_vim::Code::Named(winc_vim::Named::Tab) => Some(Input::Text("\t".to_owned())),
                winc_vim::Code::Named(winc_vim::Named::Backspace) => {
                    Some(Input::Backspace { word: false })
                }
                winc_vim::Code::Named(winc_vim::Named::Delete) => {
                    Some(Input::Delete { word: false })
                }
                _ => None,
            };
            if let Some(input) = input {
                if vim.is_replace() {
                    if let Input::Text(text) = &input {
                        vim.overtype(self, text);
                    }
                } else {
                    <Self as Host>::input(self, &input);
                    vim.typed(input);
                }
            }
        }
        self.vim = vim;
        self.shared = shared;
    }

    /// Typed text committed by the editor's native input (including input
    /// methods) during insert mode. Applies it as `Input::Text` at the
    /// document's selection and records it for `.` repeat.
    pub(crate) fn insert_typed(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        let input = Input::Text(text);
        <Self as Host>::input(self, &input);
        self.vim.typed(input);
    }
}

fn input_transaction(
    rope: &Rope,
    selection: Selection,
    input: &Input,
    indentation: Indentation,
) -> Option<Transaction> {
    let head = selection.head.min(rope.len_chars());
    let delete = |from: usize, to: usize| -> Option<Transaction> {
        let last = rope.len_chars();
        let from = from.min(last);
        let to = to.min(last);
        if from >= to {
            return None;
        }
        Some(edit::replace_selection(
            rope,
            Selection::new(from, to),
            "",
            EditKind::Other,
        ))
    };
    let reindent = |grow: bool| {
        let line = rope.line_of(head);
        let start = rope.line_start(line);
        let content = rope.line_content(line).slice().to_string();
        let blanks = content
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count();
        let mut cells = 0usize;
        for c in content.chars().take(blanks) {
            cells += if c == '\t' { 8 - cells % 8 } else { 1 };
        }
        let width = indentation.width.max(1);
        let cells = if grow {
            (cells / width + 1) * width
        } else {
            (cells.saturating_sub(1)) / width * width
        };
        let new = if indentation.tabs {
            format!("{}{}", "\t".repeat(cells / 8), " ".repeat(cells % 8))
        } else {
            " ".repeat(cells)
        };
        let after = head + new.chars().count() - blanks.min(head - start);
        let change = Change {
            start,
            removed: content.chars().take(blanks).collect(),
            inserted: new,
        };
        Some(Transaction::new(
            vec![change],
            Selection::point(head),
            Selection::point(after.max(start)),
            EditKind::Other,
        ))
    };
    match input {
        Input::Text(text) | Input::Paste(text) => Some(edit::replace_selection(
            rope,
            selection,
            text,
            EditKind::Typing,
        )),
        Input::Newline => Some(edit::replace_selection(rope, selection, "\n", EditKind::Other)),
        Input::Indent => Some(edit::replace_selection(rope, selection, "\t", EditKind::Other)),
        Input::Backspace { word: false } => delete(movement::prev_grapheme(rope, head), head),
        Input::Backspace { word: true } => delete(movement::prev_word(rope, head), head),
        Input::Delete { word: false } => delete(head, movement::next_grapheme(rope, head)),
        Input::Delete { word: true } => delete(head, movement::next_word(rope, head)),
        Input::DeleteToLineStart => delete(rope.line_start(rope.line_of(head)), head),
        Input::IndentLine => reindent(true),
        Input::Outdent => reindent(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INITIAL: &str = "alpha beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";

    fn caret(doc: &Doc) -> (u32, u32) {
        let state = doc.snapshot();
        (state.selection.head.line, state.selection.head.column)
    }

    /// Simulates typing into the editor's native input in insert mode: its
    /// whole value arrives at `sync_typing`, one character at a time.
    fn type_text(doc: &mut Doc, text: &str) {
        for ch in text.chars() {
            let at = doc.inner.selection.head;
            let mut chars: Vec<char> = doc.text().chars().collect();
            chars.insert(at.min(chars.len()), ch);
            let value: String = chars.into_iter().collect();
            doc.sync_typing(value);
        }
    }

    #[test]
    fn normal_mode_keys_never_insert_characters() {
        let mut doc = Doc::new(INITIAL.to_owned());
        // Motions and commands made of printable letters and punctuation.
        doc.vim_key("w b e j k 0 $ gg".to_owned());
        assert_eq!(doc.text(), INITIAL);
        assert_eq!(doc.snapshot().mode, "normal");

        // Entering insert with `i` inserts nothing by itself.
        doc.vim_key("i".to_owned());
        assert_eq!(doc.snapshot().mode, "insert");
        assert_eq!(doc.text(), INITIAL);

        // In insert mode typed text does go in (through the editor's value).
        type_text(&mut doc, "XY");
        assert_eq!(doc.text(), format!("XY{INITIAL}"));
        doc.vim_key("<Esc>".to_owned());
        assert_eq!(doc.snapshot().mode, "normal");
    }

    #[test]
    fn ciw_type_escape_dot_undo_redo_block_edit_and_fold_motion() {
        let mut doc = Doc::new(INITIAL.to_owned());

        // `ciw`: change inner word, entering insert mode with "alpha" removed.
        doc.vim_key("ciw".to_owned());
        assert_eq!(doc.snapshot().mode, "insert");
        assert_eq!(
            doc.text(),
            " beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n"
        );
        type_text(&mut doc, "first");
        doc.vim_key("<Esc>".to_owned());
        assert_eq!(doc.snapshot().mode, "normal");
        let after_change =
            "first beta gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
        assert_eq!(doc.text(), after_change);

        // `.` repeats the change on "beta".
        doc.vim_key("w.".to_owned());
        let after_dot =
            "first first gamma\none two three\nfoo bar baz\nline four\nline five\nline six\n";
        assert_eq!(doc.text(), after_dot);
        assert_eq!(doc.snapshot().mode, "normal");

        // `u` undoes the dot change, `<C-r>` redoes it.
        doc.vim_key("u".to_owned());
        assert_eq!(doc.text(), after_change);
        doc.vim_key("<C-r>".to_owned());
        assert_eq!(doc.text(), after_dot);
        assert!(doc.dirty());

        // A visual-block delete over lines 1..2, columns 0..2.
        doc.vim_key("ggj<C-v>j2lx".to_owned());
        let after_block =
            "first first gamma\n two three\n bar baz\nline four\nline five\nline six\n";
        assert_eq!(doc.text(), after_block);
        assert_eq!(doc.snapshot().mode, "normal");

        // Motions over a folded region: lines 3..4 folded, `j` from line 3
        // goes to line 5.
        doc.vim_fold(3, 4);
        doc.vim_key("gg2j".to_owned());
        assert_eq!(caret(&doc), (2, 0));
        doc.vim_key("j".to_owned());
        assert_eq!(caret(&doc), (3, 0));
        doc.vim_key("j".to_owned());
        assert_eq!(caret(&doc), (5, 0));
        assert_eq!(
            doc.snapshot().folded,
            vec![crate::document::FoldState { start: 3, end: 4 }]
        );
    }
}
