//! A disk-backed document for the windowed mode.
//!
//! The whole file stays on disk: the original is read on demand through
//! its open file descriptor, line lookups go through byte checkpoints, and
//! edits live in an append-only added buffer plus a piece table. Undo and
//! redo are the document's (the Editor is only a view of a window of its
//! bytes).
//!
//! Text only crosses to TSX in `window` chunks: there is no whole-text
//! accessor. `js_bytes_returned` and `max_js_string_bytes` record what went
//! across.

use std::{
    fs::File,
    io::{self, BufWriter, Read, Write},
    time::Instant,
};

use nsh_core::prelude::*;

use crate::bench::SaveResult;

const CHECKPOINT_LINES: u64 = 64;
const CHECKPOINT_MIN_BYTES: u64 = 4 << 10;
const CHECKPOINT_BYTES: u64 = 64 << 10;
const IO_CHUNK: usize = 1 << 20;
const PROBE_CHUNK: usize = 64 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Checkpoint {
    line: u64,
    byte: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Original,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    source: Source,
    start: u64,
    len: u64,
    newlines: u64,
}

#[derive(Debug, Clone)]
struct Change {
    start: u64,
    removed: String,
    inserted: String,
}

/// A window of document lines handed to the Editor.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct WindowInfo {
    /// The window's bytes (complete lines; a trailing line break when more
    /// lines follow, so the last row of the Editor is the empty start of the
    /// next line).
    pub text: String,
    /// The document line the window starts at (from 0).
    pub start_line: u64,
    /// How many document lines the window covers.
    pub line_count: u64,
    /// The document byte offset the window starts at; an edit sent back
    /// must anchor here.
    pub start_byte: u64,
    /// The document's total lines.
    pub total_lines: u64,
    /// The document's total bytes.
    pub total_bytes: u64,
    /// The document revision the window was read at.
    pub revision: u64,
    /// Whether the document differs from its saved state.
    pub dirty: bool,
}

/// The document after an edit, undo or redo.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct EditResult {
    /// The new revision.
    pub revision: u64,
    /// Whether the document differs from its saved state.
    pub dirty: bool,
    /// The document's total lines.
    pub total_lines: u64,
    /// The document's total bytes.
    pub total_bytes: u64,
    /// The line the edit starts at.
    pub line: u64,
    /// Whether there is an edit to undo.
    pub can_undo: bool,
    /// Whether there is an edit to redo.
    pub can_redo: bool,
}

/// A document opened from a file: text, history, revision and dirty state.
#[class]
pub struct Document {
    path: String,
    file: File,
    original_len: u64,
    original_newlines: u64,
    checkpoints: Vec<Checkpoint>,
    pieces: Vec<Piece>,
    added: String,
    piece_bytes: Vec<u64>,
    piece_newlines: Vec<u64>,
    revision: u64,
    saved_revision: u64,
    undo: Vec<Change>,
    redo: Vec<Change>,
    js_bytes_returned: u64,
    max_js_string_bytes: u64,
}

#[class]
impl Document {
    /// Opens `path`: scans the file once in chunks to build line
    /// checkpoints, then keeps only the descriptor, the checkpoints and the
    /// (initially empty) added buffer.
    pub fn open(path: String) -> Result<Document, String> {
        Self::open_impl(&path).map_err(|e| format!("{path}: {e}"))
    }

    /// Reads lines `start_line .. start_line + line_count` (clamped) as
    /// complete lines: a trailing line break is included when more lines
    /// follow. The only method that returns document text to JS.
    pub fn window(&mut self, start_line: u64, line_count: u64) -> Result<WindowInfo, String> {
        self.window_impl(start_line, line_count)
    }

    /// Applies the difference between `old_text` and `new_text` at the
    /// window anchored at `window_start_byte`, only when `base_revision`
    /// is the document's current revision. The diff is computed on
    /// character boundaries in Rust; positions inside the window map to
    /// document byte offsets by the anchor.
    pub fn apply_window_text(
        &mut self,
        base_revision: u64,
        window_start_byte: u64,
        old_text: String,
        new_text: String,
    ) -> Result<EditResult, String> {
        self.apply_window_text_impl(base_revision, window_start_byte, old_text, new_text)
    }

    /// Undoes the last edit; `null` when there is nothing to undo.
    pub fn undo(&mut self) -> Result<Option<EditResult>, String> {
        self.undo_impl()
    }

    /// Redoes the last undone edit; `null` when there is nothing to redo.
    pub fn redo(&mut self) -> Result<Option<EditResult>, String> {
        self.redo_impl()
    }

    /// Streams all pieces to a temporary file beside `path` and renames it
    /// into place. Never materializes the text in memory or in JS.
    pub fn save_to(&mut self, path: String) -> Result<SaveResult, String> {
        self.save_to_impl(&path)
    }

    /// The document's total lines.
    #[getter]
    pub fn total_lines(&self) -> u64 {
        self.line_count()
    }

    /// The document's total bytes.
    #[getter]
    pub fn total_bytes(&self) -> u64 {
        self.byte_len()
    }

    /// The current revision: increases on every text change.
    #[getter]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the document differs from its saved state.
    #[getter]
    pub fn dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Whether there is an edit to undo.
    #[getter]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an edit to redo.
    #[getter]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Total bytes of document text returned to JS by `window`.
    #[getter]
    pub fn js_bytes_returned(&self) -> u64 {
        self.js_bytes_returned
    }

    /// The largest string returned to JS in one `window` call.
    #[getter]
    pub fn max_js_string_bytes(&self) -> u64 {
        self.max_js_string_bytes
    }

    /// Bytes held in the added buffer (edits since opening).
    #[getter]
    pub fn added_bytes(&self) -> u64 {
        self.added.len() as u64
    }

    /// The document's path.
    #[getter]
    pub fn path(&self) -> String {
        self.path.clone()
    }
}

impl Document {
    fn open_impl(path: &str) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut reader = file.try_clone()?;
        let mut buf = vec![0u8; IO_CHUNK];
        let mut checkpoints = vec![Checkpoint { line: 0, byte: 0 }];
        let mut line = 0u64;
        let mut byte = 0u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            for i in memchr::memchr_iter(b'\n', &buf[..n]) {
                let next = byte + i as u64 + 1;
                line += 1;
                let last = *checkpoints.last().unwrap_or(&Checkpoint { line: 0, byte: 0 });
                if (line - last.line >= CHECKPOINT_LINES
                    && next - last.byte >= CHECKPOINT_MIN_BYTES)
                    || next - last.byte >= CHECKPOINT_BYTES
                {
                    checkpoints.push(Checkpoint { line, byte: next });
                }
            }
            byte += n as u64;
        }
        let pieces = if len > 0 {
            vec![Piece {
                source: Source::Original,
                start: 0,
                len,
                newlines: line,
            }]
        } else {
            Vec::new()
        };
        let mut doc = Document {
            path: path.to_owned(),
            file,
            original_len: len,
            original_newlines: line,
            checkpoints,
            pieces,
            added: String::new(),
            piece_bytes: Vec::new(),
            piece_newlines: Vec::new(),
            revision: 0,
            saved_revision: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            js_bytes_returned: 0,
            max_js_string_bytes: 0,
        };
        doc.rebuild_prefix();
        Ok(doc)
    }

    fn rebuild_prefix(&mut self) {
        self.piece_bytes.clear();
        self.piece_newlines.clear();
        self.piece_bytes.push(0);
        self.piece_newlines.push(0);
        let (mut bytes, mut newlines) = (0u64, 0u64);
        for piece in &self.pieces {
            bytes += piece.len;
            newlines += piece.newlines;
            self.piece_bytes.push(bytes);
            self.piece_newlines.push(newlines);
        }
    }

    fn byte_len(&self) -> u64 {
        *self.piece_bytes.last().unwrap_or(&0)
    }

    fn total_newlines(&self) -> u64 {
        *self.piece_newlines.last().unwrap_or(&0)
    }

    fn line_count(&self) -> u64 {
        self.total_newlines() + 1
    }

    fn read_original_chunk(&self, at: u64, buf: &mut [u8]) -> io::Result<usize> {
        read_file_at(&self.file, at, buf)
    }

    fn read_original_exact(&self, at: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut out = vec![0u8; len];
        let mut done = 0usize;
        while done < len {
            let n = self.read_original_chunk(at + done as u64, &mut out[done..])?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "original file ended early",
                ));
            }
            done += n;
        }
        Ok(out)
    }

    fn original_newlines_before(&self, byte: u64) -> io::Result<u64> {
        let byte = byte.min(self.original_len);
        if byte == 0 {
            return Ok(0);
        }
        let idx = self
            .checkpoints
            .partition_point(|c| c.byte <= byte)
            .saturating_sub(1);
        let cp = self.checkpoints[idx];
        let mut newlines = cp.line;
        let mut at = cp.byte;
        let mut buf = vec![0u8; PROBE_CHUNK];
        while at < byte {
            let want = (byte - at).min(buf.len() as u64) as usize;
            let n = self.read_original_chunk(at, &mut buf[..want])?;
            if n == 0 {
                break;
            }
            newlines += memchr::memchr_iter(b'\n', &buf[..n]).count() as u64;
            at += n as u64;
        }
        Ok(newlines)
    }

    fn original_line_start(&self, line: u64) -> io::Result<u64> {
        if line == 0 {
            return Ok(0);
        }
        if line > self.original_newlines {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("original line {line} is past the end"),
            ));
        }
        let idx = self
            .checkpoints
            .partition_point(|c| c.line <= line)
            .saturating_sub(1);
        let cp = self.checkpoints[idx];
        if cp.line == line {
            return Ok(cp.byte);
        }
        let mut at = cp.byte;
        let mut current = cp.line;
        let mut buf = vec![0u8; PROBE_CHUNK];
        while at < self.original_len {
            let n = self.read_original_chunk(at, &mut buf)?;
            if n == 0 {
                break;
            }
            for i in memchr::memchr_iter(b'\n', &buf[..n]) {
                current += 1;
                let next = at + i as u64 + 1;
                if current == line {
                    return Ok(next);
                }
            }
            at += n as u64;
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("original line {line} not found"),
        ))
    }

    /// Byte offset in the document where `line` starts.
    fn doc_line_start(&self, line: u64) -> io::Result<u64> {
        if line == 0 {
            return Ok(0);
        }
        let total_newlines = self.total_newlines();
        if line > total_newlines {
            return Ok(self.byte_len());
        }
        let target_nl = line - 1;
        let i = self
            .piece_newlines
            .partition_point(|&n| n <= target_nl)
            .saturating_sub(1);
        let piece = &self.pieces[i];
        let k = target_nl - self.piece_newlines[i];
        let offset = match piece.source {
            Source::Original => {
                let orig_before = self.original_newlines_before(piece.start)?;
                let after = self.original_line_start(orig_before + k + 1)?;
                if after < piece.start || after > piece.start + piece.len {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "line start outside piece",
                    ));
                }
                after - piece.start
            }
            Source::Added => {
                let bytes = &self.added.as_bytes()
                    [piece.start as usize..(piece.start + piece.len) as usize];
                let mut seen = 0u64;
                let mut found = None;
                for pos in memchr::memchr_iter(b'\n', bytes) {
                    if seen == k {
                        found = Some(pos as u64 + 1);
                        break;
                    }
                    seen += 1;
                }
                found.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "added line start not found")
                })?
            }
        };
        Ok(self.piece_bytes[i] + offset)
    }

    fn piece_prefix_newlines(&self, piece: &Piece, cut: u64) -> io::Result<u64> {
        if cut == 0 {
            return Ok(0);
        }
        match piece.source {
            Source::Original => {
                let start = self.original_newlines_before(piece.start)?;
                let end = self.original_newlines_before(piece.start + cut)?;
                Ok(end - start)
            }
            Source::Added => {
                let bytes = &self.added.as_bytes()
                    [piece.start as usize..(piece.start + cut) as usize];
                Ok(memchr::memchr_iter(b'\n', bytes).count() as u64)
            }
        }
    }

    fn split_piece(&self, piece: &Piece, cut: u64) -> io::Result<(Piece, Piece)> {
        let left_newlines = self.piece_prefix_newlines(piece, cut)?;
        let left = Piece {
            source: piece.source,
            start: piece.start,
            len: cut,
            newlines: left_newlines,
        };
        let right = Piece {
            source: piece.source,
            start: piece.start + cut,
            len: piece.len - cut,
            newlines: piece.newlines - left_newlines,
        };
        Ok((left, right))
    }

    fn read_doc_bytes(&self, start: u64, end: u64) -> io::Result<Vec<u8>> {
        let end = end.min(self.byte_len());
        let start = start.min(end);
        let mut out = Vec::with_capacity((end - start) as usize);
        for (i, piece) in self.pieces.iter().enumerate() {
            let pb = self.piece_bytes[i];
            let pe = self.piece_bytes[i + 1];
            if pe <= start || pb >= end {
                continue;
            }
            let from = start.max(pb) - pb;
            let to = end.min(pe) - pb;
            let len = (to - from) as usize;
            match piece.source {
                Source::Original => {
                    let mut bytes =
                        self.read_original_exact(piece.start + from, len)?;
                    out.append(&mut bytes);
                }
                Source::Added => {
                    let b = piece.start + from;
                    let e = piece.start + to;
                    out.extend_from_slice(
                        &self.added.as_bytes()[b as usize..e as usize],
                    );
                }
            }
        }
        Ok(out)
    }

    /// Applies a byte replacement to the piece table (no history or
    /// revision bookkeeping). The caller guarantees valid boundaries.
    fn apply_replace(&mut self, start: u64, end: u64, inserted: &str) -> io::Result<()> {
        let total = self.byte_len();
        if start > end || end > total {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("replace range {start}..{end} outside document of {total} bytes"),
            ));
        }
        let added_start = self.added.len() as u64;
        self.added.push_str(inserted);
        let inserted_piece = (!inserted.is_empty()).then(|| Piece {
            source: Source::Added,
            start: added_start,
            len: inserted.len() as u64,
            newlines: memchr::memchr_iter(b'\n', inserted.as_bytes()).count() as u64,
        });

        let mut out: Vec<Piece> = Vec::with_capacity(self.pieces.len() + 2);
        let mut pos = 0u64;
        let mut inserted_placed = false;
        for piece in &self.pieces {
            let p_start = pos;
            let p_end = pos + piece.len;
            pos = p_end;
            if p_end <= start {
                out.push(piece.clone());
                continue;
            }
            if p_start >= end {
                if !inserted_placed {
                    if let Some(ip) = &inserted_piece {
                        out.push(ip.clone());
                    }
                    inserted_placed = true;
                }
                out.push(piece.clone());
                continue;
            }
            if p_start < start {
                let (left, _) = self.split_piece(piece, start - p_start)?;
                if left.len > 0 {
                    out.push(left);
                }
            }
            if !inserted_placed {
                if let Some(ip) = &inserted_piece {
                    out.push(ip.clone());
                }
                inserted_placed = true;
            }
            if p_end > end {
                let (_, right) = self.split_piece(piece, end - p_start)?;
                if right.len > 0 {
                    out.push(right);
                }
            }
        }
        if !inserted_placed {
            if let Some(ip) = &inserted_piece {
                out.push(ip.clone());
            }
        }
        // Coalesce contiguous pieces of the same source (undo restores the
        // original single piece).
        let mut merged: Vec<Piece> = Vec::with_capacity(out.len());
        for piece in out {
            if piece.len == 0 {
                continue;
            }
            if let Some(last) = merged.last_mut()
                && last.source == piece.source
                && last.start + last.len == piece.start
            {
                last.len += piece.len;
                last.newlines += piece.newlines;
                continue;
            }
            merged.push(piece);
        }
        self.pieces = merged;
        self.rebuild_prefix();
        Ok(())
    }

    fn line_of_byte(&self, byte: u64) -> io::Result<u64> {
        if self.pieces.is_empty() || byte == 0 {
            return Ok(0);
        }
        let byte = byte.min(self.byte_len());
        let probe = byte.saturating_sub(1);
        let i = self
            .piece_bytes
            .partition_point(|&b| b <= probe)
            .saturating_sub(1);
        let piece = &self.pieces[i];
        let local = byte - self.piece_bytes[i];
        let prefix = self.piece_prefix_newlines(piece, local)?;
        Ok(self.piece_newlines[i] + prefix)
    }

    fn window_impl(&mut self, start_line: u64, line_count: u64) -> Result<WindowInfo, String> {
        if line_count == 0 {
            return Err("window lineCount must be at least 1".to_owned());
        }
        let total_lines = self.line_count();
        let start = start_line.min(total_lines - 1);
        let end_exclusive = (start + line_count).min(total_lines);
        let start_byte = self.doc_line_start(start).map_err(|e| e.to_string())?;
        let end_byte = if end_exclusive < total_lines {
            self.doc_line_start(end_exclusive)
                .map_err(|e| e.to_string())?
        } else {
            self.byte_len()
        };
        let bytes = self
            .read_doc_bytes(start_byte, end_byte)
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8(bytes).map_err(|e| format!("text is not UTF-8: {e}"))?;
        let len = text.len() as u64;
        self.js_bytes_returned += len;
        if len > self.max_js_string_bytes {
            self.max_js_string_bytes = len;
        }
        Ok(WindowInfo {
            text,
            start_line: start,
            line_count: end_exclusive - start,
            start_byte,
            total_lines,
            total_bytes: self.byte_len(),
            revision: self.revision,
            dirty: self.dirty(),
        })
    }

    fn edit_result(&self, line: u64) -> EditResult {
        EditResult {
            revision: self.revision,
            dirty: self.dirty(),
            total_lines: self.line_count(),
            total_bytes: self.byte_len(),
            line,
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
        }
    }

    fn apply_window_text_impl(
        &mut self,
        base_revision: u64,
        window_start_byte: u64,
        old_text: String,
        new_text: String,
    ) -> Result<EditResult, String> {
        if base_revision != self.revision {
            return Err(format!(
                "stale revision: batch base {base_revision}, document revision {}",
                self.revision
            ));
        }
        let old_len = old_text.len() as u64;
        let end = window_start_byte
            .checked_add(old_len)
            .ok_or_else(|| "window range overflow".to_owned())?;
        if end > self.byte_len() {
            return Err("window range is past the end of the document".to_owned());
        }
        let current = self
            .read_doc_bytes(window_start_byte, end)
            .map_err(|e| e.to_string())?;
        if current != old_text.as_bytes() {
            return Err("stale window: document bytes differ from oldText".to_owned());
        }
        if old_text == new_text {
            let line = self
                .line_of_byte(window_start_byte)
                .map_err(|e| e.to_string())?;
            return Ok(self.edit_result(line));
        }
        let (prefix, removed_len, inserted) = diff_text(&old_text, &new_text);
        let start = window_start_byte + prefix as u64;
        let finish = start + removed_len as u64;
        let removed =
            String::from_utf8(old_text.as_bytes()[prefix..prefix + removed_len].to_vec())
                .map_err(|e| e.to_string())?;
        self.apply_replace(start, finish, inserted)
            .map_err(|e| e.to_string())?;
        self.revision += 1;
        self.redo.clear();
        self.undo.push(Change {
            start,
            removed,
            inserted: inserted.to_owned(),
        });
        let line = self.line_of_byte(start).map_err(|e| e.to_string())?;
        Ok(self.edit_result(line))
    }

    fn undo_impl(&mut self) -> Result<Option<EditResult>, String> {
        let Some(change) = self.undo.pop() else {
            return Ok(None);
        };
        let current = self
            .read_doc_bytes(change.start, change.start + change.inserted.len() as u64)
            .map_err(|e| e.to_string())?;
        if current != change.inserted.as_bytes() {
            return Err("undo history does not match the document".to_owned());
        }
        self.apply_replace(change.start, change.start + change.inserted.len() as u64, &change.removed)
            .map_err(|e| e.to_string())?;
        self.revision += 1;
        let line = self.line_of_byte(change.start).map_err(|e| e.to_string())?;
        self.redo.push(change);
        Ok(Some(self.edit_result(line)))
    }

    fn redo_impl(&mut self) -> Result<Option<EditResult>, String> {
        let Some(change) = self.redo.pop() else {
            return Ok(None);
        };
        let current = self
            .read_doc_bytes(change.start, change.start + change.removed.len() as u64)
            .map_err(|e| e.to_string())?;
        if current != change.removed.as_bytes() {
            return Err("redo history does not match the document".to_owned());
        }
        self.apply_replace(change.start, change.start + change.removed.len() as u64, &change.inserted)
            .map_err(|e| e.to_string())?;
        self.revision += 1;
        let line = self.line_of_byte(change.start).map_err(|e| e.to_string())?;
        self.undo.push(change);
        Ok(Some(self.edit_result(line)))
    }

    fn save_to_impl(&mut self, path: &str) -> Result<SaveResult, String> {
        let started = Instant::now();
        let tmp = format!("{path}.tmp.{}", std::process::id());
        let file = File::create(&tmp).map_err(|e| format!("{tmp}: {e}"))?;
        let mut writer = BufWriter::with_capacity(IO_CHUNK, file);
        let mut buf = vec![0u8; IO_CHUNK];
        for piece in &self.pieces {
            match piece.source {
                Source::Original => {
                    let mut at = piece.start;
                    let end = piece.start + piece.len;
                    while at < end {
                        let want = (end - at).min(buf.len() as u64) as usize;
                        let n = self
                            .read_original_chunk(at, &mut buf[..want])
                            .map_err(|e| e.to_string())?;
                        if n == 0 {
                            return Err("original file ended early while saving".to_owned());
                        }
                        writer
                            .write_all(&buf[..n])
                            .map_err(|e| format!("{tmp}: {e}"))?;
                        at += n as u64;
                    }
                }
                Source::Added => {
                    let b = piece.start as usize;
                    let e = (piece.start + piece.len) as usize;
                    writer
                        .write_all(&self.added.as_bytes()[b..e])
                        .map_err(|e| format!("{tmp}: {e}"))?;
                }
            }
        }
        writer.flush().map_err(|e| format!("{tmp}: {e}"))?;
        drop(writer);
        std::fs::rename(&tmp, path).map_err(|e| format!("{path}: {e}"))?;
        let rust_write_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.saved_revision = self.revision;
        Ok(SaveResult {
            bytes: self.byte_len(),
            rust_write_ms,
        })
    }
}

/// Common prefix and suffix on character boundaries: the bytes
/// `old[prefix..prefix + removed]` became `inserted`.
fn diff_text<'a>(old: &str, new: &'a str) -> (usize, usize, &'a str) {
    let old_bytes = old.as_bytes();
    let new_bytes = new.as_bytes();
    let limit = old_bytes.len().min(new_bytes.len());
    let mut prefix = 0usize;
    while prefix < limit && old_bytes[prefix] == new_bytes[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!old.is_char_boundary(prefix) || !new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let max_suffix = limit - prefix;
    let mut suffix = 0usize;
    while suffix < max_suffix
        && old_bytes[old_bytes.len() - 1 - suffix] == new_bytes[new_bytes.len() - 1 - suffix]
    {
        suffix += 1;
    }
    while suffix > 0
        && (!old.is_char_boundary(old_bytes.len() - suffix)
            || !new.is_char_boundary(new_bytes.len() - suffix))
    {
        suffix -= 1;
    }
    let removed = old_bytes.len() - prefix - suffix;
    let inserted = &new[prefix..new_bytes.len() - suffix];
    (prefix, removed, inserted)
}

#[cfg(unix)]
fn read_file_at(file: &File, at: u64, buf: &mut [u8]) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.read_at(buf, at)
}

#[cfg(windows)]
fn read_file_at(file: &File, at: u64, buf: &mut [u8]) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    file.seek_read(buf, at)
}

#[cfg(not(any(unix, windows)))]
fn read_file_at(file: &File, at: u64, buf: &mut [u8]) -> io::Result<usize> {
    use std::io::{Seek, SeekFrom};
    let mut file = file.try_clone()?;
    file.seek(SeekFrom::Start(at))?;
    file.read(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, text: &str) -> String {
        let dir = std::env::temp_dir().join(format!("large-file-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn numbered_lines(count: usize) -> String {
        let mut s = String::new();
        for i in 0..count {
            s.push_str(&format!(
                "fn line_{i:05}(value: usize) -> usize {{ /* comment {i} */ value + {i} }}\n"
            ));
        }
        s
    }

    #[test]
    fn opens_and_windows_lines() {
        let text = numbered_lines(1000);
        let path = temp_file("window.txt", &text);
        let mut doc = Document::open(path).unwrap();
        assert_eq!(doc.line_count(), 1001);
        assert_eq!(doc.total_bytes(), text.len() as u64);
        let w = doc.window(0, 3).unwrap();
        let expected: String = text.lines().take(3).map(|l| format!("{l}\n")).collect();
        assert_eq!(w.text, expected);
        assert_eq!(w.line_count, 3);
        assert_eq!(w.start_line, 0);
        assert_eq!(w.total_lines, 1001);
        let middle = doc.window(500, 2).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(middle.text, format!("{}\n{}\n", lines[500], lines[501]));
        let end = doc.window(999, 10).unwrap();
        assert_eq!(end.start_line, 999);
        assert_eq!(end.line_count, 2);
        assert_eq!(end.text, format!("{}\n", lines[999]));
        assert!(doc.max_js_string_bytes() >= end.text.len() as u64);
        assert!(doc.js_bytes_returned() >= doc.max_js_string_bytes());
        assert!(doc.max_js_string_bytes() < 512);
    }

    #[test]
    fn edits_map_through_the_window_anchor_and_handle_edges() {
        let original = numbered_lines(200);
        let path = temp_file("edges.txt", &original);
        let mut doc = Document::open(path).unwrap();
        let w = doc.window(50, 5).unwrap();
        let old = w.text.clone();
        let lines: Vec<&str> = old.split('\n').collect();
        assert_eq!(lines.len(), 6); // 5 lines plus the empty start of line 55

        // Edit the first line of the window.
        let first = formats(lines[0]);
        let changed_first = old.replacen(&first, &first.replace("fn ", "pub fn "), 1);
        let r = doc
            .apply_window_text(w.revision, w.start_byte, old.clone(), changed_first.clone())
            .unwrap();
        assert_eq!(r.revision, 1);
        assert!(r.dirty);
        assert_eq!(r.line, 50);
        let after = doc.window(50, 5).unwrap();
        assert_eq!(after.text, changed_first);
        assert_eq!(
            doc.window(49, 1).unwrap().text,
            format!("{}\n", original.lines().nth(49).unwrap())
        );

        // Edit the last line of the window.
        let last = formats(lines[4]);
        let changed_last = after
            .text
            .replacen(&last, &format!("{last} // edge"), 1);
        let r = doc
            .apply_window_text(after.revision, after.start_byte, after.text.clone(), changed_last.clone())
            .unwrap();
        assert_eq!(r.line, 54);
        let after_last = doc.window(50, 5).unwrap();
        assert_eq!(after_last.text, changed_last);
        assert_eq!(
            doc.window(55, 1).unwrap().text,
            format!("{}\n", original.lines().nth(55).unwrap())
        );

        // Delete the trailing line break at the window's bottom edge:
        // line 54 joins the document's line 55 outside the window.
        let mut joined = after_last.text.clone();
        assert!(joined.ends_with('\n'));
        joined.pop();
        let r = doc
            .apply_window_text(
                after_last.revision,
                after_last.start_byte,
                after_last.text.clone(),
                joined.clone(),
            )
            .unwrap();
        assert_eq!(r.total_lines, doc.line_count());
        assert_eq!(r.total_lines, 200);
        let line54 = doc
            .window(54, 1)
            .unwrap()
            .text
            .lines()
            .next()
            .unwrap()
            .to_owned();
        let expected_start = format!("{last} // edge");
        assert!(line54.starts_with(&expected_start));
        assert!(line54.contains("line_00055"));

        // Undo restores the joined line break and everything before it.
        let u = doc.undo().unwrap().unwrap();
        assert_eq!(u.revision, 4);
        assert_eq!(u.line, 54);
        let restored = doc.window(50, 5).unwrap();
        assert_eq!(restored.text, after_last.text);
        let u2 = doc.undo().unwrap().unwrap();
        assert_eq!(u2.revision, 5);
        assert_eq!(doc.window(50, 5).unwrap().text, changed_first);
        let u3 = doc.undo().unwrap().unwrap();
        assert_eq!(u3.revision, 6);
        assert_eq!(doc.window(50, 5).unwrap().text, old);
        assert!(doc.undo().unwrap().is_none());

        // Redo replays them in order.
        doc.redo().unwrap().unwrap();
        doc.redo().unwrap().unwrap();
        assert_eq!(doc.window(50, 5).unwrap().text, after_last.text);
        doc.redo().unwrap().unwrap();
        let joined_again = doc.window(50, 5).unwrap();
        assert!(joined_again.text.starts_with(&joined));
        assert!(joined_again.text.contains("line_00055"));
        assert!(doc.redo().unwrap().is_none());
    }

    #[test]
    fn newline_at_window_start_and_unicode_edits() {
        let mut original = String::from("αβγ line zero\nsecond line\nthird λ line\n");
        original.push_str(&numbered_lines(10));
        let path = temp_file("unicode.txt", &original);
        let mut doc = Document::open(path).unwrap();
        let w = doc.window(0, 2).unwrap();
        assert_eq!(w.text, "αβγ line zero\nsecond line\n");
        // Replace a multi-byte character in the middle.
        let changed = w
            .text
            .replacen("second", "sécond", 1);
        let r1 = doc
            .apply_window_text(w.revision, w.start_byte, w.text.clone(), changed.clone())
            .unwrap();
        assert_eq!(r1.line, 1);
        // Insert a newline at the very start of the window.
        let w2 = doc.window(0, 2).unwrap();
        let inserted = format!("\n{}", w2.text);
        let r2 = doc
            .apply_window_text(w2.revision, w2.start_byte, w2.text.clone(), inserted)
            .unwrap();
        assert_eq!(r2.line, 0);
        assert_eq!(r2.total_lines, doc.line_count());
        assert_eq!(
            doc.window(0, 3).unwrap().text,
            format!("\n{}", changed)
        );
        // Delete the leading newline back with a window edit.
        let w3 = doc.window(0, 3).unwrap();
        let without = w3.text.strip_prefix('\n').unwrap().to_owned();
        doc.apply_window_text(w3.revision, w3.start_byte, w3.text.clone(), without)
            .unwrap();
        assert_eq!(doc.window(0, 2).unwrap().text, changed);
        // Saving writes the exact edited text.
        let out = temp_file("unicode-saved.txt", "");
        doc.save_to(out.clone()).unwrap();
        let rest = original.splitn(3, '\n').nth(2).unwrap();
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            format!("{changed}{rest}")
        );
        assert!(!doc.dirty());
    }

    #[test]
    fn rejects_stale_revision_and_stale_window() {
        let original = numbered_lines(20);
        let path = temp_file("stale.txt", &original);
        let mut doc = Document::open(path).unwrap();
        let w = doc.window(0, 3).unwrap();
        let changed = w.text.replacen("line_00000", "line_X", 1);
        doc.apply_window_text(w.revision, w.start_byte, w.text.clone(), changed.clone())
            .unwrap();
        let err = doc
            .apply_window_text(w.revision, w.start_byte, w.text.clone(), changed.clone())
            .unwrap_err();
        assert!(err.contains("stale revision"), "{err}");
        let w2 = doc.window(0, 3).unwrap();
        let err = doc
            .apply_window_text(
                w2.revision,
                w2.start_byte,
                "not the current window".to_owned(),
                "anything".to_owned(),
            )
            .unwrap_err();
        assert!(err.contains("stale window"), "{err}");
    }

    #[test]
    fn edits_in_added_pieces_and_undo_merge_back() {
        let original = numbered_lines(50);
        let path = temp_file("pieces.txt", &original);
        let mut doc = Document::open(path).unwrap();
        for i in 0..5 {
            let w = doc.window(10 + i, 4).unwrap();
            let changed = w.text.replacen("fn ", "pub fn ", 1);
            doc.apply_window_text(w.revision, w.start_byte, w.text, changed)
                .unwrap();
        }
        assert!(doc.added_bytes() > 0);
        assert!(doc.pieces.len() > 1);
        for _ in 0..5 {
            doc.undo().unwrap().unwrap();
        }
        assert_eq!(doc.pieces.len(), 1);
        assert_eq!(doc.window(0, 100).unwrap().text, original);
    }

    fn formats(s: &str) -> String {
        s.to_owned()
    }
}
