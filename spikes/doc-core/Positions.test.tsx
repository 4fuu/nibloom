import { expect, test } from "nsh/test";
import { Doc } from "doc-core-native";

const SOURCE = "a😀e\u0301中\r\nb中😀\r\nline\n";

test("UTF-16 positions computed in TSX apply exactly to the Rust document", () => {
  const doc = new Doc(SOURCE);
  expect(doc.revision).toBe(0);
  expect(doc.text()).toBe(SOURCE);

  // Compute ranges the way TSX/LSP holds them: zero-based line and UTF-16
  // column. Line 0 is "a😀e\u0301中\r"; 😀 is 2 UTF-16 units at columns 1..3
  // and 中 is 1 unit at columns 5..6. Line 1 is "b中😀\r"; its content ends
  // at UTF-16 column 4 (b=1, 中=1, 😀=2).
  const lines = SOURCE.split("\n");
  const line0 = lines[0].replace(/\r$/, "");
  const line1 = lines[1].replace(/\r$/, "");
  const emojiStart = line0.indexOf("😀");
  const emojiEnd = emojiStart + "😀".length;
  expect(emojiStart).toBe(1);
  expect(emojiEnd).toBe(3);

  const state = doc.applyEdits(0, [
    {
      range: {
        start: { line: 0, column: emojiStart },
        end: { line: 0, column: emojiEnd },
      },
      text: "🚀x",
    },
    {
      range: {
        start: { line: 0, column: line0.indexOf("中") },
        end: { line: 0, column: line0.indexOf("中") + "中".length },
      },
      text: "中文",
    },
  ]);

  const expected = "a🚀xe\u0301中文\r\nb中😀\r\nline\n";
  expect(state.text).toBe(expected);
  expect(state.revision).toBe(1);
  expect(state.dirty).toBe(true);
  // Exact UTF-8 bytes: a, 🚀(f0 9f 9a 80), x, e, combining acute (cc 81),
  // 中(e4 b8 ad), 文(e6 96 87), CRLF (0d 0a), b, 中, 😀(f0 9f 98 80),
  // CRLF, "line", LF.
  expect(Array.from(new TextEncoder().encode(doc.text()))).toEqual([
    0x61, 0xf0, 0x9f, 0x9a, 0x80, 0x78, 0x65, 0xcc, 0x81, 0xe4, 0xb8, 0xad, 0xe6, 0x96, 0x87,
    0x0d, 0x0a, 0x62, 0xe4, 0xb8, 0xad, 0xf0, 0x9f, 0x98, 0x80, 0x0d, 0x0a, 0x6c, 0x69, 0x6e,
    0x65, 0x0a,
  ]);

  // Line 1 spans from its start through its CRLF to line 2 column 0. Computed
  // from JS line lengths (line 1 content is 4 UTF-16 units).
  expect(line1.length).toBe(4);
  const replaced = doc.applyEdits(1, [
    {
      range: {
        start: { line: 1, column: 0 },
        end: { line: 2, column: 0 },
      },
      text: "Z\r\n",
    },
  ]);
  expect(replaced.text).toBe("a🚀xe\u0301中文\r\nZ\r\nline\n");
  expect(replaced.revision).toBe(2);

  // Insert at line 1 column 1 (after Z), before the CRLF.
  const inserted = doc.applyEdits(2, [
    {
      range: {
        start: { line: 1, column: 1 },
        end: { line: 1, column: 1 },
      },
      text: "!",
    },
  ]);
  expect(inserted.text).toBe("a🚀xe\u0301中文\r\nZ!\r\nline\n");
  expect(inserted.revision).toBe(3);

  // A batch carrying a stale revision is rejected and changes nothing.
  const before = doc.text();
  expect(() =>
    doc.applyEdits(1, [
      {
        range: {
          start: { line: 0, column: 0 },
          end: { line: 0, column: 1 },
        },
        text: "STALE",
      },
    ]),
  ).toThrow("stale revision");
  expect(doc.text()).toBe(before);
  expect(doc.revision).toBe(3);
  expect(doc.dirty).toBe(true);

  // Rust -> NSH positions: selections round-trip through UTF-16 columns over
  // astral, combining, CJK and CRLF text.
  const doc2 = new Doc("a😀e\u0301中\r\nb中😀\r\n");
  const selected = doc2.setSelection({
    anchor: { line: 0, column: 3 },
    head: { line: 1, column: 2 },
  });
  expect(selected.selection).toEqual({
    anchor: { line: 0, column: 3 },
    head: { line: 1, column: 2 },
  });
});
