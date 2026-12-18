//! The Winc syntax highlighter inside NSH's Editor, plus a comparison with
//! NSH's built-in syntect highlighter for Rust.
//!
//! `WincHighlighter` implements `nsh_base::editor::EditorHighlighter` over
//! `winc_syntax::Highlighter`: Winc's highlighter reads a text through
//! `winc_core::Lines`, so a thin `TextLines` view wraps the Editor's rope
//! snapshot and the returned char-offset tokens are converted to byte
//! ranges within each line for `EditorTokens::line`.
//!
//! The benchmark/compare helpers run Winc's highlighter and an equivalent
//! of NSH's built-in syntect pipeline (the built-in highlighter is
//! crate-private, so its parser setup, scope-token mapping and per-line
//! loop are reproduced here with the same `two-face` syntax set and
//! `EditorToken` categories).

use std::{
    collections::{BTreeMap, HashMap},
    ops::{ControlFlow, Range},
    time::{Duration, Instant},
};

use nsh_base::editor::{
    EditorHighlighter, EditorLanguage, EditorText, EditorTextEdit, EditorToken, EditorTokens,
    register_highlighter, register_language,
};
use nsh_core::prelude::*;
use ropey::Rope;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};
use winc_core::{
    Line as WincLine, Lines as WincLines,
    text::line_slice,
};
use winc_syntax::{Highlighter as WincSyntaxHighlighter, TokenKind};

/// The language NSH's Editor sees for Winc's Rust highlighter.
pub static RUST_WINC: EditorLanguage = EditorLanguage::new("Rust (Winc)")
    .aliases(&["rust-winc"])
    .extensions(&["rs-winc"])
    .line_comment("//")
    .block_comment("/*", "*/")
    .tab_size(4)
    .string_quotes("\"");

/// Registers the Winc highlighter for Rust; called from the crate's
/// `Registry::setup` hook.
pub fn install() {
    register_language(&RUST_WINC);
    register_highlighter("rust-winc", || {
        Box::new(
            WincHighlighter::new("rust").expect("winc-syntax has the rust language"),
        )
    });
}

/// `winc_core::Lines` over the rope snapshot an `EditorHighlighter` reads.
pub struct TextLines<'a>(pub &'a Rope);

impl WincLines for TextLines<'_> {
    fn line_count(&self) -> usize {
        WincLines::line_count(self.0)
    }
    fn line_byte_end(&self, line: usize) -> Option<usize> {
        WincLines::line_byte_end(self.0, line)
    }
    fn line_start(&self, line: usize) -> usize {
        WincLines::line_start(self.0, line)
    }
    fn line_of(&self, pos: usize) -> usize {
        WincLines::line_of(self.0, pos)
    }
    fn line_content(&self, line: usize) -> WincLine<'_> {
        WincLines::line_content(self.0, line)
    }
    fn line_prefix(&self, line: usize, max_bytes: usize) -> WincLine<'_> {
        WincLines::line_prefix(self.0, line, max_bytes)
    }
    fn substring(&self, from: usize, to: usize) -> String {
        WincLines::substring(self.0, from, to)
    }
    fn end_pos(&self) -> usize {
        WincLines::end_pos(self.0)
    }
    fn line_len(&self, line: usize) -> usize {
        WincLines::line_len(self.0, line)
    }
    fn visit_lines(
        &self,
        from: usize,
        max_bytes: usize,
        f: impl FnMut(usize, usize, &str) -> ControlFlow<()>,
    ) -> Option<usize> {
        WincLines::visit_lines(self.0, from, max_bytes, f)
    }
    fn visit_short_lines(
        &self,
        from: usize,
        max_bytes: usize,
        f: impl FnMut(usize, usize, Option<&str>) -> ControlFlow<()>,
    ) -> Option<usize> {
        WincLines::visit_short_lines(self.0, from, max_bytes, f)
    }
    fn char_at(&self, pos: usize) -> Option<char> {
        WincLines::char_at(self.0, pos)
    }
}

/// Winc's syntax highlighter in NSH's Editor pipeline.
pub struct WincHighlighter {
    language: &'static winc_syntax::Language,
    highlighter: WincSyntaxHighlighter,
    frontier: usize,
}

impl WincHighlighter {
    /// A highlighter for the Winc language with id `id` (`"rust"`).
    pub fn new(id: &str) -> Option<Self> {
        let language = winc_syntax::by_id(id).filter(|l| l.has_highlighting())?;
        Some(WincHighlighter {
            language,
            highlighter: WincSyntaxHighlighter::new(language),
            frontier: 0,
        })
    }
}

impl EditorHighlighter for WincHighlighter {
    fn edited(&mut self, edit: &EditorTextEdit) {
        self.highlighter.invalidate_from(edit.first_line);
        self.frontier = self.frontier.min(edit.first_line);
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        let rope = text.rope();
        let line_count = rope.len_lines();
        let target = last_line.min(line_count.saturating_sub(1));
        if self.frontier > line_count {
            self.frontier = line_count;
        }
        let started = Instant::now();
        let lines = TextLines(rope);
        let mut raw = Vec::new();
        while self.frontier <= target {
            let line = self.frontier;
            let converted = winc_tokens_for_line(&lines, rope, line, &mut self.highlighter, &mut raw);
            tokens.line(line, converted);
            self.frontier = line + 1;
            if started.elapsed() >= budget {
                break;
            }
        }
        self.frontier > target
    }

    fn frontier(&self) -> usize {
        self.frontier
    }

    /// Approximate colors for a viewport far past the parse frontier: a
    /// fresh Winc highlighter over the text from `first_line`'s start. It
    /// assumes a fresh lexer state at the window's first line; the exact
    /// parse replaces it when it arrives.
    fn guess(
        &mut self,
        text: &EditorText,
        first_line: usize,
        offset: usize,
        last_line: usize,
        tokens: &mut EditorTokens,
    ) -> bool {
        for (line, line_tokens) in
            guess_lines(self.language, text.rope(), first_line, offset, last_line)
        {
            tokens.line(line, line_tokens);
        }
        true
    }
}

fn guess_lines(
    language: &'static winc_syntax::Language,
    rope: &Rope,
    first_line: usize,
    offset: usize,
    last_line: usize,
) -> Vec<(usize, Vec<(Range<usize>, EditorToken)>)> {
    let mut out = Vec::new();
    if first_line >= rope.len_lines() {
        return out;
    }
    if last_line < first_line {
        return out;
    }
    let start_char = rope.byte_to_char(offset.min(rope.len_bytes()));
    let end_char = if last_line + 1 < rope.len_lines() {
        rope.line_to_char(last_line + 1)
    } else {
        rope.len_chars()
    };
    let sub = Rope::from_str(&rope.slice(start_char..end_char).to_string());
    let sub_lines = TextLines(&sub);
    let mut highlighter = WincSyntaxHighlighter::new(language);
    let mut raw = Vec::new();
    for local in 0..sub.len_lines() {
        let doc_line = first_line + local;
        if doc_line > last_line || doc_line >= rope.len_lines() {
            break;
        }
        let converted = winc_tokens_for_line(&sub_lines, &sub, local, &mut highlighter, &mut raw);
        out.push((doc_line, converted));
    }
    out
}

/// One line's Winc tokens converted to byte ranges and NSH's token kinds.
fn winc_tokens_for_line(
    lines: &TextLines<'_>,
    rope: &Rope,
    line: usize,
    highlighter: &mut WincSyntaxHighlighter,
    raw: &mut Vec<winc_syntax::Token>,
) -> Vec<(Range<usize>, EditorToken)> {
    highlighter.tokens(lines, line, raw);
    let content = line_slice(rope, line);
    let chars = content.len_chars();
    let mut out = Vec::with_capacity(raw.len());
    for token in raw.iter() {
        let start = token.start.min(chars);
        let end = token.end.min(chars);
        if start >= end {
            continue;
        }
        let Some(kind) = winc_kind_to_nsh(token.kind) else {
            continue;
        };
        out.push((content.char_to_byte(start)..content.char_to_byte(end), kind));
    }
    out
}

/// How Winc's token kinds map onto NSH's eight editor tokens.
pub fn winc_kind_to_nsh(kind: TokenKind) -> Option<EditorToken> {
    // Mirrors winc-app's Palette::token color roles where NSH has an
    // equivalent token: Type and Builtin share the builtin color, Escape
    // is a number color, Function is the function color, Tag uses the
    // keyword color. NSH has no separate decorator/property tokens, so
    // those map to Attr.
    Some(match kind {
        TokenKind::Text | TokenKind::Separator => return None,
        TokenKind::Keyword | TokenKind::Tag | TokenKind::Strong | TokenKind::Interpolation => {
            EditorToken::Keyword
        }
        TokenKind::Builtin | TokenKind::Type | TokenKind::Emphasis => EditorToken::Built,
        TokenKind::String | TokenKind::Inserted => EditorToken::String,
        TokenKind::Number | TokenKind::Escape => EditorToken::Number,
        TokenKind::Comment => EditorToken::Comment,
        TokenKind::Function | TokenKind::Link => EditorToken::Title,
        TokenKind::Decorator
        | TokenKind::Property
        | TokenKind::Variable
        | TokenKind::Attribute
        | TokenKind::Heading
        | TokenKind::Warning => EditorToken::Attr,
        TokenKind::Deleted => EditorToken::Deletion,
    })
}

// --- Comparison and benchmark against NSH's built-in syntect pipeline ---

/// Speed of both highlighters over one file.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct HighlightBench {
    /// File size in bytes.
    pub bytes: u64,
    /// Lines in the file (Rope line count).
    pub lines: u64,
    /// Winc highlighter time over every line, in milliseconds (including
    /// converting char offsets to byte ranges as the adapter does).
    pub winc_ms: f64,
    /// Winc tokens emitted over every line.
    pub winc_tokens: u64,
    /// Winc throughput in MiB/s.
    pub winc_mib_per_s: f64,
    /// NSH built-in syntect equivalent time over every line, in
    /// milliseconds (parsing, scope mapping and token collection).
    pub nsh_ms: f64,
    /// NSH built-in tokens emitted over every line.
    pub nsh_tokens: u64,
    /// NSH built-in throughput in MiB/s.
    pub nsh_mib_per_s: f64,
}

/// One byte span where the two highlighters disagree.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct MismatchExample {
    /// Line index from 0.
    pub line: u64,
    /// Winc's kind (or plain).
    pub winc: String,
    /// NSH's built-in kind (or plain).
    pub nsh: String,
    /// The text of the span, trimmed and cut to a short excerpt.
    pub text: String,
}

/// Token fidelity comparison on one file.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct HighlightComparison {
    /// File bytes.
    pub bytes: u64,
    /// Lines compared.
    pub lines: u64,
    /// Winc token spans emitted.
    pub winc_tokens: u64,
    /// Raw Winc token kinds emitted, before mapping to NSH tokens.
    pub winc_kind_counts: BTreeMap<String, u64>,
    /// NSH built-in token spans emitted.
    pub nsh_tokens: u64,
    /// Bytes colored the same category by both.
    pub same_bytes: u64,
    /// Bytes colored differently.
    pub diff_bytes: u64,
    /// Percent of bytes colored the same category.
    pub same_percent: f64,
    /// Mismatched bytes by `winc:X -> nsh:Y` pair.
    pub mismatch_pairs: BTreeMap<String, u64>,
    /// Examples of differing spans.
    pub examples: Vec<MismatchExample>,
}

/// Language coverage of both highlighters.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct SyntaxCoverage {
    /// Languages Winc's winc-syntax defines.
    pub winc_languages: u64,
    /// Of those, languages Winc reports highlighting rules for.
    pub winc_highlighting: u64,
    /// NSH 0.10.0 built-in editor languages (its language table has 56
    /// entries including Plain Text; counted from nsh-base's
    /// `editor/language.rs`).
    pub nsh_builtin_languages: u64,
}

/// Language counts for the report.
pub fn syntax_coverage() -> SyntaxCoverage {
    let languages = winc_syntax::languages();
    SyntaxCoverage {
        winc_languages: languages.len() as u64,
        winc_highlighting: languages.iter().filter(|l| l.has_highlighting()).count() as u64,
        nsh_builtin_languages: 55,
    }
}

/// Benchmarks both highlighters over the whole file (read as one string;
/// this is a measurement helper, not the windowed document).
pub fn bench_rust_highlighting(path: &str) -> Result<HighlightBench, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let bytes = text.len() as u64;

    // Winc
    let rope = Rope::from_str(&text);
    let lines_count = rope.len_lines() as u64;
    let language = winc_syntax::by_id("rust").ok_or("winc-syntax has no rust language")?;
    let mut winc = WincSyntaxHighlighter::new(language);
    let winc_lines = TextLines(&rope);
    let mut raw = Vec::new();
    let started = Instant::now();
    let mut winc_tokens = 0u64;
    for line in 0..rope.len_lines() {
        winc.tokens(&winc_lines, line, &mut raw);
        let content = line_slice(&rope, line);
        let chars = content.len_chars();
        for token in &raw {
            let start = token.start.min(chars);
            let end = token.end.min(chars);
            if start < end && winc_kind_to_nsh(token.kind).is_some() {
                let _ = (content.char_to_byte(start), content.char_to_byte(end));
                winc_tokens += 1;
            }
        }
    }
    let winc_ms = started.elapsed().as_secs_f64() * 1000.0;

    // NSH built-in equivalent
    let set = nsh_syntax_set();
    let syntax = find_nsh_syntax(&set, "rs").ok_or("two-face has no rs syntax")?;
    let mut parser = ParseState::new(syntax);
    let mut scopes = ScopeStack::new();
    let mut cache: HashMap<Scope, Option<NshTok>> = HashMap::new();
    let mut line = String::new();
    let mut nsh_tokens = 0u64;
    let started = Instant::now();
    let mut offset = 0usize;
    let line_count = rope.len_lines();
    for _ in 0..line_count {
        line.clear();
        let has_newline = if offset < rope.len_bytes() {
            read_rope_line(&rope, offset, &mut line)
        } else {
            false
        };
        let len = line.len();
        let content = len - usize::from(has_newline);
        if !has_newline {
            line.push('\n');
        }
        nsh_tokens += nsh_parse_line(
            &mut parser,
            &mut scopes,
            &mut cache,
            &line,
            content,
            &set,
            None,
        )
        .0;
        offset += len;
    }
    let nsh_ms = started.elapsed().as_secs_f64() * 1000.0;

    let mib = bytes as f64 / (1024.0 * 1024.0);
    Ok(HighlightBench {
        bytes,
        lines: lines_count,
        winc_ms,
        winc_tokens,
        winc_mib_per_s: mib / (winc_ms / 1000.0),
        nsh_ms,
        nsh_tokens,
        nsh_mib_per_s: mib / (nsh_ms / 1000.0),
    })
}

/// Compares the two highlighters token by token (color category per byte)
/// on the whole file and returns agreement statistics and examples.
pub fn compare_rust_highlighting(path: &str) -> Result<HighlightComparison, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let rope = Rope::from_str(&text);
    let bytes = text.len() as u64;

    let language = winc_syntax::by_id("rust").ok_or("winc-syntax has no rust language")?;
    let mut winc = WincSyntaxHighlighter::new(language);
    let winc_lines = TextLines(&rope);
    let mut raw = Vec::new();
    let mut winc_all: Vec<Vec<(Range<usize>, EditorToken)>> = Vec::new();
    let mut winc_tokens = 0u64;
    let mut winc_kind_counts: BTreeMap<String, u64> = BTreeMap::new();
    for line in 0..rope.len_lines() {
        let tokens = winc_tokens_for_line(&winc_lines, &rope, line, &mut winc, &mut raw);
        winc_tokens += tokens.len() as u64;
        for token in &raw {
            *winc_kind_counts
                .entry(winc_kind_name(token.kind).to_owned())
                .or_default() += 1;
        }
        winc_all.push(tokens);
    }

    let set = nsh_syntax_set();
    let syntax = find_nsh_syntax(&set, "rs").ok_or("two-face has no rs syntax")?;
    let mut parser = ParseState::new(syntax);
    let mut scopes = ScopeStack::new();
    let mut cache: HashMap<Scope, Option<NshTok>> = HashMap::new();
    let mut line = String::new();
    let mut nsh_all: Vec<Vec<(Range<usize>, EditorToken)>> = Vec::new();
    let mut nsh_tokens = 0u64;
    let mut offset = 0usize;
    let line_count = rope.len_lines();
    for _ in 0..line_count {
        line.clear();
        let has_newline = if offset < rope.len_bytes() {
            read_rope_line(&rope, offset, &mut line)
        } else {
            false
        };
        let len = line.len();
        let content = len - usize::from(has_newline);
        if !has_newline {
            line.push('\n');
        }
        let mut tokens = Vec::new();
        let (_, _) = nsh_parse_line(
            &mut parser,
            &mut scopes,
            &mut cache,
            &line,
            content,
            &set,
            Some(&mut tokens),
        );
        nsh_tokens += tokens.len() as u64;
        nsh_all.push(tokens);
        offset += len;
    }

    let mut same_bytes = 0u64;
    let mut diff_bytes = 0u64;
    let mut mismatch_pairs: BTreeMap<String, u64> = BTreeMap::new();
    let mut examples = Vec::new();
    for line in 0..rope.len_lines() {
        let content = line_slice(&rope, line);
        let content_len = content.len_bytes();
        let line_text = content.to_string();
        let mut winc_cats = vec![0u8; content_len];
        for (range, kind) in &winc_all[line] {
            let cat = editor_token_cat(*kind);
            let start = range.start.min(content_len);
            let end = range.end.min(content_len);
            for slot in &mut winc_cats[start..end] {
                *slot = cat;
            }
        }
        let mut nsh_cats = vec![0u8; content_len];
        for (range, kind) in &nsh_all[line] {
            let cat = editor_token_cat(*kind);
            let start = range.start.min(content_len);
            let end = range.end.min(content_len);
            for slot in &mut nsh_cats[start..end] {
                *slot = cat;
            }
        }
        let mut i = 0usize;
        while i < content_len {
            if winc_cats[i] == nsh_cats[i] {
                same_bytes += 1;
                i += 1;
                continue;
            }
            let start = i;
            let w = winc_cats[i];
            let n = nsh_cats[i];
            while i < content_len && winc_cats[i] == w && nsh_cats[i] == n {
                i += 1;
            }
            let run = (i - start) as u64;
            diff_bytes += run;
            *mismatch_pairs
                .entry(format!("winc:{} -> nsh:{}", cat_name(w), cat_name(n)))
                .or_default() += run;
            if examples.len() < 16 {
                let snippet: String = line_text
                    .get(start..i.min(content_len))
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect();
                examples.push(MismatchExample {
                    line: line as u64,
                    winc: cat_name(w).to_owned(),
                    nsh: cat_name(n).to_owned(),
                    text: snippet,
                });
            }
        }
    }
    let total = same_bytes + diff_bytes;
    Ok(HighlightComparison {
        bytes,
        lines: rope.len_lines() as u64,
        winc_tokens,
        winc_kind_counts,
        nsh_tokens,
        same_bytes,
        diff_bytes,
        same_percent: if total == 0 {
            100.0
        } else {
            same_bytes as f64 * 100.0 / total as f64
        },
        mismatch_pairs,
        examples,
    })
}

// --- NSH built-in syntect replica (crate-private in nsh-base) ---

fn nsh_syntax_set() -> SyntaxSet {
    two_face::syntax::extra_newlines()
}

fn find_nsh_syntax<'a>(set: &'a SyntaxSet, hint: &str) -> Option<&'a syntect::parsing::SyntaxReference> {
    set.find_syntax_by_token(hint)
        .filter(|syntax| syntax.name != "Plain Text")
}

fn read_rope_line(rope: &Rope, offset: usize, line: &mut String) -> bool {
    line.clear();
    if offset >= rope.len_bytes() {
        return false;
    }
    let (chunks, chunk_start, _, _) = rope.chunks_at_byte(offset);
    let mut skip = offset - chunk_start;
    for chunk in chunks {
        let chunk = &chunk[skip..];
        skip = 0;
        if let Some(end) = chunk.find('\n') {
            line.push_str(&chunk[..=end]);
            return true;
        }
        line.push_str(chunk);
    }
    false
}

/// Parses one line the way NSH's built-in highlighter does; returns the
/// number of emitted tokens and optionally fills them.
fn nsh_parse_line(
    parser: &mut ParseState,
    scopes: &mut ScopeStack,
    cache: &mut HashMap<Scope, Option<NshTok>>,
    line: &str,
    content: usize,
    set: &SyntaxSet,
    mut out: Option<&mut Vec<(Range<usize>, EditorToken)>>,
) -> (u64, ()) {
    let Ok(operations) = parser.parse_line(line, set) else {
        return (0, ());
    };
    let mut count = 0u64;
    let mut cursor = 0usize;
    let mut push = |range: Range<usize>, scopes: &ScopeStack, out: &mut Option<&mut Vec<(Range<usize>, EditorToken)>>| {
        if range.start >= range.end {
            return;
        }
        let text = &line[range.clone()];
        let Some(token) = nsh_scope_token(scopes, text, cache) else {
            return;
        };
        count += 1;
        if let Some(kind) = nsh_tok_to_editor(token) {
            if let Some(tokens) = out.as_deref_mut() {
                let range = range.clone();
                if let Some((last, last_kind)) = tokens.last_mut()
                    && last.end == range.start
                    && *last_kind == kind
                {
                    last.end = range.end;
                } else {
                    tokens.push((range, kind));
                }
            }
        }
    };
    for (index, operation) in operations {
        push(cursor..index.min(content), scopes, &mut out);
        let _ = scopes.apply(&operation);
        cursor = index;
    }
    push(cursor..content, scopes, &mut out);
    (count, ())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NshTok {
    Comment,
    Keyword,
    String,
    Number,
    Title,
    Attr,
    Built,
    Deletion,
    Bold,
    Italic,
    Operator,
    Storage,
}

fn nsh_tok_to_editor(tok: NshTok) -> Option<EditorToken> {
    Some(match tok {
        NshTok::Comment => EditorToken::Comment,
        NshTok::Keyword | NshTok::Operator => EditorToken::Keyword,
        NshTok::String => EditorToken::String,
        NshTok::Number => EditorToken::Number,
        NshTok::Title => EditorToken::Title,
        NshTok::Attr => EditorToken::Attr,
        NshTok::Built => EditorToken::Built,
        NshTok::Deletion => EditorToken::Deletion,
        NshTok::Bold | NshTok::Italic | NshTok::Storage => return None,
    })
}

fn nsh_scope_token(
    scopes: &ScopeStack,
    text: &str,
    cache: &mut HashMap<Scope, Option<NshTok>>,
) -> Option<NshTok> {
    let token = scopes
        .as_slice()
        .iter()
        .rev()
        .find_map(|scope| *cache.entry(*scope).or_insert_with(|| nsh_token(*scope)))?;
    let text = text.trim();
    match token {
        NshTok::Operator => text
            .chars()
            .all(|c| c.is_ascii_alphabetic())
            .then_some(NshTok::Operator),
        NshTok::Storage if DECLARING.contains(&text) => Some(NshTok::Keyword),
        NshTok::Storage => Some(NshTok::Built),
        token => Some(token),
    }
}

const DECLARING: &[&str] = &[
    "let", "const", "var", "static", "mut", "fn", "func", "function", "def", "class", "struct",
    "enum", "union", "trait", "impl", "type", "interface", "module", "mod", "namespace",
    "typedef", "val", "extern", "async",
];

/// Equivalent of nsh-base 0.10.0's TextMate scope-to-token mapping.
fn nsh_token(scope: Scope) -> Option<NshTok> {
    let scope = scope.build_string();
    let is = |prefix: &str| {
        scope
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    if is("meta.object-literal.key") || is("meta.mapping.key") {
        Some(NshTok::Attr)
    } else if is("punctuation") || is("invalid") || is("meta") || is("source") || is("text") {
        None
    } else if is("comment") {
        Some(NshTok::Comment)
    } else if is("string") || is("constant.character.escape") {
        Some(NshTok::String)
    } else if is("constant")
        || is("support.constant")
        || is("variable.other.constant")
        || is("entity.name.constant")
    {
        Some(NshTok::Number)
    } else if is("support.type.property-name")
        || is("entity.other.attribute-name")
        || is("variable.parameter")
        || is("variable.language")
        || is("variable.other.property")
        || is("variable.other.object.property")
        || is("variable.other.member")
        || is("entity.name.tag.yaml")
        || is("entity.name.tag.toml")
        || (is("variable.other") && scope.ends_with(".shell"))
    {
        Some(NshTok::Attr)
    } else if is("support.function.builtin")
        || is("support.macro")
        || is("support.type")
        || is("entity.name.tag")
    {
        Some(NshTok::Built)
    } else if is("keyword.operator") {
        Some(NshTok::Operator)
    } else if is("storage.type") {
        if scope.split('.').count() <= 3 {
            Some(NshTok::Storage)
        } else if [
            "class", "enum", "function", "impl", "interface", "module", "namespace", "struct",
            "trait", "type.type", "union", "def", "fn",
        ]
        .iter()
        .any(|kind| scope[13..].starts_with(kind))
        {
            Some(NshTok::Keyword)
        } else {
            Some(NshTok::Built)
        }
    } else if is("keyword")
        || is("storage")
        || is("entity.name.section")
        || is("markup.heading")
    {
        Some(NshTok::Keyword)
    } else if is("entity.name")
        || is("entity.other.inherited-class")
        || is("support.function")
        || is("support.class")
        || is("variable.function")
    {
        Some(NshTok::Title)
    } else if is("markup.inserted") {
        Some(NshTok::String)
    } else if is("markup.deleted") {
        Some(NshTok::Deletion)
    } else if is("markup.bold") {
        Some(NshTok::Bold)
    } else if is("markup.italic") {
        Some(NshTok::Italic)
    } else {
        None
    }
}

fn editor_token_cat(kind: EditorToken) -> u8 {
    match kind {
        EditorToken::Comment => 1,
        EditorToken::Keyword => 2,
        EditorToken::String => 3,
        EditorToken::Number => 4,
        EditorToken::Title => 5,
        EditorToken::Attr => 6,
        EditorToken::Built => 7,
        EditorToken::Deletion => 8,
    }
}

fn winc_kind_name(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Text => "Text",
        TokenKind::Keyword => "Keyword",
        TokenKind::Builtin => "Builtin",
        TokenKind::Type => "Type",
        TokenKind::String => "String",
        TokenKind::Escape => "Escape",
        TokenKind::Number => "Number",
        TokenKind::Comment => "Comment",
        TokenKind::Function => "Function",
        TokenKind::Decorator => "Decorator",
        TokenKind::Property => "Property",
        TokenKind::Variable => "Variable",
        TokenKind::Interpolation => "Interpolation",
        TokenKind::Tag => "Tag",
        TokenKind::Attribute => "Attribute",
        TokenKind::Heading => "Heading",
        TokenKind::Emphasis => "Emphasis",
        TokenKind::Strong => "Strong",
        TokenKind::Link => "Link",
        TokenKind::Inserted => "Inserted",
        TokenKind::Deleted => "Deleted",
        TokenKind::Warning => "Warning",
        TokenKind::Separator => "Separator",
    }
}

fn cat_name(cat: u8) -> &'static str {
    match cat {
        1 => "Comment",
        2 => "Keyword",
        3 => "String",
        4 => "Number",
        5 => "Title",
        6 => "Attr",
        7 => "Built",
        8 => "Deletion",
        _ => "Plain",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winc_tokens_map_rust_lines_to_nsh_kinds() {
        let text = "fn main() {\n    // comment\n    let x: f32 = 42;\n    println!(\"hi\");\n}\n";
        let rope = Rope::from_str(text);
        let language = winc_syntax::by_id("rust").unwrap();
        let mut highlighter = WincSyntaxHighlighter::new(language);
        let lines = TextLines(&rope);
        let mut raw = Vec::new();
        let first = winc_tokens_for_line(&lines, &rope, 0, &mut highlighter, &mut raw);
        assert!(first.iter().any(|(_, k)| *k == EditorToken::Keyword));
        assert!(first.iter().any(|(_, k)| *k == EditorToken::Title));
        let comment = winc_tokens_for_line(&lines, &rope, 1, &mut highlighter, &mut raw);
        assert!(comment.iter().any(|(_, k)| *k == EditorToken::Comment));
        let number = winc_tokens_for_line(&lines, &rope, 2, &mut highlighter, &mut raw);
        assert!(number.iter().any(|(_, k)| *k == EditorToken::Number));
        let string = winc_tokens_for_line(&lines, &rope, 3, &mut highlighter, &mut raw);
        assert!(string.iter().any(|(_, k)| *k == EditorToken::String));
        assert!(rope.len_lines() > 0);
    }

    #[test]
    fn guess_highlights_a_window_from_the_line_start() {
        let text = "fn main() {\n    let x = 1;\n}\n";
        let rope = Rope::from_str(text);
        let language = winc_syntax::by_id("rust").unwrap();
        let start_char = rope.line_to_char(1);
        let offset = rope.char_to_byte(start_char);
        let guessed = guess_lines(language, &rope, 1, offset, 2);
        assert_eq!(guessed.len(), 2);
        assert_eq!(guessed[0].0, 1);
        assert!(guessed[0].1.iter().any(|(_, k)| *k == EditorToken::Keyword));
        assert!(guessed[0].1.iter().any(|(_, k)| *k == EditorToken::Number));
        assert_eq!(guessed[1].0, 2);
    }

    #[test]
    fn nsh_scope_mapping_settles_storage_and_operator() {
        let set = nsh_syntax_set();
        let syntax = find_nsh_syntax(&set, "rs").unwrap();
        let mut parser = ParseState::new(syntax);
        let mut scopes = ScopeStack::new();
        let mut cache = HashMap::new();
        let mut line = String::from("fn main() { let x: f32 = 1 + 2; }\n");
        let content = line.len() - 1;
        let mut tokens = Vec::new();
        nsh_parse_line(
            &mut parser,
            &mut scopes,
            &mut cache,
            &line,
            content,
            &set,
            Some(&mut tokens),
        );
        assert!(tokens.iter().any(|(_, k)| *k == EditorToken::Keyword));
        assert!(tokens.iter().any(|(_, k)| *k == EditorToken::Built));
        line.clear();
    }
}

#[cfg(test)]
mod bench_probe {
    use super::*;

    /// Release-mode measurement probe used for the Q3 evidence:
    /// `Q3_FIXTURES=/path/to/fixtures cargo test --release --lib bench_q3 -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_q3() {
        let dir = std::env::var("Q3_FIXTURES").expect("Q3_FIXTURES");
        let sample = format!("{dir}/rust-sample.rs");
        let large = format!("{dir}/source-4mib-real.rs");
        let comparison = compare_rust_highlighting(&sample).unwrap();
        let bench = bench_rust_highlighting(&large).unwrap();
        println!("COVERAGE {:?}", syntax_coverage());
        println!("FIDELITY {comparison:?}");
        println!("SPEED {bench:?}");
    }
}
