//! One conversion layer between Winc's scalar (`char`) and byte offsets and
//! NSH/LSP positions (`{ line, column }`, zero-based, column in UTF-16 code
//! units). Every position that crosses the Rust/TSX boundary goes through
//! these functions.

use nsh_core::prelude::*;
use winc_core::Lines;

/// A zero-based line and UTF-16 column, as NSH's `Editor` and LSP use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
pub struct Position {
    /// Zero-based line number.
    pub line: u32,
    /// Zero-based column in UTF-16 code units.
    pub column: u32,
}

/// A half-open range of positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsObject)]
pub struct Range {
    /// Start of the range (inclusive).
    pub start: Position,
    /// End of the range (exclusive).
    pub end: Position,
}

/// Returns the UTF-16 length of `text`.
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// Converts a Winc scalar offset into an NSH/LSP position.
///
/// An offset inside a CRLF pair clamps to the end of that line, before the
/// line ending, as Winc's `Lines::pos_to_line_col` does. An offset past the
/// end clamps to the end of the text.
pub fn char_to_position(text: &impl Lines, offset: usize) -> Position {
    let offset = offset.min(text.end_pos());
    let line = text.line_of(offset).min(text.line_count().saturating_sub(1));
    let start = text.line_start(line);
    let in_line = offset.saturating_sub(start).min(text.line_len(line));
    let columns: usize = text
        .line_content(line)
        .slice()
        .chars()
        .take(in_line)
        .map(char::len_utf16)
        .sum();
    Position {
        line: clamp_u32(line),
        column: clamp_u32(columns),
    }
}

/// Converts an NSH/LSP position into a Winc scalar offset.
///
/// A line past the last line maps to the end of the text; a column past the
/// line's content clamps to the end of that line, before its line ending; a
/// column inside a surrogate pair snaps to the start of its char.
pub fn position_to_char(text: &impl Lines, position: Position) -> usize {
    let line = position.line as usize;
    if line >= text.line_count() {
        return text.end_pos();
    }
    let start = text.line_start(line);
    let target = position.column as usize;
    let mut units = 0usize;
    let mut chars = 0usize;
    for ch in text.line_content(line).slice().chars() {
        let width = ch.len_utf16();
        if units + width > target {
            break;
        }
        units += width;
        chars += 1;
    }
    start + chars
}

/// Converts a Winc scalar offset into a UTF-8 byte offset.
pub fn char_to_byte(text: &str, char_offset: usize) -> usize {
    match text.char_indices().nth(char_offset) {
        Some((byte, _)) => byte,
        None => text.len(),
    }
}

/// Converts a UTF-8 byte offset into a Winc scalar offset, rounding a byte
/// inside a character down to that character's start.
pub fn byte_to_char(text: &str, byte_offset: usize) -> usize {
    let mut byte = byte_offset.min(text.len());
    while byte > 0 && !text.is_char_boundary(byte) {
        byte -= 1;
    }
    text[..byte].chars().count()
}

/// Converts a Winc scalar offset into a UTF-16 offset in the whole text.
pub fn char_to_utf16(text: &str, char_offset: usize) -> usize {
    text.chars().take(char_offset).map(char::len_utf16).sum()
}

/// Converts a UTF-16 offset in the whole text into a Winc scalar offset,
/// snapping a unit inside a surrogate pair to the start of its char.
pub fn utf16_to_char(text: &str, unit_offset: usize) -> usize {
    let mut units = 0usize;
    let mut chars = 0usize;
    for ch in text.chars() {
        let width = ch.len_utf16();
        if units + width > unit_offset {
            break;
        }
        units += width;
        chars += 1;
    }
    chars
}

/// Converts a UTF-8 byte offset into an NSH/LSP position.
pub fn byte_to_position(text: &impl Lines, byte_offset: usize) -> Position {
    let full = text.substring(0, text.end_pos());
    char_to_position(text, byte_to_char(&full, byte_offset))
}

/// Converts an NSH/LSP position into a UTF-8 byte offset.
pub fn position_to_byte(text: &impl Lines, position: Position) -> usize {
    let full = text.substring(0, text.end_pos());
    let char_offset = position_to_char(text, position);
    char_to_byte(&full, char_offset)
}

fn clamp_u32(value: usize) -> u32 {
    value.min(u32::MAX as usize) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use ropey::Rope;

    fn rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    #[test]
    fn astral_cjk_and_combining_positions_are_utf16_columns() {
        // a = 1 unit, 😀 = 2 units (4 bytes, 1 scalar), e + U+0301 = 2 units
        // (3 bytes, 2 scalars), 中 = 1 unit (3 bytes, 1 scalar).
        let text = "a😀e\u{0301}中x";
        let r = rope(text);
        let chars = r.len_chars();
        assert_eq!(chars, 6);
        assert_eq!(r.len_bytes(), 1 + 4 + 1 + 2 + 3 + 1);

        // char offsets to positions.
        let expected = [
            Position { line: 0, column: 0 },  // a
            Position { line: 0, column: 1 },  // 😀
            Position { line: 0, column: 3 },  // e
            Position { line: 0, column: 4 },  // combining acute
            Position { line: 0, column: 5 },  // 中
            Position { line: 0, column: 6 },  // x
            Position { line: 0, column: 7 },  // end
        ];
        for (offset, pos) in expected.iter().enumerate() {
            assert_eq!(char_to_position(&r, offset), *pos, "char offset {offset}");
        }

        // positions to char offsets, including a column inside 😀.
        assert_eq!(position_to_char(&r, Position { line: 0, column: 0 }), 0);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 1 }), 1);
        // Inside the surrogate pair snaps to the start of the char.
        assert_eq!(position_to_char(&r, Position { line: 0, column: 2 }), 1);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 3 }), 2);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 4 }), 3);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 5 }), 4);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 6 }), 5);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 7 }), 6);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 99 }), 6);

        // bytes: each char's byte offset and its position.
        assert_eq!(char_to_byte(text, 0), 0);
        assert_eq!(char_to_byte(text, 1), 1); // 😀
        assert_eq!(char_to_byte(text, 2), 5); // e
        assert_eq!(char_to_byte(text, 3), 6); // combining mark
        assert_eq!(char_to_byte(text, 4), 8); // 中
        assert_eq!(char_to_byte(text, 5), 11); // x
        assert_eq!(char_to_byte(text, 6), 12); // end
        assert_eq!(byte_to_char(text, 4), 1); // inside 😀 rounds down
        assert_eq!(byte_to_char(text, 5), 2);
        assert_eq!(byte_to_position(&r, 5), Position { line: 0, column: 3 });
        assert_eq!(position_to_byte(&r, Position { line: 0, column: 5 }), 8);
    }

    #[test]
    fn crlf_lines_exclude_the_terminator_and_keep_scalar_offsets() {
        // "a\r\nb\r\n": line 0 "a", line 1 "b", line 2 "".
        let text = "a\r\nb\r\n";
        let r = rope(text);
        assert_eq!(winc_core::Lines::line_count(&r), 3);
        assert_eq!(r.line_start(0), 0);
        assert_eq!(r.line_start(1), 3);
        assert_eq!(r.line_start(2), 6);
        assert_eq!(r.line_len(0), 1);
        assert_eq!(r.line_len(1), 1);

        assert_eq!(char_to_position(&r, 0), Position { line: 0, column: 0 });
        assert_eq!(char_to_position(&r, 1), Position { line: 0, column: 1 });
        // Inside CRLF clamps to the end of that line.
        assert_eq!(char_to_position(&r, 2), Position { line: 0, column: 1 });
        assert_eq!(char_to_position(&r, 3), Position { line: 1, column: 0 });
        assert_eq!(char_to_position(&r, 5), Position { line: 1, column: 1 });
        assert_eq!(char_to_position(&r, 6), Position { line: 2, column: 0 });

        assert_eq!(position_to_char(&r, Position { line: 0, column: 1 }), 1);
        assert_eq!(position_to_char(&r, Position { line: 1, column: 0 }), 3);
        assert_eq!(position_to_char(&r, Position { line: 1, column: 1 }), 4);
        assert_eq!(position_to_char(&r, Position { line: 2, column: 0 }), 6);
        // Past the last line maps to the end of the text.
        assert_eq!(position_to_char(&r, Position { line: 9, column: 0 }), 6);

        // UTF-16 columns with astral chars on CRLF lines.
        let text = "😀\r\n中\r\n";
        let r = rope(text);
        assert_eq!(char_to_position(&r, 1), Position { line: 0, column: 2 });
        assert_eq!(char_to_position(&r, 3), Position { line: 1, column: 0 });
        assert_eq!(char_to_position(&r, 4), Position { line: 1, column: 1 });
        assert_eq!(position_to_char(&r, Position { line: 1, column: 1 }), 4);
    }

    #[test]
    fn cr_only_text_is_split_like_winc() {
        let text = "a\rb";
        let r = rope(text);
        // Winc's Lines (ropey with cr_lines) treats a lone CR as a line break.
        assert_eq!(winc_core::Lines::line_count(&r), 2);
        assert_eq!(char_to_position(&r, 0), Position { line: 0, column: 0 });
        assert_eq!(char_to_position(&r, 2), Position { line: 1, column: 0 });
        assert_eq!(position_to_char(&r, Position { line: 1, column: 0 }), 2);
    }

    #[test]
    fn utf16_global_offsets_round_trip() {
        let text = "a😀e\u{0301}中x";
        assert_eq!(char_to_utf16(text, 1), 1);
        assert_eq!(char_to_utf16(text, 2), 3);
        assert_eq!(char_to_utf16(text, 6), 7);
        assert_eq!(utf16_to_char(text, 2), 1);
        assert_eq!(utf16_to_char(text, 3), 2);
        assert_eq!(utf16_to_char(text, 6), 5);
        assert_eq!(utf16_to_char(text, 7), 6);
    }

    #[test]
    fn bytes_scalars_and_positions_round_trip_with_crlf_and_astral() {
        // Each char's byte length: a(1), 😀(4), e(1), U+0301(2), 中(3),
        // CRLF(2), b(1), 中(3), 😀(4), CRLF(2).
        let text = "a😀e\u{0301}中\r\nb中😀\r\n";
        let r = rope(text);
        assert_eq!(r.len_chars(), 12);
        assert_eq!(r.len_bytes(), 23);

        let byte_offsets = [0, 1, 5, 6, 8, 11, 12, 13, 14, 17, 21, 22, 23];
        for (offset, &byte) in byte_offsets.iter().enumerate() {
            assert_eq!(char_to_byte(text, offset), byte, "char {offset}");
            assert_eq!(byte_to_char(text, byte), offset, "byte {byte}");
        }
        for byte in 0..=23 {
            let char_offset = byte_to_char(text, byte);
            let start = char_to_byte(text, char_offset);
            assert!(start <= byte, "byte {byte} maps to char at byte {start}");
            if start != byte {
                // Inside a multi-byte char, the byte rounds down to its start.
                assert_eq!(byte_to_char(text, start), char_offset);
            }
        }
        assert_eq!(byte_to_char(text, 2), 1); // inside 😀
        assert_eq!(byte_to_char(text, 4), 1); // inside 😀
        assert_eq!(byte_to_char(text, 15), 8); // inside line-1 中
        assert_eq!(byte_to_char(text, 19), 9); // inside line-1 😀

        // NSH/LSP positions (line, UTF-16 column) for selected scalars.
        let cases = [
            (0usize, Position { line: 0, column: 0 }), // a
            (1, Position { line: 0, column: 1 }),      // 😀
            (2, Position { line: 0, column: 3 }),      // e
            (3, Position { line: 0, column: 4 }),      // combining mark
            (4, Position { line: 0, column: 5 }),      // 中
            (7, Position { line: 1, column: 0 }),      // b
            (8, Position { line: 1, column: 1 }),      // 中
            (9, Position { line: 1, column: 2 }),      // 😀
            (12, Position { line: 2, column: 0 }),     // end
        ];
        for (char_offset, position) in cases {
            assert_eq!(
                char_to_position(&r, char_offset),
                position,
                "char {char_offset}"
            );
            assert_eq!(
                position_to_char(&r, position),
                char_offset,
                "position {position:?}"
            );
        }

        // Positions inside CRLF clamp to the end of that line, before CR.
        assert_eq!(char_to_position(&r, 5), Position { line: 0, column: 6 });
        assert_eq!(char_to_position(&r, 6), Position { line: 0, column: 6 });
        assert_eq!(char_to_position(&r, 10), Position { line: 1, column: 4 });
        assert_eq!(char_to_position(&r, 11), Position { line: 1, column: 4 });
        assert_eq!(position_to_char(&r, Position { line: 0, column: 6 }), 5);
        assert_eq!(position_to_char(&r, Position { line: 1, column: 4 }), 10);
        assert_eq!(position_to_char(&r, Position { line: 0, column: 99 }), 5);

        // Columns inside a surrogate pair snap to the start of the char.
        assert_eq!(position_to_char(&r, Position { line: 0, column: 2 }), 1);
        assert_eq!(position_to_char(&r, Position { line: 1, column: 3 }), 9);

        // Byte <-> position through the same layer.
        assert_eq!(byte_to_position(&r, 17), Position { line: 1, column: 2 });
        assert_eq!(position_to_byte(&r, Position { line: 1, column: 2 }), 17);
        assert_eq!(position_to_byte(&r, Position { line: 0, column: 5 }), 8);
        assert_eq!(position_to_byte(&r, Position { line: 0, column: 6 }), 11);
        // A byte inside a char rounds down to its char's start position.
        assert_eq!(byte_to_position(&r, 2), Position { line: 0, column: 1 });
    }
}
